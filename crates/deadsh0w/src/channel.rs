//! The hand channel: the small local socket the phone (DEADSHOW·hand) talks to.
//!
//! The phone is a remote for the desktop app, never a web client: a
//! newline-delimited JSON protocol over a local TCP socket. The channel hosts a
//! [`Show`] over a [`Simulated`] deck (the desktop's show service), advances it
//! on a wall clock, and answers the phone's commands — read the state, queue a
//! cue, take the next cue now, and the hands (shot / band / opacity).
//!
//! Every request is one JSON line; every response is one JSON line carrying the
//! full [`ShowState`] snapshot, so a read and a write are the same shape (a
//! write is answered with the state it produced). The protocol mirrors the
//! show's commands one-to-one.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use rend3r::{
    Action, Cue, Energy, Follow, FollowKind, Look, Moment, MomentKind, Patch, Reading, Section,
    Set, Size, Span, Timeline, Transition, TransitionKind, CDB_PLAYLIST_FIXTURE,
};

use crate::deck::{DeckScript, DeckWatcher, Simulated};
use crate::show::{Band, Cut, Shot, Show, ShowState};

/// The default hand port (a local socket, never exposed).
pub const DEFAULT_PORT: u16 = 7399;

/// One phone → desktop request.
#[derive(Debug, serde::Deserialize)]
#[serde(tag = "op", rename_all = "kebab-case")]
pub enum Request {
    /// Read the show's state.
    State,
    /// Queue a cue to a moment.
    Queue { cue: Cue },
    /// Take the next queued cue on air now.
    Take,
    /// Take an action on air now (the hands' blackout, or any look).
    TakeNow { action: Action },
    /// Set the shot hand.
    Shot { value: Shot },
    /// Set the band hand.
    Band { value: Band },
    /// Set the opacity hand.
    Opacity { value: f32 },
}

/// One desktop → phone answer: `ok` (the command's result) plus the full state.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct Response {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(flatten)]
    pub state: ShowState,
}

impl Response {
    fn answered(ok: bool, state: ShowState) -> Self {
        Response {
            ok,
            error: None,
            state,
        }
    }
}

/// Apply one request to the show, answering with the resulting state.
pub fn handle<D: DeckWatcher>(show: &mut Show<D>, request: Request) -> Response {
    let ok = match request {
        Request::State => true,
        Request::Queue { cue } => show.queue(cue),
        Request::Take => show.take_next(),
        Request::TakeNow { action } => {
            show.take_now(action);
            true
        }
        Request::Shot { value } => {
            show.set_shot(value);
            true
        }
        Request::Band { value } => {
            show.set_band(value);
            true
        }
        Request::Opacity { value } => {
            show.set_opacity(value);
            true
        }
    };
    Response::answered(ok, show.state())
}

/// The show the hand controls when none is supplied: the mockup's set on a
/// simulated deck, one cut per track.
pub fn default_show() -> Show<Simulated> {
    let set = Set::from_playlist(CDB_PLAYLIST_FIXTURE).expect("the fixture parses");
    let deck = Simulated::new(boogie_script());
    let cuts = (0..set.tracks.len()).map(|_| hand_cut()).collect();
    Show::new(set, deck, cuts, Size::new(1080, 1920))
}

/// Serve the hand channel on `addr` (`127.0.0.1:7399`), forever.
pub fn serve(addr: &str) -> std::io::Result<()> {
    let listener = TcpListener::bind(addr)?;
    println!("deadsh0w hand on {addr}");
    run(listener)
}

/// Accept and serve connections until the listener is closed. The show is a
/// single shared instance behind a mutex — one client thread per connection —
/// so the phone's persistent poll and any other client are served at once, and
/// the deck keeps advancing across reconnects.
fn run(listener: TcpListener) -> std::io::Result<()> {
    let show = Arc::new(Mutex::new(default_show()));
    let start = Instant::now();
    for stream in listener.incoming() {
        let stream = stream?;
        let show = Arc::clone(&show);
        std::thread::spawn(move || {
            let _ = serve_conn(show, stream, start);
        });
    }
    Ok(())
}

/// Serve one connection on the shared show: read request lines, answer each
/// with the state. The deck advances on a wall clock (`start`) under the lock,
/// so the show keeps playing between the phone's polls.
fn serve_conn(
    show: Arc<Mutex<Show<Simulated>>>,
    stream: TcpStream,
    start: Instant,
) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            return Ok(()); // the client hung up
        }
        let answer = {
            let mut show = show.lock().expect("show lock");
            process_line(&mut show, &line, start)
        };
        stream.try_clone()?.write_all(answer.as_bytes())?;
    }
}

/// One connection's read→apply→serialize step: tick the deck, apply the
/// request, and serialize the answer (a state snapshot) as one JSON line.
fn process_line<D: DeckWatcher>(show: &mut Show<D>, line: &str, start: Instant) -> String {
    show.tick(start.elapsed().as_secs_f32());
    let response = match serde_json::from_str::<Request>(line.trim()) {
        Ok(request) => handle(show, request),
        Err(error) => Response {
            ok: false,
            error: Some(format!("bad request: {error}")),
            state: show.state(),
        },
    };
    let mut out = serde_json::to_string(&response).expect("state serializes");
    out.push('\n');
    out
}

/// The scripted track the hand's deck plays (the mockup's first track).
fn boogie_script() -> DeckScript {
    DeckScript {
        track_id: 1,
        bpm: 126.0,
        duration: 80.0,
        title: "Boogie — csquared".to_string(),
        artist: "boogie".to_string(),
        key: "8A".to_string(),
        moments: vec![Moment {
            kind: MomentKind::Drop,
            time: 32.0,
        }],
    }
}

/// A reading with a full set of moments, so every anchor can be cued to.
fn hand_reading() -> Reading {
    Reading {
        energy: Energy {
            hz: 20.0,
            low: vec![0.5; 4],
            mid: vec![0.5; 4],
            high: vec![0.5; 4],
            full: vec![0.5; 4],
        },
        moments: vec![
            Moment {
                kind: MomentKind::Phrase,
                time: 16.0,
            },
            Moment {
                kind: MomentKind::Build,
                time: 24.0,
            },
            Moment {
                kind: MomentKind::Drop,
                time: 32.0,
            },
            Moment {
                kind: MomentKind::Breakdown,
                time: 60.0,
            },
        ],
        hot_cues: vec![],
        beat_grid: crate::deck::uniform_grid(126.0, 80.0),
    }
}

/// A one-section loom cut: the hand's default look per track.
fn hand_cut() -> Cut {
    Cut {
        reading: hand_reading(),
        timeline: Timeline {
            sections: vec![Section {
                span: Span::new(0.0, f32::MAX),
                look: Look {
                    viz: "loom".to_string(),
                    patch: Patch {
                        name: "the look".to_string(),
                        values: BTreeMap::new(),
                    },
                    follow: Follow {
                        by: FollowKind::Moments,
                        amount: 1.0,
                    },
                },
                transition: Transition {
                    kind: TransitionKind::Cut,
                    duration: 0.0,
                },
            }],
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rend3r::Anchor;

    #[test]
    fn default_show_matches_the_mockup_set() {
        let show = default_show();
        let state = show.state();
        let matched = state.matched.as_ref().unwrap();
        assert_eq!(matched.title, "Boogie — csquared");
        assert_eq!(matched.viz, "loom");
        assert_eq!(matched.patch, "the look");
        assert_eq!(state.next.as_ref().unwrap().viz, "landscape");
    }

    #[test]
    fn handle_reads_and_writes_the_show_state() {
        let mut show = default_show();

        let state = handle(&mut show, Request::State);
        assert!(state.ok);
        assert_eq!(state.state.hands.shot, Shot::Off);
        assert_eq!(state.state.hands.band, Band::Off);
        assert_eq!(state.state.hands.opacity, 1.0);

        // Queue a look to the next drop.
        let cue = Cue {
            action: Action::Look {
                viz: "e8".to_string(),
                patch: "the gate".to_string(),
            },
            anchor: Anchor::NextDrop,
        };
        let state = handle(&mut show, Request::Queue { cue: cue.clone() });
        assert!(state.ok);
        assert_eq!(state.state.queue.len(), 1);
        assert_eq!(state.state.queue[0].anchor, Anchor::NextDrop);

        // The hands write and read back.
        let state = handle(&mut show, Request::Shot { value: Shot::Top });
        assert_eq!(state.state.hands.shot, Shot::Top);
        let state = handle(&mut show, Request::Band { value: Band::Low });
        assert_eq!(state.state.hands.band, Band::Low);
        let state = handle(&mut show, Request::Opacity { value: 0.5 });
        assert_eq!(state.state.hands.opacity, 0.5);
    }

    #[test]
    fn take_fires_the_next_cue_now() {
        let mut show = default_show();
        let cue = Cue {
            action: Action::Look {
                viz: "sand".to_string(),
                patch: "drift".to_string(),
            },
            anchor: Anchor::Now,
        };
        assert!(handle(&mut show, Request::Queue { cue }).ok);

        let state = handle(&mut show, Request::Take);
        assert!(state.ok);
        assert!(state.state.queue.is_empty());
        assert_eq!(
            state.state.on_air,
            Action::Look {
                viz: "sand".to_string(),
                patch: "drift".to_string(),
            }
        );

        // Nothing queued: take answers not-ok but still reports the state.
        let state = handle(&mut show, Request::Take);
        assert!(!state.ok);
        assert_eq!(
            state.state.on_air,
            Action::Look {
                viz: "sand".to_string(),
                patch: "drift".to_string(),
            }
        );
    }

    #[test]
    fn take_now_takes_an_action_without_a_queue() {
        let mut show = default_show();
        let state = handle(
            &mut show,
            Request::TakeNow {
                action: Action::Blackout,
            },
        );
        assert!(state.ok);
        assert_eq!(state.state.on_air, Action::Blackout);
    }

    #[test]
    fn a_queue_that_can_never_fire_is_rejected() {
        let mut show = default_show();
        let state = handle(
            &mut show,
            Request::Queue {
                cue: Cue {
                    action: Action::Blackout,
                    anchor: Anchor::Bar(0),
                },
            },
        );
        assert!(!state.ok);
        assert!(state.state.queue.is_empty());
    }

    #[test]
    fn serve_conn_serves_lines_and_stops_at_eof() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let show = Arc::new(Mutex::new(default_show()));
        let start = Instant::now();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            serve_conn(show, stream, start).unwrap();
        });

        let mut client = TcpStream::connect(addr).unwrap();
        let mut reader = BufReader::new(client.try_clone().unwrap());

        let ask =
            |client: &mut TcpStream, reader: &mut BufReader<TcpStream>, line: &str| -> Response {
                client.write_all(line.as_bytes()).unwrap();
                client.write_all(b"\n").unwrap();
                let mut answer = String::new();
                reader.read_line(&mut answer).unwrap();
                serde_json::from_str(answer.trim()).unwrap()
            };

        let state = ask(&mut client, &mut reader, r#"{"op":"state"}"#);
        assert!(state.ok);
        assert_eq!(state.state.matched.as_ref().unwrap().viz, "loom");

        let state = ask(
            &mut client,
            &mut reader,
            r#"{"op":"queue","cue":{"action":{"kind":"look","viz":"e8","patch":"the gate"},"anchor":"next-drop"}}"#,
        );
        assert!(state.ok);
        assert_eq!(state.state.queue.len(), 1);

        let state = ask(&mut client, &mut reader, r#"{"op":"take"}"#);
        assert!(state.ok);
        assert!(state.state.queue.is_empty());
        assert_eq!(
            state.state.on_air,
            Action::Look {
                viz: "e8".to_string(),
                patch: "the gate".to_string(),
            }
        );

        let state = ask(&mut client, &mut reader, r#"not json"#);
        assert!(!state.ok);
        assert!(state.error.is_some());

        // Close both ends of the client socket so the server sees EOF and
        // `handle_conn` returns (the reader holds its own clone).
        drop(reader);
        drop(client);
        server.join().unwrap();
    }
}

//! The minimal deck state fed by [`prodjlink`]: the latest status, beat and
//! position folded from the link's three UDP ports, read and never written.

use std::net::UdpSocket;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// One deck's state, as the link reports it.
#[derive(Debug, Clone, Copy, Default)]
pub struct DeckState {
    /// Any packet heard on the link since start.
    pub seen: bool,
    /// Whether the deck is playing (status play state 0x03).
    pub playing: bool,
    /// Effective tempo in BPM, 0 when unknown.
    pub bpm: f32,
    /// Which beat of the bar (1..=4), 0 unknown.
    pub beat_in_bar: u8,
    /// Playhead position in seconds.
    pub position: f32,
    /// The loaded track's rekordbox id, 0 with none.
    pub track: u32,
}

/// Start listening and return the deck state it feeds. Best-effort: a port
/// already taken leaves that feed off, so the app runs with or without decks.
pub fn spawn() -> Arc<Mutex<DeckState>> {
    let state = Arc::new(Mutex::new(DeckState::default()));

    // Announce: keep-alive every 2s so players address their status to us.
    if let Ok(announce) = UdpSocket::bind(("0.0.0.0", prodjlink::port::ANNOUNCE)) {
        let _ = announce.set_broadcast(true);
        let keep_alive = prodjlink::keep_alive(4, "deadsh0w");
        std::thread::spawn(move || loop {
            let _ = announce.send_to(&keep_alive, "255.255.255.255:50000");
            std::thread::sleep(Duration::from_secs(2));
        });
    }

    // Beat + status: fold every datagram into the deck state.
    for port in [prodjlink::port::BEAT, prodjlink::port::STATUS] {
        let Ok(sock) = UdpSocket::bind(("0.0.0.0", port)) else {
            continue;
        };
        let st = Arc::clone(&state);
        std::thread::spawn(move || read_forever(sock, st));
    }

    state
}

/// Read datagrams and fold them into the deck state until the socket errors.
fn read_forever(sock: UdpSocket, state: Arc<Mutex<DeckState>>) {
    let mut buf = [0u8; 2048];
    while let Ok(n) = sock.recv(&mut buf) {
        let bytes = &buf[..n];
        let mut s = state.lock().unwrap();
        s.seen = true;
        if let Some(st) = prodjlink::parse_cdj_status(bytes) {
            s.playing = st.play_state() == Some(prodjlink::PlayState::Playing);
            s.track = st.rekordbox_id;
            s.beat_in_bar = st.beat_in_bar;
            s.bpm = st.bpm().unwrap_or(s.bpm);
        } else if let Some(pos) = prodjlink::parse_position(bytes) {
            s.position = pos.position();
            s.bpm = pos.effective_bpm().unwrap_or(s.bpm);
        } else if let Some(beat) = prodjlink::parse_beat(bytes) {
            s.bpm = beat.effective_bpm().unwrap_or(s.bpm);
            s.beat_in_bar = beat.beat_in_bar;
        }
    }
}

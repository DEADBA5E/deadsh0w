//! The deadsh0w CLI: subcommands (`serve`, `render`, and a bare viz name), their
//! argument parsing, and the fixtures they render from.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use rend3r::{
    probe_mp4, render, render_mp4, BeatGrid, Energy, Follow, FollowKind, Look, Moment, MomentKind,
    Patch, Reading, RenderSpec, Section, Shape, Size, Span, Timeline, Transition, TransitionKind,
    VizKind,
};

/// A small cut to render when none is supplied: a reading with two moments and
/// a three-look timeline, the same shape the preview example uses.
pub fn fixture() -> (Reading, Timeline) {
    let reading = Reading {
        energy: Energy {
            hz: 20.0,
            low: (0..400)
                .map(|i| 0.2 + 0.6 * (i as f32 / 20.0).sin().abs())
                .collect(),
            mid: (0..400)
                .map(|i| 0.4 + 0.4 * (i as f32 / 20.0).sin())
                .collect(),
            high: (0..400)
                .map(|i| 0.1 + 0.3 * (i as f32 / 10.0).sin().abs())
                .collect(),
            full: (0..400)
                .map(|i| 0.3 + 0.5 * (i as f32 / 8.0).sin())
                .collect(),
        },
        moments: vec![
            Moment {
                kind: MomentKind::Drop,
                time: 0.5,
            },
            Moment {
                kind: MomentKind::Build,
                time: 1.0,
            },
        ],
        hot_cues: vec![],
        beat_grid: BeatGrid {
            bpm: 126.0,
            beats: vec![0.0, 0.47619],
        },
    };
    let section = |start: f32, end: f32, viz: &str| Section {
        span: Span::new(start, end),
        look: Look {
            viz: viz.to_string(),
            patch: Patch {
                name: viz.to_string(),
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
    };
    let timeline = Timeline {
        sections: vec![
            section(0.0, 0.8, "loom"),
            section(0.8, 1.6, "sand"),
            section(1.6, 2.4, "wave"),
        ],
    };
    (reading, timeline)
}

/// The summary line `deadsh0w` prints for a bare viz name.
pub fn frame_summary(viz: VizKind) -> String {
    let frame = render(viz, Size::new(1080, 1920), 1);
    format!(
        "deadsh0w v0 — rend3r {viz:?} {}x{} ({} rgba bytes)",
        frame.size.width,
        frame.size.height,
        frame.pixels.len(),
    )
}

/// Parsed `deadsh0w render` options.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RenderOpts {
    pub shape: Shape,
    pub fps: u32,
    pub start: f32,
    pub end: f32,
}

impl Default for RenderOpts {
    fn default() -> Self {
        Self {
            shape: Shape::Portrait9x16,
            fps: 30,
            start: 0.0,
            end: 1.0,
        }
    }
}

/// Parse `deadsh0w render` options (`--shape`, `--fps`, `--start`, `--end`).
pub fn parse_render_opts(args: &[String]) -> RenderOpts {
    let mut opts = RenderOpts::default();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--shape" => {
                i += 1;
                if let Some(v) = args.get(i).and_then(|s| Shape::from_name(s)) {
                    opts.shape = v;
                }
            }
            "--fps" => {
                i += 1;
                if let Some(v) = args.get(i).and_then(|s| s.parse().ok()) {
                    opts.fps = v;
                }
            }
            "--start" => {
                i += 1;
                if let Some(v) = args.get(i).and_then(|s| s.parse().ok()) {
                    opts.start = v;
                }
            }
            "--end" => {
                i += 1;
                if let Some(v) = args.get(i).and_then(|s| s.parse().ok()) {
                    opts.end = v;
                }
            }
            _ => {}
        }
        i += 1;
    }
    opts
}

/// Render the fixture's cut to `out` under `opts`, returning its summary line.
pub fn render_cut_with(out: &str, opts: &RenderOpts) -> String {
    let (reading, timeline) = fixture();
    let spec = RenderSpec {
        shape: opts.shape,
        fps: opts.fps,
        start: opts.start,
        end: opts.end,
    };
    let mp4 = render_mp4(&reading, &timeline, &spec);
    std::fs::write(out, &mp4).expect("write mp4");
    let dims = probe_mp4(&mp4).map(|i| format!("{}x{}", i.width, i.height));
    format!(
        "deadsh0w — rendered {out}: {} ({}) {} frames @ {} fps ({} bytes)",
        opts.shape.name(),
        dims.as_deref().unwrap_or("unknown"),
        spec.frame_count(),
        opts.fps,
        mp4.len(),
    )
}

/// Parsed `deadsh0w serve` options.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServeOpts {
    pub port: u16,
    pub public: PathBuf,
}

/// Parse `deadsh0w serve` options (`--port`, `--public`).
pub fn parse_serve_opts(args: &[String], default_public: PathBuf) -> ServeOpts {
    let mut opts = ServeOpts {
        port: 8080,
        public: default_public,
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--port" => {
                if let Some(v) = it.next().and_then(|s| s.parse().ok()) {
                    opts.port = v;
                }
            }
            "--public" => {
                if let Some(v) = it.next() {
                    opts.public = PathBuf::from(v);
                }
            }
            _ => {}
        }
    }
    opts
}

/// Bind the serve address, returning the listener or a formatted error.
pub fn bind_serve(port: u16) -> Result<std::net::TcpListener, String> {
    let addr = format!("127.0.0.1:{port}");
    std::net::TcpListener::bind(&addr).map_err(|e| format!("deadsh0w: cannot bind {addr}: {e}"))
}

/// Serve on an already-bound listener, printing its startup line first. The
/// server never returns on its own, so its success value is uninhabited.
pub fn serve_listener(
    listener: std::net::TcpListener,
    public: &Path,
) -> std::io::Result<std::convert::Infallible> {
    eprintln!(
        "deadsh0w — serving {} on http://{}",
        public.display(),
        listener.local_addr()?,
    );
    crate::server::run(listener, public.to_path_buf())
}

/// Serve on a bound listener until it fails; returns the exit code.
pub fn serve_bound(listener: std::net::TcpListener, public: &Path) -> u8 {
    match serve_listener(listener, public) {
        Ok(never) => match never {},
        Err(e) => {
            eprintln!("deadsh0w: server stopped: {e}");
            1
        }
    }
}

/// `deadsh0w serve`: parse options, bind, and serve until the listener fails.
pub fn serve(args: &[String]) -> u8 {
    let opts = parse_serve_opts(args, crate::server::default_public_dir());
    match bind_serve(opts.port) {
        Ok(listener) => serve_bound(listener, &opts.public),
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

/// Dispatch the process arguments: `serve`, `render OUT [..]`, or a bare viz.
pub fn run(args: &[String]) -> u8 {
    match args.first().map(|s| s.as_str()) {
        Some("serve") => serve(&args[1..]),
        Some("render") => match args.get(1) {
            Some(out) => {
                println!("{}", render_cut(out, &args[2..]));
                0
            }
            None => {
                eprintln!(
                    "usage: deadsh0w render OUT.mp4 [--shape 1:1|4:5|9:16] [--fps 24|30|60] [--start S] [--end E]"
                );
                2
            }
        },
        _ => {
            let viz = args
                .first()
                .map(|s| VizKind::from_name(s))
                .unwrap_or(VizKind::Loom);
            println!("{}", frame_summary(viz));
            0
        }
    }
}

/// Render the fixture's cut to `out` under the given options (the `render`
/// subcommand's argument form).
fn render_cut(out: &str, args: &[String]) -> String {
    render_cut_with(out, &parse_render_opts(args))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_is_a_cut_with_three_sections() {
        let (reading, timeline) = fixture();
        assert_eq!(reading.beat_grid.bpm, 126.0);
        assert_eq!(timeline.sections.len(), 3);
        assert_eq!(timeline.sections[0].look.viz, "loom");
        assert_eq!(timeline.sections[2].look.viz, "wave");
    }

    #[test]
    fn frame_summary_names_the_viz_and_size() {
        let s = frame_summary(VizKind::Loom);
        assert!(s.contains("Loom"), "{s}");
        assert!(s.contains("1080x1920"), "{s}");
        assert!(s.contains("rgba bytes"), "{s}");
    }

    #[test]
    fn parse_render_opts_defaults_and_overrides() {
        let defaults = parse_render_opts(&[]);
        assert_eq!(defaults.shape, Shape::Portrait9x16);
        assert_eq!(defaults.fps, 30);
        assert_eq!(defaults.start, 0.0);
        assert_eq!(defaults.end, 1.0);

        let overridden = parse_render_opts(&[
            "--shape".to_string(),
            "1:1".to_string(),
            "--fps".to_string(),
            "24".to_string(),
            "--start".to_string(),
            "0.5".to_string(),
            "--end".to_string(),
            "2.5".to_string(),
        ]);
        assert_eq!(overridden.shape, Shape::Square);
        assert_eq!(overridden.fps, 24);
        assert_eq!(overridden.start, 0.5);
        assert_eq!(overridden.end, 2.5);
    }

    #[test]
    fn parse_render_opts_ignores_unknown_and_missing_values() {
        let opts = parse_render_opts(&[
            "--shape".to_string(),
            "bogus".to_string(),
            "--fps".to_string(),
            "--start".to_string(),
            "wat".to_string(),
            "--nope".to_string(),
        ]);
        assert_eq!(opts.shape, Shape::Portrait9x16);
        assert_eq!(opts.fps, 30);
        assert_eq!(opts.start, 0.0);
        assert_eq!(opts.end, 1.0);
    }

    #[test]
    fn render_cut_writes_a_probeable_mp4() {
        let dir = std::env::temp_dir().join(format!("deadsh0w-cli-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("cut.mp4");
        let summary = render_cut_with(out.to_str().unwrap(), &RenderOpts::default());
        assert!(summary.contains("rendered"), "{summary}");
        assert!(summary.contains("9:16"), "{summary}");
        let bytes = std::fs::read(&out).unwrap();
        assert_eq!(&bytes[4..8], b"ftyp");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_serve_opts_defaults_and_overrides() {
        let dflt = PathBuf::from("public");
        let defaults = parse_serve_opts(&[], dflt.clone());
        assert_eq!(defaults.port, 8080);
        assert_eq!(defaults.public, dflt);

        let overridden = parse_serve_opts(
            &[
                "--port".to_string(),
                "9001".to_string(),
                "--public".to_string(),
                "elsewhere".to_string(),
            ],
            dflt,
        );
        assert_eq!(overridden.port, 9001);
        assert_eq!(overridden.public, PathBuf::from("elsewhere"));
    }

    #[test]
    fn parse_serve_opts_ignores_unknown_and_missing_values() {
        let dflt = PathBuf::from("public");
        let opts = parse_serve_opts(
            &[
                "--port".to_string(),
                "--public".to_string(),
                "wat".to_string(),
            ],
            dflt.clone(),
        );
        assert_eq!(opts.port, 8080);
        assert_eq!(opts.public, dflt);
    }

    #[test]
    fn bind_serve_binds_and_refuses_a_taken_port() {
        let listener = bind_serve(0).expect("an ephemeral port binds");
        let port = listener.local_addr().unwrap().port();
        // A second bind to the same address is refused.
        let err = bind_serve(port).unwrap_err();
        assert!(err.contains("cannot bind"), "{err}");
    }

    #[test]
    fn run_with_no_args_renders_the_default_frame() {
        assert_eq!(run(&[]), 0);
    }

    #[test]
    fn run_with_a_viz_name_renders_it() {
        assert_eq!(run(&["sand".to_string()]), 0);
        assert_eq!(run(&["bogus".to_string()]), 0); // unknown names fall back to loom
    }

    #[test]
    fn run_render_without_an_output_is_usage() {
        assert_eq!(run(&["render".to_string()]), 2);
    }

    #[test]
    fn run_render_writes_an_mp4() {
        let dir = std::env::temp_dir().join(format!("deadsh0w-cli-run-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("out.mp4");
        assert_eq!(
            run(&["render".to_string(), out.to_str().unwrap().to_string()]),
            0
        );
        assert!(std::fs::read(&out).unwrap().len() > 8);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Shut a listener's socket so its next accept fails (std-only; the server
    /// otherwise serves forever).
    fn break_listener(listener: &std::net::TcpListener) {
        use std::os::fd::{AsRawFd, FromRawFd};
        let stream = unsafe { std::net::TcpStream::from_raw_fd(listener.as_raw_fd()) };
        let _ = stream.shutdown(std::net::Shutdown::Both);
        std::mem::forget(stream);
    }

    #[test]
    fn serve_bound_reports_a_broken_listener() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        break_listener(&listener);
        let public = std::env::temp_dir().join(format!("deadsh0w-serve-{}", std::process::id()));
        std::fs::create_dir_all(&public).unwrap();
        assert_eq!(serve_bound(listener, &public), 1);
        let _ = std::fs::remove_dir_all(&public);
    }

    #[test]
    fn serve_refuses_a_taken_port() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        assert_eq!(serve(&["--port".to_string(), port.to_string()]), 1);
    }

    #[test]
    fn serve_binds_and_serves_on_a_free_port() {
        let port = {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap().port()
        };
        let handle = std::thread::spawn(move || {
            let _ = serve(&["--port".to_string(), port.to_string()]);
        });
        // Wait for the server to bind, then connect once. The serve thread then
        // blocks forever (it serves until killed); detach it for the process to end.
        let addr = format!("127.0.0.1:{port}");
        for _ in 0..200 {
            if std::net::TcpStream::connect(&addr).is_ok() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        drop(handle);
    }
}

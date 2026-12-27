//! deadsh0w's web app: a tiny HTTP/1.1 server (std only) that serves the cut +
//! render editor from `public/` and a small JSON API:
//!
//! - `GET  /api/describe/<viz>` — a viz's contract (params, lanes, choices, patches)
//! - `GET  /api/describe`       — the viz catalog
//! - `GET  /api/readings`       — the readings the editor can cut from
//! - `POST /api/render`         — `{ reading, timeline, shape, rate }` → mp4 bytes
//!
//! No framework, no external HTTP crate: the server parses a request line,
//! headers, and a `Content-Length` body, routes, and writes a response.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use rend3r::{
    catalog, render_mp4, BeatGrid, Energy, HotCue, Moment, MomentKind, Reading, RenderSpec, Shape,
    Timeline,
};

/// Where the app's static files live. Resolution order: `$DEADSHOW_PUBLIC`,
/// `./public` from the cwd, then `../../public` from the crate dir (so
/// `cargo run` from the repo root finds it).
pub fn default_public_dir() -> PathBuf {
    if let Ok(p) = std::env::var("DEADSHOW_PUBLIC") {
        let pb = PathBuf::from(&p);
        if pb.is_dir() {
            return pb;
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        let pb = cwd.join("public");
        if pb.is_dir() {
            return pb;
        }
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../public")
}

/// What the server needs to answer requests.
pub struct App {
    pub public_dir: PathBuf,
}

impl App {
    fn new(public_dir: PathBuf) -> Self {
        Self { public_dir }
    }
}

/// Bind and serve until the listener is closed. Each connection is handled on
/// its own thread, so a long render never blocks a page load.
pub fn run(listener: TcpListener, public_dir: PathBuf) -> std::io::Result<()> {
    let app = Arc::new(App::new(public_dir));
    for stream in listener.incoming() {
        let stream = stream?;
        let app = Arc::clone(&app);
        std::thread::spawn(move || {
            let _ = app.handle(stream);
        });
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// request / response plumbing
// ---------------------------------------------------------------------------

struct Request {
    method: String,
    path: String,
    body: Vec<u8>,
}

struct Response {
    status: u16,
    reason: &'static str,
    content_type: &'static str,
    body: Vec<u8>,
    extra_headers: Vec<(String, String)>,
}

impl Response {
    fn ok(content_type: &'static str, body: Vec<u8>) -> Self {
        Response {
            status: 200,
            reason: "OK",
            content_type,
            body,
            extra_headers: Vec::new(),
        }
    }

    fn json(body: Vec<u8>) -> Self {
        Response::ok("application/json; charset=utf-8", body)
    }

    fn error(status: u16, message: &str) -> Self {
        let body = serde_json::json!({ "error": message }).to_string().into_bytes();
        Response {
            status,
            reason: reason(status),
            content_type: "application/json; charset=utf-8",
            body,
            extra_headers: Vec::new(),
        }
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        500 => "Internal Server Error",
        _ => "Error",
    }
}

impl App {
    fn handle(&self, mut stream: TcpStream) -> std::io::Result<()> {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
        let request = match read_request(&mut stream) {
            Ok(Some(r)) => r,
            Ok(None) => return Ok(()), // client closed before a full request
            Err(_) => {
                let _ = write_response(&mut stream, &Response::error(400, "bad request"));
                return Ok(());
            }
        };

        let response = self.route(&request);
        write_response(&mut stream, &response)
    }

    fn route(&self, request: &Request) -> Response {
        let path = request.path.as_str();
        match (request.method.as_str(), path) {
            ("GET", "/") => self.static_file("index.html"),
            ("GET", p) if p.starts_with("/api/") => self.api(request),
            ("POST", p) if p.starts_with("/api/") => self.api(request),
            ("GET", p) => self.static_file(p.trim_start_matches('/')),
            _ => Response::error(405, "method not allowed"),
        }
    }

    fn api(&self, request: &Request) -> Response {
        let path = request.path.as_str();
        if request.method == "GET" && (path == "/api/describe" || path == "/api/describe/") {
            return Response::json(serde_json::to_vec(&catalog()).unwrap_or_default());
        }
        if request.method == "GET" && path.starts_with("/api/describe/") {
            let name = path.trim_start_matches("/api/describe/");
            return match rend3r::find(name) {
                Some(viz) => Response::json(serde_json::to_vec(&viz).unwrap_or_default()),
                None => Response::error(404, &format!("no viz named {name:?}")),
            };
        }
        if request.method == "GET" && path == "/api/readings" {
            return Response::json(serde_json::to_vec(&readings()).unwrap_or_default());
        }
        if request.method == "POST" && path == "/api/render" {
            return handle_render(&request.body);
        }
        Response::error(404, "no such endpoint")
    }

    fn static_file(&self, rel: &str) -> Response {
        let rel = rel.trim_start_matches('/');
        let rel = if rel.is_empty() { "index.html" } else { rel };
        // Reject any path that escapes the public dir.
        if rel.split('/').any(|part| part == "..") {
            return Response::error(404, "not found");
        }
        let path = self.public_dir.join(rel);
        match std::fs::read(&path) {
            Ok(bytes) => Response::ok(content_type(rel), bytes),
            Err(_) => Response::error(404, "not found"),
        }
    }
}

fn content_type(path: &str) -> &'static str {
    let ext = path.rsplit('.').next().unwrap_or("");
    match ext {
        "html" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" => "application/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "svg" => "image/svg+xml",
        "mp4" => "video/mp4",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        _ => "application/octet-stream",
    }
}

fn read_request(stream: &mut TcpStream) -> std::io::Result<Option<Request>> {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 8192];
    let header_end;
    loop {
        let n = stream.read(&mut tmp)?;
        if n == 0 {
            if buf.is_empty() {
                return Ok(None);
            }
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "connection closed mid-request",
            ));
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = find_bytes(&buf, b"\r\n\r\n") {
            header_end = pos + 4;
            break;
        }
        if buf.len() > 64 * 1024 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "headers too large",
            ));
        }
    }

    let header_text = String::from_utf8_lossy(&buf[..header_end]);
    let mut lines = header_text.split("\r\n");
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let path = parts.next().unwrap_or("/").to_string();

    let mut content_length = 0usize;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("content-length") {
                content_length = v.trim().parse().unwrap_or(0);
            }
        }
    }

    let mut body = buf[header_end..].to_vec();
    while body.len() < content_length {
        let n = stream.read(&mut tmp)?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&tmp[..n]);
    }
    body.truncate(content_length);

    Ok(Some(Request { method, path, body }))
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn write_response(stream: &mut TcpStream, response: &Response) -> std::io::Result<()> {
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n",
        response.status,
        response.reason,
        response.content_type,
        response.body.len(),
    );
    for (k, v) in &response.extra_headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(&response.body)?;
    stream.flush()
}

// ---------------------------------------------------------------------------
// the render API
// ---------------------------------------------------------------------------

fn handle_render(body: &[u8]) -> Response {
    let value: serde_json::Value = match serde_json::from_slice(body) {
        Ok(v) => v,
        Err(e) => return Response::error(400, &format!("invalid JSON: {e}")),
    };

    let reading: Reading = match serde_json::from_value(value.get("reading").cloned().unwrap_or(serde_json::Value::Null)) {
        Ok(r) => r,
        Err(e) => return Response::error(400, &format!("bad reading: {e}")),
    };
    let timeline: Timeline = match serde_json::from_value(value.get("timeline").cloned().unwrap_or(serde_json::Value::Null)) {
        Ok(t) => t,
        Err(e) => return Response::error(400, &format!("bad timeline: {e}")),
    };

    // The goal spells the field "shapes"; accept both `shape` and `shapes`
    // (a string, or the first of a list), so either spelling renders.
    let shape_name = shape_from(&value);
    let shape = match Shape::from_name(&shape_name) {
        Some(s) => s,
        None => {
            return Response::error(
                400,
                &format!("unknown shape {shape_name:?}; use 1:1, 4:5, or 9:16"),
            )
        }
    };

    let rate = value
        .get("rate")
        .and_then(|v| v.as_u64())
        .map(|v| v as u32)
        .unwrap_or(30)
        .clamp(1, 120);

    // Range defaults to the timeline's span; an explicit start/end overrides it.
    let (def_start, def_end) = timeline_span(&timeline);
    let start = value
        .get("start")
        .and_then(|v| v.as_f64())
        .map(|v| v as f32)
        .unwrap_or(def_start);
    let end = value
        .get("end")
        .and_then(|v| v.as_f64())
        .map(|v| v as f32)
        .unwrap_or(def_end);

    if end <= start {
        return Response::error(400, "render range is empty (end <= start)");
    }

    let spec = RenderSpec { shape, fps: rate, start, end };
    let mp4 = render_mp4(&reading, &timeline, &spec);

    let mut response = Response::ok("video/mp4", mp4);
    response
        .extra_headers
        .push(("Content-Disposition".to_string(), "attachment; filename=\"deadshow.mp4\"".to_string()));
    response
}

fn shape_from(value: &serde_json::Value) -> String {
    if let Some(v) = value.get("shape") {
        if let Some(s) = v.as_str() {
            return s.to_string();
        }
    }
    if let Some(v) = value.get("shapes") {
        if let Some(s) = v.as_str() {
            return s.to_string();
        }
        if let Some(arr) = v.as_array() {
            if let Some(first) = arr.first().and_then(|v| v.as_str()) {
                return first.to_string();
            }
        }
    }
    "9:16".to_string()
}

fn timeline_span(timeline: &Timeline) -> (f32, f32) {
    if timeline.sections.is_empty() {
        return (0.0, 2.0);
    }
    let start = timeline
        .sections
        .iter()
        .map(|s| s.span.start)
        .fold(f32::INFINITY, f32::min);
    let end = timeline
        .sections
        .iter()
        .map(|s| s.span.end)
        .fold(f32::NEG_INFINITY, f32::max);
    if end <= start {
        (0.0, 2.0)
    } else {
        (start, end)
    }
}

// ---------------------------------------------------------------------------
// readings
// ---------------------------------------------------------------------------

/// A reading plus its editor metadata.
#[derive(serde::Serialize)]
struct ReadingListing {
    id: String,
    name: String,
    bpm: f32,
    reading: Reading,
}

/// The readings the editor can cut from: the mockup's four tracks, each with a
/// deterministic synthetic analysis (no wall clock, no files).
fn readings() -> Vec<ReadingListing> {
    vec![
        synthetic_reading("boogie", "Boogie — csquared", 126.0, 1),
        synthetic_reading("queen", "Somebody To Love", 124.0, 2),
        synthetic_reading("m83", "Midnight City", 128.0, 3),
        synthetic_reading("aphex", "Windowlicker", 122.0, 4),
    ]
}

/// A small deterministic LCG, enough to vary each synthetic reading.
struct Lcg(u32);

impl Lcg {
    fn new(seed: u32) -> Self {
        Lcg(seed.wrapping_mul(0x9E37_79B9).wrapping_add(1))
    }
    fn next_f32(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        ((self.0 >> 8) as f32) / 16_777_216.0
    }
}

fn synthetic_reading(id: &str, name: &str, bpm: f32, seed: u32) -> ReadingListing {
    let hz = 20.0;
    let duration = 32.0f32; // enough to cut and render a demo, not a whole track
    let n = (duration * hz) as usize;
    let mut rng = Lcg::new(seed);

    let mut low = Vec::with_capacity(n);
    let mut mid = Vec::with_capacity(n);
    let mut high = Vec::with_capacity(n);
    let mut full = Vec::with_capacity(n);
    let phase = rng.next_f32() * 6.283;
    for i in 0..n {
        let t = i as f32 / hz;
        let swing = (t * 0.7 + phase).sin().abs();
        low.push((0.25 + 0.35 * swing + 0.1 * rng.next_f32()).clamp(0.0, 1.0));
        mid.push((0.35 + 0.4 * (t * 1.3 + phase).sin().abs() + 0.1 * rng.next_f32()).clamp(0.0, 1.0));
        let spark = (t * 2.1 + phase).sin().abs().powf(3.0);
        high.push((0.1 + 0.5 * spark + 0.08 * rng.next_f32()).clamp(0.0, 1.0));
        full.push((0.3 * low[i] + 0.4 * mid[i] + 0.3 * high[i] + 0.1 * rng.next_f32()).clamp(0.0, 1.0));
    }

    let beat = 60.0 / bpm;
    let beats: Vec<f32> = (0..)
        .map(|i| i as f32 * beat)
        .take_while(|&t| t <= duration)
        .collect();

    let mut moments = vec![
        Moment { kind: MomentKind::Phrase, time: 0.0 },
        Moment { kind: MomentKind::Build, time: duration * 0.3 },
        Moment { kind: MomentKind::Drop, time: duration * 0.42 },
        Moment { kind: MomentKind::Breakdown, time: duration * 0.68 },
        Moment { kind: MomentKind::Drop, time: duration * 0.86 },
    ];
    for m in &mut moments {
        m.time = (m.time / beat).round() * beat; // land on the grid
    }

    let hot_cues = vec![
        HotCue { label: "A".to_string(), time: 0.0 },
        HotCue { label: "drop".to_string(), time: moments[2].time },
        HotCue { label: "break".to_string(), time: moments[3].time },
    ];

    ReadingListing {
        id: id.to_string(),
        name: name.to_string(),
        bpm,
        reading: Reading {
            energy: Energy { hz, low, mid, high, full },
            moments,
            hot_cues,
            beat_grid: BeatGrid { bpm, beats },
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rend3r::{Follow, FollowKind, Look, Patch, Section, Span, Transition, TransitionKind};
    use std::collections::BTreeMap;

    #[test]
    fn readings_are_serializable_and_complete() {
        let rs = readings();
        assert_eq!(rs.len(), 4);
        for r in &rs {
            let json = serde_json::to_string(r).unwrap();
            let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
            assert!(parsed["reading"]["energy"]["low"].is_array());
            assert!(parsed["reading"]["moments"].is_array());
            assert!(!parsed["reading"]["beat_grid"]["beats"].as_array().unwrap().is_empty());
        }
    }

    #[test]
    fn shape_from_accepts_shape_and_shapes() {
        let shape = serde_json::json!({ "shape": "1:1" });
        assert_eq!(shape_from(&shape), "1:1");
        let shapes = serde_json::json!({ "shapes": ["4:5", "9:16"] });
        assert_eq!(shape_from(&shapes), "4:5");
        let plural = serde_json::json!({ "shapes": "9:16" });
        assert_eq!(shape_from(&plural), "9:16");
        let neither = serde_json::json!({});
        assert_eq!(shape_from(&neither), "9:16");
    }

    #[test]
    fn timeline_span_covers_the_sections() {
        let tl = Timeline {
            sections: vec![
                Section {
                    span: Span::new(1.0, 3.0),
                    look: Look {
                        viz: "loom".to_string(),
                        patch: Patch { name: "x".to_string(), values: BTreeMap::new() },
                        follow: Follow { by: FollowKind::Low, amount: 1.0 },
                    },
                    transition: Transition { kind: TransitionKind::Cut, duration: 0.0 },
                },
                Section {
                    span: Span::new(3.0, 5.0),
                    look: Look {
                        viz: "wave".to_string(),
                        patch: Patch { name: "x".to_string(), values: BTreeMap::new() },
                        follow: Follow { by: FollowKind::Low, amount: 1.0 },
                    },
                    transition: Transition { kind: TransitionKind::Cut, duration: 0.0 },
                },
            ],
        };
        assert_eq!(timeline_span(&tl), (1.0, 5.0));
    }

    /// A tiny HTTP client for the smoke test: send a request, get status + body.
    fn request(addr: std::net::SocketAddr, method: &str, path: &str, body: &[u8]) -> (u16, Vec<u8>) {
        use std::io::{Read, Write};
        let mut stream = TcpStream::connect(addr).unwrap();
        let mut req = format!("{method} {path} HTTP/1.1\r\nHost: test\r\n");
        if !body.is_empty() {
            req.push_str(&format!("Content-Length: {}\r\n", body.len()));
            req.push_str("Content-Type: application/json\r\n");
        }
        req.push_str("\r\n");
        let mut bytes = req.into_bytes();
        bytes.extend_from_slice(body);
        stream.write_all(&bytes).unwrap();
        let mut resp = Vec::new();
        stream.read_to_end(&mut resp).unwrap();
        let line_end = resp.windows(2).position(|w| w == b"\r\n").unwrap();
        let status: u16 = String::from_utf8_lossy(&resp[..line_end])
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        let body_start = resp.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
        (status, resp[body_start..].to_vec())
    }

    #[test]
    fn web_app_page_loads_describe_answers_and_render_returns_mp4() {
        // A real listener + connection pair exercises the whole HTTP stack.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let public = std::env::temp_dir().join(format!("deadsh0w-web-{}", std::process::id()));
        std::fs::create_dir_all(&public).unwrap();
        std::fs::write(public.join("index.html"), b"<html>deadsh0w</html>").unwrap();

        let public_for_thread = public.clone();
        let server = std::thread::spawn(move || {
            let app = App::new(public_for_thread);
            for _ in 0..4 {
                let (stream, _) = listener.accept().unwrap();
                app.handle(stream).unwrap();
            }
        });

        // 1. The page loads.
        let (status, body) = request(addr, "GET", "/", b"");
        assert_eq!(status, 200);
        assert!(String::from_utf8_lossy(&body).contains("deadsh0w"));

        // 2. describe answers.
        let (status, body) = request(addr, "GET", "/api/describe/loom", b"");
        assert_eq!(status, 200);
        let desc: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(desc["name"], "loom");
        assert!(desc["params"].is_array());
        assert!(desc["patches"].is_array());

        // 3. a render returns an mp4.
        let (status, body) = request(addr, "GET", "/api/readings", b"");
        assert_eq!(status, 200);
        let readings: Vec<serde_json::Value> = serde_json::from_slice(&body).unwrap();
        assert!(!readings.is_empty());
        let render_body = serde_json::json!({
            "reading": readings[0]["reading"],
            "timeline": { "sections": [ {
                "span": { "start": 0.0, "end": 0.5 },
                "look": {
                    "viz": "loom",
                    "patch": { "name": "the look", "values": {} },
                    "follow": { "by": "moments", "amount": 1.0 }
                },
                "transition": { "kind": "cut", "duration": 0.0 }
            } ] },
            "shapes": "1:1",
            "rate": 24
        });
        let (status, body) = request(
            addr,
            "POST",
            "/api/render",
            serde_json::to_vec(&render_body).unwrap().as_slice(),
        );
        assert_eq!(status, 200);
        assert_eq!(&body[4..8], b"ftyp", "render must return an mp4 (ftyp box)");

        server.join().unwrap();
        let _ = std::fs::remove_dir_all(&public);
    }

    #[test]
    fn render_endpoint_returns_an_mp4() {
        let body = serde_json::json!({
            "reading": readings()[0].reading,
            "timeline": { "sections": [ {
                "span": { "start": 0.0, "end": 1.0 },
                "look": {
                    "viz": "loom",
                    "patch": { "name": "the look", "values": {} },
                    "follow": { "by": "moments", "amount": 1.0 }
                },
                "transition": { "kind": "cut", "duration": 0.0 }
            } ] },
            "shapes": "1:1",
            "rate": 24
        });
        let response = handle_render(serde_json::to_vec(&body).unwrap().as_slice());
        assert_eq!(response.status, 200);
        assert_eq!(response.content_type, "video/mp4");
        assert_eq!(&response.body[4..8], b"ftyp", "must start with an ftyp box");
    }
}

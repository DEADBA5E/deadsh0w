//! The manager's library: the files that hold the decisions and the looks,
//! and the routes that serve the `/api/v1z/…` contract. The pure logic (the
//! state file, the looks file, the listing, the bounds) is in `droid` and
//! tested there; this is the droid's glue to the files on its storage.
//!
//! One list for hiding: `skipped.txt` is the single list of what NEXT,
//! RANDOM and the autopilot never deal. A piece's `hide` is being in it; the
//! rest of what the manager decides (keep, tags, the harness's checked
//! verdict) lives in a state file, keyed by kind then name.

use axum::extract::Query;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use droid::library::{self, Entry, State as Pieces};
use droid::looks::{self, Looks};
use serde::Deserialize;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use tracker::manager::{Look, Patch, Piece};

/// A source over 256 KB, or a thumb over 512 KB, is refused.
const MAX_SOURCE: usize = 256 * 1024;
const MAX_THUMB: usize = 512 * 1024;

/// The library listing the contract answers.
#[derive(serde::Serialize)]
pub struct Listing {
    pieces: Vec<Piece>,
    looks: Vec<Look>,
}

/// One piece's fixed facts: what it is, where its source lives (if it has
/// one), and whether it has a picture.
struct Meta {
    kind: &'static str,
    name: String,
    source: Option<PathBuf>,
    thumb: bool,
}

/// The store: the files and the in-memory decisions, shared across the routes.
pub struct Store {
    root: PathBuf,
    skipped: PathBuf,
    state_file: PathBuf,
    looks_file: PathBuf,
    /// Every piece's fixed facts, built once.
    meta: Vec<Meta>,
    /// Tells the frame loop a piece was hidden or unhidden, so it applies now.
    skip_tx: Option<std::sync::mpsc::Sender<(String, bool)>>,
    inner: Mutex<Inner>,
}

struct Inner {
    state: Pieces,
    skipped: BTreeSet<String>,
    looks: Looks,
    /// The entries with their revs, built on the first listing.
    entries: Option<Vec<Entry>>,
}

impl Store {
    /// `preset_names` is the show's scenes and presets (full names, `native/`
    /// for a native scene); `cut_names` is V1Z's cuts. The rest are files.
    pub fn new(
        root: PathBuf,
        presets: PathBuf,
        skipped: PathBuf,
        state_file: PathBuf,
        looks_file: PathBuf,
        preset_names: Vec<String>,
        cut_names: Vec<String>,
        skip_tx: Option<std::sync::mpsc::Sender<(String, bool)>>,
    ) -> Self {
        let mut meta = Vec::with_capacity(preset_names.len() + cut_names.len());
        for name in preset_names {
            let kind = if scene::is_native(&name) {
                "scene"
            } else {
                "preset"
            };
            // a native scene's source is its .wgsl, when it has one (a kernel
            // scene is compiled in and has none); a preset's is its .milk.
            let source = match kind {
                "scene" => scene::file(&root, &name).filter(|p| p.exists()),
                _ => Some(presets.join(&name)).filter(|p| p.exists()),
            };
            let thumb = crate::scenes::has(&name);
            meta.push(Meta {
                kind,
                name,
                source,
                thumb,
            });
        }
        for name in cut_names {
            let source = ["js", "ts"]
                .iter()
                .map(|ext| root.join("cuts").join(format!("{name}.{ext}")))
                .find(|p| p.exists());
            let thumb = root.join("cuts").join(format!("{name}.jpg")).exists();
            meta.push(Meta {
                kind: "cut",
                name,
                source,
                thumb,
            });
        }
        meta.sort_by(|a, b| a.kind.cmp(b.kind).then_with(|| a.name.cmp(&b.name)));
        let state = Pieces::parse(&std::fs::read_to_string(&state_file).unwrap_or_default());
        let skipped_set: BTreeSet<String> = std::fs::read_to_string(&skipped)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .filter(|l| !l.is_empty())
            .collect();
        let looks = Looks::parse(&std::fs::read_to_string(&looks_file).unwrap_or_default());
        Self {
            root,
            skipped,
            state_file,
            looks_file,
            meta,
            skip_tx,
            inner: Mutex::new(Inner {
                state,
                skipped: skipped_set,
                looks,
                entries: None,
            }),
        }
    }

    /// The full listing: every piece with its rev, and every look.
    fn listing(&self) -> Listing {
        let mut inner = self.inner.lock().unwrap();
        if inner.entries.is_none() {
            inner.entries = Some(
                self.meta
                    .iter()
                    .map(|m| Entry {
                        kind: m.kind.to_owned(),
                        name: m.name.clone(),
                        rev: m
                            .source
                            .as_ref()
                            .and_then(|p| std::fs::read(p).ok())
                            .map(|bytes| library::rev(&bytes))
                            .unwrap_or_default(),
                        source: m.source.is_some(),
                        thumb: m.thumb,
                    })
                    .collect(),
            );
        }
        let entries = inner.entries.as_ref().unwrap();
        Listing {
            pieces: library::listing(entries, &inner.state, &inner.skipped),
            looks: inner.looks.looks.clone(),
        }
    }

    fn source(&self, kind: &str, name: &str) -> Option<Vec<u8>> {
        self.meta
            .iter()
            .find(|m| m.kind == kind && m.name == name)
            .and_then(|m| m.source.as_ref())
            .and_then(|p| std::fs::read(p).ok())
    }

    fn thumb(&self, kind: &str, name: &str) -> Option<Vec<u8>> {
        match kind {
            "cut" => std::fs::read(self.root.join("cuts").join(format!("{name}.jpg"))).ok(),
            _ => crate::scenes::jpeg(name),
        }
    }

    /// Patch a piece: the skipped list takes the hide, the state file takes
    /// the keep, the tags and the checked verdict; both are written down, and
    /// the frame loop is told so the hide or unhide applies at once.
    fn patch(&self, kind: &str, name: &str, patch: &Patch) -> bool {
        let mut inner = self.inner.lock().unwrap();
        let was_hidden = inner.skipped.contains(name);
        {
            let Inner {
                state,
                skipped,
                entries,
                ..
            } = &mut *inner;
            library::apply_patch(state, skipped, kind, name, patch);
            *entries = None;
        }
        let is_hidden = inner.skipped.contains(name);
        let _ = std::fs::write(&self.state_file, inner.state.format());
        match (was_hidden, is_hidden) {
            (false, true) => append_line(&self.skipped, name),
            (true, false) => remove_line(&self.skipped, name),
            _ => {}
        }
        if was_hidden != is_hidden
            && let Some(tx) = &self.skip_tx
        {
            let _ = tx.send((name.to_owned(), is_hidden));
        }
        was_hidden != is_hidden
    }

    fn save_look(&self, mut look: Look) -> Option<&'static str> {
        if let Some(reason) = looks::valid_look(&look) {
            return Some(reason);
        }
        look.updated = looks::now();
        let mut inner = self.inner.lock().unwrap();
        inner.looks.upsert(look);
        let _ = std::fs::write(&self.looks_file, inner.looks.format());
        None
    }

    fn delete_look(&self, name: &str) {
        let mut inner = self.inner.lock().unwrap();
        inner.looks.delete(name);
        let _ = std::fs::write(&self.looks_file, inner.looks.format());
    }

    /// Delete a piece: its thumb and its decision. The bundled source is the
    /// library's own and stays; removing a contributed or synced source is
    /// the sync job's.
    fn delete_piece(&self, kind: &str, name: &str) {
        if kind == "cut" {
            let _ = std::fs::remove_file(self.root.join("cuts").join(format!("{name}.jpg")));
        }
        let mut inner = self.inner.lock().unwrap();
        if let Some(map) = inner.state.pieces.get_mut(kind) {
            map.remove(name);
        }
        inner.skipped.remove(name);
        inner.entries = None;
        let _ = std::fs::write(&self.state_file, inner.state.format());
        remove_line(&self.skipped, name);
    }

    /// Write a contributed or synced source (a scene or a cut).
    fn put_source(&self, kind: &str, name: &str, bytes: &[u8]) -> bool {
        let path = match kind {
            "scene" => scene::file(&self.root, name),
            "cut" => Some(self.root.join("cuts").join(format!("{name}.js"))),
            _ => None,
        };
        let Some(path) = path else {
            return false;
        };
        std::fs::write(path, bytes).is_ok()
    }

    /// Write a thumb (a jpeg) for a piece.
    fn put_thumb(&self, kind: &str, name: &str, bytes: &[u8]) -> bool {
        let path = if kind == "cut" {
            self.root.join("cuts").join(format!("{name}.jpg"))
        } else {
            return crate::scenes::keep_jpeg(name, bytes);
        };
        std::fs::write(path, bytes).is_ok()
    }

}

/// The store, set once the show is built (it needs the scene and cut names).
static STORE: OnceLock<Arc<Store>> = OnceLock::new();

/// Hand the store to the routes, once the show knows its scenes and cuts.
pub fn init(store: Arc<Store>) {
    let _ = STORE.set(store);
}

/// The library contract's routes, served beside the tracker's.
pub fn router() -> axum::Router {
    axum::Router::new()
        .route("/api/v1z/library", axum::routing::get(listing_route))
        .route(
            "/api/v1z/piece",
            axum::routing::get(piece_route)
                .put(put_piece)
                .patch(patch_route)
                .delete(delete_piece),
        )
        .route(
            "/api/v1z/thumb",
            axum::routing::get(thumb_route).put(put_thumb),
        )
        .route("/api/v1z/look", axum::routing::put(put_look).delete(delete_look))
}

fn store() -> Option<Arc<Store>> {
    STORE.get().cloned()
}

/// The saved look by name, for the frame loop to fire it.
pub fn look(name: &str) -> Option<Look> {
    store().and_then(|s| s.inner.lock().unwrap().looks.get(name).cloned())
}

/// Append a name to `skipped.txt` once (the show's own runtime avoids share
/// the same list, so the file is never rewritten whole).
fn append_line(file: &std::path::Path, name: &str) {
    let have = std::fs::read_to_string(file).unwrap_or_default();
    if have.lines().any(|l| l == name) {
        return;
    }
    let mut text = have;
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(name);
    text.push('\n');
    let _ = std::fs::write(file, text);
}

/// Remove one name from `skipped.txt`, keeping every other line (the show's
/// runtime avoids among them).
fn remove_line(file: &std::path::Path, name: &str) {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let kept: String = text
        .lines()
        .filter(|l| *l != name)
        .fold(String::new(), |mut s, l| {
            s.push_str(l);
            s.push('\n');
            s
        });
    let _ = std::fs::write(file, kept);
}

#[derive(Deserialize)]
struct PieceQuery {
    kind: String,
    name: String,
}

#[derive(Deserialize)]
struct LookQuery {
    name: String,
}

async fn listing_route() -> Response {
    match store() {
        Some(s) => Json(s.listing()).into_response(),
        None => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

async fn piece_route(Query(q): Query<PieceQuery>) -> Response {
    if !library::valid_kind(&q.kind) || library::bad_name(&q.name) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    match store().and_then(|s| s.source(&q.kind, &q.name)) {
        Some(bytes) => typed("text/plain; charset=utf-8", bytes),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn thumb_route(Query(q): Query<PieceQuery>) -> Response {
    if !library::valid_kind(&q.kind) || library::bad_name(&q.name) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    match store().and_then(|s| s.thumb(&q.kind, &q.name)) {
        Some(bytes) => ([(header::CONTENT_TYPE, "image/jpeg")], bytes).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn patch_route(Query(q): Query<PieceQuery>, Json(patch): Json<Patch>) -> Response {
    if !library::valid_kind(&q.kind) || library::bad_name(&q.name) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    if let Some(s) = store() {
        s.patch(&q.kind, &q.name, &patch);
    }
    StatusCode::NO_CONTENT.into_response()
}

async fn put_piece(
    Query(q): Query<PieceQuery>,
    _rev: axum::http::HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    // a contribution or a sync: kinds scene and cut only, a source bounded in
    // size. The X-Rev header names the source's rev, checked by the sync job.
    if !matches!(q.kind.as_str(), "scene" | "cut") || library::bad_name(&q.name) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    if body.len() > MAX_SOURCE {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    }
    let _ = _rev;
    match store() {
        Some(s) if s.put_source(&q.kind, &q.name, &body) => StatusCode::NO_CONTENT.into_response(),
        _ => StatusCode::BAD_REQUEST.into_response(),
    }
}

async fn put_thumb(Query(q): Query<PieceQuery>, body: axum::body::Bytes) -> Response {
    if !library::valid_kind(&q.kind) || library::bad_name(&q.name) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    if body.len() > MAX_THUMB {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    }
    match store() {
        Some(s) if s.put_thumb(&q.kind, &q.name, &body) => StatusCode::NO_CONTENT.into_response(),
        _ => StatusCode::BAD_REQUEST.into_response(),
    }
}

async fn delete_piece(Query(q): Query<PieceQuery>) -> Response {
    if !library::valid_kind(&q.kind) || library::bad_name(&q.name) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    if let Some(s) = store() {
        s.delete_piece(&q.kind, &q.name);
    }
    StatusCode::NO_CONTENT.into_response()
}

async fn put_look(Query(q): Query<LookQuery>, Json(look): Json<Look>) -> Response {
    if library::bad_name(&q.name) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let mut look = look;
    look.name = q.name;
    match store() {
        Some(s) => match s.save_look(look) {
            Some(_) => StatusCode::BAD_REQUEST.into_response(),
            None => StatusCode::NO_CONTENT.into_response(),
        },
        None => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

async fn delete_look(Query(q): Query<LookQuery>) -> Response {
    if library::bad_name(&q.name) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    if let Some(s) = store() {
        s.delete_look(&q.name);
    }
    StatusCode::NO_CONTENT.into_response()
}

fn typed(mime: &'static str, body: impl IntoResponse) -> Response {
    (
        [
            (header::CONTENT_TYPE, mime),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        body,
    )
        .into_response()
}

//! An answer's pictures and videos on the page (v1 routes/sessions.js `/sessions/:id/file` and `/reveal`): the
//! file a block named, served from the task's computer (videos answer Range, so the player can seek; Safari won't
//! play one without), and Show in folder there. Which file may go is `wisp_runtime_core::media` (sans-IO).
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};
use wisp_kernel::http::{Request, Response, Route};
use wisp_kernel::{Result as WireResult, WireError};
use wisp_runtime_core::doc::{MAX_KEPT_DOC, doc_plan, expand_tilde, is_doc_ext, kept_doc, utf8_prefix};
use wisp_runtime_core::media::{MediaFile, SNIFF_LEN, content_fits, doc_file, keep_plan, kept, media_file, mime, named, resolve, sized};
use wisp_runtime_core::walk;

use crate::error::{Result, RuntimeError};
use crate::plugin::{Slot, rt};
use crate::runtime::Runtime;

/// A picture goes out unable to run anything (an SVG's scripts), and never sniffed into a page.
const MEDIA_CSP: &str = "default-src 'none'; style-src 'unsafe-inline'; img-src data:";

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from)
}

/// Folders this task works in: its cwd, its worktree paths (if any), and extra project dirs, deduplicated.
fn task_dirs(s: &wisp_runtime_api::model::Session) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut push = |raw: &str| {
        if raw.is_empty() {
            return;
        }
        let p = PathBuf::from(raw);
        if p.is_absolute() && !dirs.contains(&p) {
            dirs.push(p);
        }
    };
    push(&s.cwd);
    if let Some(wt) = s.ext.get("wisp.worktrees") {
        for key in ["cwd", "path", "root"] {
            if let Some(v) = wt.get(key).and_then(Value::as_str) {
                push(v);
            }
        }
    }
    for d in &s.dirs {
        push(d);
    }
    dirs
}

/// Reads at most `max` bytes from one open handle (no TOCTOU swap), returning `(text, truncated)`.
async fn read_doc(path: &Path, max: u64) -> Option<(String, bool)> {
    use tokio::io::AsyncReadExt as _;
    let file = tokio::fs::File::open(path).await.ok()?;
    if !file.metadata().await.ok()?.is_file() {
        return None;
    }
    let cap = usize::try_from(max).ok()?;
    let mut buf = Vec::with_capacity(cap.min(64 * 1024));
    file.take(max.saturating_add(1)).read_to_end(&mut buf).await.ok()?;
    let truncated = buf.len() > cap;
    if truncated {
        buf.truncate(cap);
    }
    Some((utf8_prefix(&buf)?, truncated))
}

/// The code `file` holds, from inside one of `dirs`.
async fn code_of(dirs: &[PathBuf], file: &str) -> Option<String> {
    for d in dirs {
        let at = resolve(d, file);
        let (Ok(real), Ok(root)) = (wisp_proc::canonical(&at).await, wisp_proc::canonical(d).await) else { continue };
        if !real.starts_with(&root)
            || wisp_envmask::is_env_file(&at.to_string_lossy())
            || wisp_envmask::is_env_file(&real.to_string_lossy())
        {
            continue;
        }
        if let Some((text, _)) = read_doc(&real, MAX_KEPT_DOC).await {
            return Some(text);
        }
    }
    None
}

/// The file manager on `path` (v1 `revealInFolder`): Finder selects it, Explorer too, elsewhere its folder opens.
#[must_use]
pub fn reveal_argv(os: &str, path: &str) -> (&'static str, Vec<String>) {
    match os {
        "macos" => ("open", vec!["-R".into(), path.into()]),
        "windows" => ("explorer", vec![format!("/select,{path}")]),
        _ => ("xdg-open", vec![Path::new(path).parent().map_or_else(|| path.to_owned(), |d| d.display().to_string())]),
    }
}

/// What a `Range` header asks of a file of `size` bytes (one range, as players ask).
#[derive(Debug, PartialEq, Eq)]
enum Span {
    Whole,
    Part(u64, u64),
    Unsatisfiable,
}

fn range(h: Option<&str>, size: u64) -> Span {
    let parse = || -> Option<Span> {
        let spec = h?.trim().strip_prefix("bytes=")?;
        if spec.contains(',') || size == 0 {
            return None;
        }
        let (a, b) = spec.split_once('-')?;
        let (a, b) = match (a.trim(), b.trim()) {
            ("", n) => (size.saturating_sub(n.parse().ok()?), size - 1),
            // open-ended: a chunk, and the player asks for the next
            (a, "") => {
                let a: u64 = a.parse().ok()?;
                (a, a.saturating_add(CHUNK - 1).min(size - 1))
            }
            (a, b) => (a.parse().ok()?, b.parse::<u64>().ok()?.min(size - 1)),
        };
        Some(if a <= b && a < size { Span::Part(a, b) } else { Span::Unsatisfiable })
    };
    parse().unwrap_or(Span::Whole)
}

/// Whether `p`'s first bytes are the picture or video its extension says (`content_fits`).
async fn fits(p: &Path) -> bool {
    use tokio::io::AsyncReadExt as _;
    let Ok(file) = tokio::fs::File::open(p).await else { return false };
    let mut head = Vec::with_capacity(SNIFF_LEN);
    file.take(SNIFF_LEN as u64).read_to_end(&mut head).await.is_ok() && content_fits(p, &head)
}

/// `from` copied to `to` when it's a file of at most `max` bytes whose bytes are what its name says: checked and
/// copied through one open handle, so a file swapped for a link to a secret in between is never copied.
async fn copy_fitting(from: &Path, to: &Path, max: u64) -> bool {
    use tokio::io::{AsyncReadExt as _, AsyncSeekExt as _};
    let Ok(mut file) = tokio::fs::File::open(from).await else { return false };
    if !file.metadata().await.is_ok_and(|m| m.is_file() && m.len() <= max) {
        return false;
    }
    let mut head = Vec::with_capacity(SNIFF_LEN);
    if (&mut file).take(SNIFF_LEN as u64).read_to_end(&mut head).await.is_err()
        || !content_fits(from, &head)
        || file.rewind().await.is_err()
    {
        return false;
    }
    let Ok(mut out) = tokio::fs::File::create(to).await else { return false };
    let copied = tokio::io::copy(&mut file.take(max), &mut out).await.is_ok();
    if !copied {
        let _ = tokio::fs::remove_file(to).await;
    }
    copied
}

/// How wide and tall the picture at `p` is, from its first bytes.
async fn shape_of(p: &Path) -> Option<[u32; 2]> {
    use tokio::io::AsyncReadExt as _;
    use wisp_runtime_api::shape::{HEAD, shape};
    let mut head = Vec::new();
    tokio::fs::File::open(p).await.ok()?.take(HEAD as u64).read_to_end(&mut head).await.ok()?;
    shape(&head)
}

impl Runtime {
    /// v1 `keepImages`: every local picture or video the answer shows is copied into `~/.wisp/shots/<task>/` and its
    /// block names the copy (`source` keeps the original), so it still shows once /tmp is cleared. One that's gone,
    /// too large or unreadable stays as it was.
    pub(crate) async fn keep_media(&self, s: &wisp_runtime_api::model::Session, turn: &str, blocks: &mut [Value]) {
        let Some(root) = self.host.shots() else { return };
        let shots = root.join(s.id.as_str());
        // a relative path of a task with no folder would be read from the server's own folder: never copied
        for k in keep_plan(Path::new(&s.cwd), blocks, turn, &shots).into_iter().filter(|k| k.from.is_absolute()) {
            // a copy only of what is the picture or video it says (never a secret behind a `.png` link)
            if tokio::fs::create_dir_all(&shots).await.is_err() || !copy_fitting(&k.from, &k.to, k.max).await {
                continue;
            }
            if let Some(b) = blocks.get_mut(k.index) {
                kept(b, &k);
                if let Some(p) = b.pointer_mut(&k.at) {
                    sized(p, shape_of(&k.to).await);
                }
            }
        }
    }

    /// v1 `Store.keepDocs`: every `doc` block's file is snapshotted into the turn (`text`, `abs`, and `truncated`
    /// past 512 KiB) so it still reads the same once the file changes, moves or its worktree goes. Outside the task's
    /// folders (links followed), only document extensions ([`wisp_runtime_core::doc::DOC_EXTS`]) are read; `.env`
    /// files and binary files are never snapshotted.
    pub(crate) async fn keep_docs(&self, s: &wisp_runtime_api::model::Session, blocks: &mut [Value]) {
        let dirs = task_dirs(s);
        let dir_refs: Vec<&Path> = dirs.iter().map(PathBuf::as_path).collect();
        let home = home_dir();
        let plan = doc_plan(&dir_refs, home.as_deref(), blocks);
        if plan.is_empty() {
            return;
        }
        let mut roots = Vec::with_capacity(dirs.len());
        for d in &dirs {
            if let Ok(real) = wisp_proc::canonical(d).await {
                roots.push(real);
            }
        }
        for k in plan {
            let mut found = None;
            for cand in k.candidates {
                if cand.is_absolute() && tokio::fs::metadata(&cand).await.is_ok_and(|m| m.is_file()) {
                    found = Some(cand);
                    break;
                }
            }
            let Some(cand) = found else { continue };
            let Ok(real) = wisp_proc::canonical(&cand).await else { continue };
            if wisp_envmask::is_env_file(&cand.to_string_lossy()) || wisp_envmask::is_env_file(&real.to_string_lossy()) {
                continue;
            }
            let inside = roots.iter().any(|r| real.starts_with(r));
            if !(inside || (is_doc_ext(&cand) && is_doc_ext(&real))) {
                continue;
            }
            if let Some((text, truncated)) = read_doc(&real, MAX_KEPT_DOC).await
                && let Some(b) = blocks.get_mut(k.index)
            {
                kept_doc(b, text, &cand, truncated);
            }
        }
    }

    /// Every `walk` block's lines are read into it (ADR-0272), from files inside the task's folders alone: links followed,
    /// `.env` files never.
    pub(crate) async fn keep_walks(&self, s: &wisp_runtime_api::model::Session, blocks: &mut [Value]) {
        for b in blocks {
            for file in walk::wanted(b) {
                if let Some(text) = code_of(&task_dirs(s), &file).await {
                    walk::fill(b, &file, &text);
                }
            }
        }
    }

    /// Blocks shown before their turn is over (a call's screen, ADR-0272), as they'll be kept with it: the pictures copied,
    /// a walk's lines and a document read. The error says what can't be shown, for the agent.
    ///
    /// # Errors
    /// No such task, or a walk with nothing to show.
    pub async fn ready_blocks(&self, id: &str, mut blocks: Vec<Value>) -> Result<Vec<Value>> {
        let s = self.repo.session(id).await?;
        // several may be shown in one turn: each its own copies
        self.keep_media(&s, &format!("shown-{}", wisp_kernel::ids::uuid7()), &mut blocks).await;
        self.keep_docs(&s, &mut blocks).await;
        self.keep_walks(&s, &mut blocks).await;
        match blocks.iter().filter(|b| b["type"] == "walk").find_map(walk::wrong) {
            Some(why) => Err(RuntimeError::Invalid(why)),
            None => Ok(blocks),
        }
    }

    /// The file `asked` names for task `id`, if a page may load it.
    ///
    /// # Errors
    /// No such task, or the store failed.
    pub async fn media(&self, id: &str, asked: &str) -> Result<Option<MediaFile>> {
        let s = self.repo.session(id).await?;
        let turns = self.repo.turns(id, None, None).await?;
        let blocks: Vec<Value> = turns.into_iter().filter_map(|t| t.presentation).flat_map(|p| p.blocks).collect();
        let mut blocks = named(&blocks);
        let dir = PathBuf::from(&s.cwd);
        // what's on disk is read first: the core decides without touching it. Only the paths `media_file` can ask
        // about are looked at: the one asked, and the fields of a picture or video block naming it (a long task's
        // every block, statted on each request, kept a picture waiting)
        let wanted = resolve(&dir, asked);
        // wisp's own copy, on a call's screen before its turn is over: no block of a turn names it yet
        if self.host.shots().is_some_and(|r| wanted.starts_with(r.join(s.id.as_str()))) {
            blocks.push(json!({ "type": "image", "path": asked }));
        }
        let mut named = vec![wanted.clone()];
        for b in &blocks {
            let fields: Vec<PathBuf> =
                ["path", "src", "source"].iter().filter_map(|k| b.get(*k).and_then(Value::as_str)).map(|v| resolve(&dir, v)).collect();
            if fields.contains(&wanted) {
                named.extend(fields);
            }
        }
        let mut seen = std::collections::HashMap::new();
        for p in named {
            if let std::collections::hash_map::Entry::Vacant(e) = seen.entry(p) {
                // relative only when the task has no folder: it'd be the server's own folder's file
                let is = e.key().is_absolute() && tokio::fs::metadata(e.key()).await.is_ok_and(|m| m.is_file());
                e.insert(is);
            }
        }
        let Some(mut f) = media_file(&dir, asked, &blocks, &|p| seen.get(p).copied().unwrap_or(false)) else { return Ok(None) };
        // a link in the folder that points out of it is outside too
        if !f.outside {
            let (real, root) = (wisp_proc::canonical(&f.path).await, wisp_proc::canonical(&dir).await);
            f.outside = !matches!((real, root), (Ok(real), Ok(root)) if real.starts_with(&root));
        }
        if f.outside && !fits(&f.path).await {
            tracing::warn!(task = id, path = %f.path.display(), "not served: its bytes aren't the picture or video its name says");
            return Ok(None);
        }
        Ok(Some(f))
    }

    /// What Save to My Stuff copies (v1 routes/stuff.js `taskFile`): a picture or video the answer showed (wisp's
    /// copy once kept), a doc block's file, or any file inside the task's folder (a link out of it stays out). None:
    /// gone, or not the task's to give.
    ///
    /// # Errors
    /// No such task, or the store failed.
    pub async fn task_file(&self, id: &str, asked: &str) -> Result<Option<PathBuf>> {
        if asked.is_empty() {
            return Ok(None);
        }
        if let Some(f) = self.media(id, asked).await? {
            return Ok(Some(f.path));
        }
        let s = self.repo.session(id).await?;
        let dir = PathBuf::from(&s.cwd);
        let asked_path = expand_tilde(asked, home_dir().as_deref()).map_or_else(|| asked.to_owned(), |p| p.display().to_string());
        let at = resolve(&dir, &asked_path);
        // relative only when the task has no folder: the server's own folder is never the task's
        if !at.is_absolute() || !tokio::fs::metadata(&at).await.is_ok_and(|m| m.is_file()) {
            return Ok(None);
        }
        let blocks: Vec<Value> =
            self.repo.turns(id, None, None).await?.into_iter().filter_map(|t| t.presentation).flat_map(|p| p.blocks).collect();
        // a doc block named it outside the folder: only a document (an agent told to name `~/.ssh/id_rsa` in a doc
        // block gets nothing copied); one inside is checked as any file there is, links followed
        if let Some(doc) = doc_file(&dir, &asked_path, &blocks, &|_| true).filter(|p| !p.starts_with(&dir) && is_doc_ext(p)) {
            return Ok(Some(doc));
        }
        let (real, root) = (wisp_proc::canonical(&at).await, wisp_proc::canonical(&dir).await);
        Ok(matches!((real, root), (Ok(real), Ok(root)) if real.starts_with(&root)).then_some(at))
    }

    /// Show in folder (v1 POST /sessions/:id/reveal): a picture's or video's (where the agent saved it, else the
    /// file shown), or a doc block's file.
    ///
    /// # Errors
    /// The file is gone, or the task isn't here.
    pub async fn reveal(&self, id: &str, asked: &str) -> Result<Value> {
        let file = if let Some(f) = self.media(id, asked).await? {
            f.source.unwrap_or(f.path)
        } else {
            let s = self.repo.session(id).await?;
            let blocks: Vec<Value> =
                self.repo.turns(id, None, None).await?.into_iter().filter_map(|t| t.presentation).flat_map(|p| p.blocks).collect();
            let dir = PathBuf::from(&s.cwd);
            let asked_path = expand_tilde(asked, home_dir().as_deref()).map_or_else(|| asked.to_owned(), |p| p.display().to_string());
            let at = resolve(&dir, &asked_path);
            let is = at.is_absolute() && tokio::fs::metadata(&at).await.is_ok_and(|m| m.is_file());
            doc_file(&dir, &asked_path, &blocks, &|_| is).ok_or_else(|| RuntimeError::Invalid("That file is gone.".into()))?
        };
        let file = file.display().to_string();
        let (bin, args) = reveal_argv(std::env::consts::OS, &file);
        let opened = self.proc.exec(bin, &args, wisp_proc::ExecOpts::default()).await.is_ok_and(|r| r.exit.success());
        Ok(json!({ "ok": opened, "path": file }))
    }
}

/// The most an open-ended range (`bytes=0-`, a player's first ask) gets at once: the player starts on it and asks
/// for the rest, instead of waiting for a whole recording to be read into memory first.
const CHUNK: u64 = 4 * 1024 * 1024;

/// A validator for the file as it is now: its size and when it last changed.
fn etag(meta: &std::fs::Metadata) -> String {
    let at = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
    format!("\"{:x}-{at:x}\"", meta.len())
}

/// Whether `If-None-Match` already names `tag` (the browser's copy is current).
fn current(asked: Option<&str>, tag: &str) -> bool {
    asked.is_some_and(|h| h.split(',').any(|t| t.trim() == tag || t.trim() == "*"))
}

async fn serve(slot: Slot, req: Request) -> WireResult<Response> {
    use tokio::io::{AsyncReadExt as _, AsyncSeekExt as _};
    let r = rt(&slot)?;
    let id = req.param("id").unwrap_or_default().to_owned();
    let asked = req.query("path").unwrap_or_default().to_owned();
    let not_found = || Response::Json { status: 404, body: json!({ "error": "not found" }) };
    let Some(f) = r.media(&id, &asked).await.map_err(WireError::from)? else { return Ok(not_found()) };
    // one open handle: what's checked is what's sent
    let Ok(mut file) = tokio::fs::File::open(&f.path).await else { return Ok(not_found()) };
    let Ok(meta) = file.metadata().await else { return Ok(not_found()) };
    if !meta.is_file() {
        return Ok(not_found());
    }
    let mut head = Vec::with_capacity(SNIFF_LEN);
    // the bytes that go out are checked themselves: the file may have been swapped since `media` looked
    if (&mut file).take(SNIFF_LEN as u64).read_to_end(&mut head).await.is_err() || !content_fits(&f.path, &head) {
        return Ok(not_found());
    }
    let ty = mime(&f.path).to_owned();
    let size = meta.len();
    let tag = etag(&meta);
    // wisp's own copy (`~/.wisp/shots/<task>/<turn>-<i>`) never changes: kept a day, so scrolling back or opening the
    // viewer shows it at once; a file the agent may still rewrite is asked again, and a 304 when it hasn't changed
    let kept = r.host.shots().is_some_and(|d| f.path.starts_with(d));
    let cache = if kept { "private, max-age=86400" } else { "private, no-cache" };
    let mut headers = vec![
        ("accept-ranges".into(), "bytes".into()),
        ("x-content-type-options".into(), "nosniff".into()),
        ("content-security-policy".into(), MEDIA_CSP.into()),
        ("etag".into(), tag.clone()),
        ("cache-control".into(), cache.into()),
    ];
    if current(req.header("if-none-match"), &tag) {
        return Ok(Response::Bytes { status: 304, content_type: ty, body: Vec::new(), headers });
    }
    let (status, from, to) = match range(req.header("range"), size) {
        Span::Whole => (200, 0, size.saturating_sub(1)),
        Span::Unsatisfiable => {
            return Ok(Response::Bytes {
                status: 416,
                content_type: "text/plain".into(),
                body: Vec::new(),
                headers: vec![("content-range".into(), format!("bytes */{size}"))],
            });
        }
        Span::Part(a, b) => {
            headers.push(("content-range".into(), format!("bytes {a}-{b}/{size}")));
            (206, a, b)
        }
    };
    let want = if size == 0 { 0 } else { to - from + 1 };
    let mut body = Vec::with_capacity(usize::try_from(want).unwrap_or(0));
    if file.seek(std::io::SeekFrom::Start(from)).await.is_err() || file.take(want).read_to_end(&mut body).await.is_err() {
        return Ok(not_found());
    }
    Ok(Response::Bytes { status, content_type: ty, body, headers })
}

/// GET /api/sessions/:id/file?path=… (an `image`/`video` block's file).
pub fn route(slot: &Slot) -> Route {
    let slot = slot.clone();
    Route {
        method: "GET",
        pattern: "/sessions/:id/file",
        permission: "runtime:read",
        doc: false,
        summary: "A picture or video an answer showed",
        raw: false,
        max_body: None,
        handler: Arc::new(move |_ctx, _call, req| Box::pin(serve(slot.clone(), req))),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_the_browser_already_has_is_not_sent_again() {
        let tag = "\"a-1\"";
        assert!(current(Some("\"a-1\""), tag));
        assert!(current(Some("\"b-2\", \"a-1\""), tag));
        assert!(current(Some("*"), tag));
        assert!(!current(Some("\"a-2\""), tag));
        assert!(!current(None, tag));
    }

    #[test]
    fn a_video_answers_one_range_and_reveal_opens_the_file_manager_v1_media_route() {
        assert_eq!(range(None, 10), Span::Whole);
        assert_eq!(range(Some("bytes=0-"), 10), Span::Part(0, 9));
        assert_eq!(range(Some("bytes=2-4"), 10), Span::Part(2, 4));
        assert_eq!(range(Some("bytes=-3"), 10), Span::Part(7, 9));
        assert_eq!(range(Some("bytes=5-99"), 10), Span::Part(5, 9));
        assert_eq!(range(Some("bytes=12-"), 10), Span::Unsatisfiable);
        assert_eq!(range(Some("bytes=0-1,4-5"), 10), Span::Whole);
        assert_eq!(range(Some("bytes=0-"), 3 * CHUNK), Span::Part(0, CHUNK - 1));
        assert_eq!(range(Some("bytes=10-"), 3 * CHUNK), Span::Part(10, CHUNK + 9));
        assert_eq!(range(Some("bytes=0-"), CHUNK + 5), Span::Part(0, CHUNK - 1));
        assert_eq!(reveal_argv("macos", "/s/a.png"), ("open", vec!["-R".to_owned(), "/s/a.png".to_owned()]));
        assert_eq!(reveal_argv("linux", "/s/a.png"), ("xdg-open", vec!["/s".to_owned()]));
        assert_eq!(reveal_argv("windows", "C:\\s\\a.png").1, vec!["/select,C:\\s\\a.png".to_owned()]);
    }
}

//! What *Keep it* keeps (ADR-0230): the plugin as its card showed it. Its folder is where its agent goes on writing, so
//! what wisp knows of it is kept apart from it, in `<plugins>/.kept/<name>` (hidden: never loaded as a plugin of its own):
//!
//! - `plugin/`: its manifest, modules, pages, pictures and shaders as they were kept: these run, and only the permissions in there are given. The
//!   next *Keep it* replaces it. A program of its own still runs from its folder, which holds what that program writes.
//! - `mark`: what was kept, as one word.
//! - `trusted`: you trusted what was kept. In its folder an agent could write that itself.
//! - `folder`: its folder is what runs (`wisp plugin enable` on one you're writing), so nothing is kept of it.
//! - `on`: when it was last turned on, so the look you turned on last is the one you see.
//!
//! A plugin is read once, whole, as a [`Shot`]: what's shown, checked and kept is the same reading, never a later one.
//! The disk work blocks: at start it may, and anywhere else it runs apart ([`apart`]).

use std::fmt::Write as _;
use std::io;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use wisp_kernel::{Manifest, Result, WireError};
use wisp_plugins_core::offer;

use crate::install::{self, MANIFEST, slug};
use crate::remote::{self, RemoteUi};

/// `mark` for "whatever its folder holds now": someone writing their own plugin.
pub const FOLDER: &str = "folder";
/// Where all of it is.
const KEPT: &str = ".kept";
/// The mark a trusted plugin had in its own folder before it was kept apart from it.
const OLD_TRUST: &str = ".wisp-trusted";
/// The longest manifest wisp reads.
const MANIFEST_MAX: u64 = 1024 * 1024;
/// A program's file larger than this is told apart by its stamp, not read.
const CODE_MAX: u64 = 32 * 1024 * 1024;
/// The most of a program's code read in all: what's over is told apart by its stamp.
const CODE_ALL: u64 = 128 * 1024 * 1024;
/// The most files a program's folder may hold: all of them are looked at before it's kept.
const FILES: usize = 50_000;
/// The files a program is made of, as their names end: what it writes for itself rarely ends so.
const CODE: [&str; 19] =
    ["js", "mjs", "cjs", "ts", "mts", "tsx", "jsx", "py", "rb", "pl", "php", "lua", "sh", "bash", "zsh", "ps1", "bat", "cmd", "wasm"];

fn hex(h: Sha256) -> String {
    let mut out = String::new();
    for b in h.finalize().iter().take(16) {
        let _ = write!(out, "{b:02x}");
    }
    out
}

fn add(h: &mut Sha256, what: &[u8]) {
    h.update(what.len().to_le_bytes());
    h.update(what);
}

async fn apart<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> io::Result<T> {
    tokio::task::spawn_blocking(f).await.map_err(io::Error::other)
}

fn failed(e: &io::Error) -> WireError {
    WireError::internal(format!("It couldn't be kept: {e}"))
}

/// A file's bytes, if it's a real file of `max` at most: a pipe would never end, and a device might not either.
pub(crate) fn bytes(at: &Path, max: u64) -> io::Result<Vec<u8>> {
    use std::io::Read as _;
    let no = |why: &str| io::Error::new(io::ErrorKind::InvalidData, why.to_owned());
    let mut how = std::fs::OpenOptions::new();
    how.read(true);
    // a pipe opens at once, and what was opened is what's looked at: it may take the file's place at any moment
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut how, if cfg!(target_os = "linux") { 0o4000 } else { 4 });
    let file = how.open(at)?;
    if !file.metadata()?.is_file() {
        return Err(no("it isn't a file"));
    }
    let mut out = Vec::new();
    file.take(max + 1).read_to_end(&mut out)?;
    if out.len() as u64 > max { Err(no("it's too large")) } else { Ok(out) }
}

/// The manifest in `dir`, as text.
pub fn manifest_blocking(dir: &Path) -> io::Result<String> {
    String::from_utf8(bytes(&dir.join(MANIFEST), MANIFEST_MAX)?).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

pub async fn manifest(dir: &Path) -> io::Result<String> {
    let dir = dir.to_owned();
    apart(move || manifest_blocking(&dir)).await?
}

/// A plugin's folder as it was at one moment.
#[derive(Debug, Clone)]
pub struct Shot {
    pub text: String,
    pub manifest: Manifest,
    modules: Vec<(String, String)>,
    pictures: Vec<(String, remote::Picture)>,
    /// its manifest, everything it draws with, and its program's code
    pub mark: String,
    /// the same with every file of a program's folder: nothing in there has run yet, so nothing in there may change
    pub whole: String,
    /// what a program uses that isn't in its folder: a file its command names, a link that leads out
    outside: Vec<String>,
}

impl Shot {
    pub fn read_blocking(dir: &Path) -> Result<Self> {
        let text = manifest_blocking(dir).map_err(|e| WireError::not_found(format!("{MANIFEST}: {e}")))?;
        let manifest = Manifest::parse(&text)?;
        let modules = remote::modules(dir, &manifest);
        let pictures = remote::pictures(dir, &manifest);
        let mut h = Sha256::new();
        add(&mut h, text.as_bytes());
        for (path, module) in &modules {
            add(&mut h, path.as_bytes());
            add(&mut h, module.as_bytes());
        }
        for (path, picture) in &pictures {
            add(&mut h, path.as_bytes());
            add(&mut h, picture.as_deref().unwrap_or_default());
        }
        let mut all = h.clone();
        let mut outside = Vec::new();
        if let Some(command) = manifest.exec() {
            let its = files(dir, &command)?;
            let mut left = CODE_ALL;
            for (path, code) in its.list {
                let name = path.strip_prefix(dir).unwrap_or(&path).to_string_lossy().into_owned();
                let stamp = stamp(&path);
                if code {
                    add(&mut h, name.as_bytes());
                    let what = bytes(&path, CODE_MAX.min(left)).unwrap_or_else(|_| stamp.clone().into_bytes());
                    // one too large was read up to there all the same
                    left = left.saturating_sub(std::fs::metadata(&path).map_or(0, |m| m.len().min(CODE_MAX)));
                    add(&mut h, &what);
                }
                add(&mut all, name.as_bytes());
                add(&mut all, stamp.as_bytes());
            }
            outside = its.outside;
            add(&mut all, hex(h.clone()).as_bytes());
        }
        let mark = hex(h);
        let whole = if manifest.exec().is_some() { hex(all) } else { mark.clone() };
        Ok(Self { text, manifest, modules, pictures, mark, whole, outside })
    }

    pub async fn read(dir: &Path) -> Result<Self> {
        let dir = dir.to_owned();
        apart(move || Self::read_blocking(&dir)).await.map_err(|e| failed(&e))?
    }

    /// What it draws. A module that isn't there, or is too large, is left out.
    pub fn ui(&self) -> Vec<RemoteUi> {
        remote::ui(&self.manifest, &self.modules)
    }

    /// Everything it would do, one line each: what its manifest says, and what of its program is somewhere else.
    pub fn does(&self, commands: &[wisp_kernel::CommandInfo]) -> Vec<offer::Does> {
        let mut out = offer::does(&self.manifest, commands);
        if let Some(first) = self.outside.first() {
            let more = if self.outside.len() > 1 { format!(" and {} more", self.outside.len() - 1) } else { String::new() };
            out.push(offer::Does { kind: "runs".into(), text: format!("Its program uses files outside its folder: {first}{more}") });
        }
        out
    }

    pub fn files(&self) -> std::collections::BTreeMap<String, String> {
        self.modules.iter().cloned().collect()
    }

    /// Its pictures, each with what's wrong with it.
    pub fn pictures(&self) -> wisp_plugins_core::check::Pictures {
        self.pictures.iter().map(|(path, p)| (path.clone(), p.as_ref().map(|_| ()).map_err(Clone::clone))).collect()
    }
}

/// A program's files in order, each with whether it's code; and what it uses from somewhere else.
#[derive(Default)]
struct Files {
    list: Vec<(PathBuf, bool)>,
    outside: Vec<String>,
}

/// Every file under `dir`, and those its command names elsewhere. Code is what the command names, or what reads as code.
/// A link to a folder isn't followed: in here its files are seen anyway, and elsewhere they aren't its own.
fn files(dir: &Path, command: &[String]) -> Result<Files> {
    let whole = wisp_proc::canonical_blocking(dir).map_err(|e| failed(&e))?;
    let away = |at: &Path| wisp_proc::canonical_blocking(at).ok().filter(|t| !t.starts_with(&whole));
    let (mut out, mut named) = (Files::default(), Vec::new());
    for (i, word) in command.iter().enumerate() {
        // `--import=../x.mjs` names one too
        for w in [word.as_str(), word.rsplit('=').next().unwrap_or_default()] {
            let at = dir.join(w.trim_start_matches("./"));
            if w.is_empty() || named.contains(&at) {
                continue;
            }
            if let Some(real) = away(&at) {
                out.outside.push(real.display().to_string());
                if real.is_file() {
                    // the program itself, when it's one of this computer's, is updated without being another one
                    out.list.push((real, i > 0));
                }
            }
            named.push(at);
        }
    }
    let mut left = vec![dir.to_owned()];
    while let Some(d) = left.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let at = e.path();
            let link = e.file_type().is_ok_and(|t| t.is_symlink());
            if at.is_dir() && !link {
                left.push(at);
                continue;
            }
            if link && let Some(real) = away(&at) {
                out.outside.push(real.display().to_string());
            }
            let ends = at.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
            let code = CODE.contains(&ends.as_str()) || e.file_name() == "package.json" || named.contains(&at);
            out.list.push((at, code));
            if out.list.len() > FILES {
                return Err(WireError::invalid(format!("{} holds more than {FILES} files: too many to look at", dir.display())));
            }
        }
    }
    out.list.sort();
    out.outside.sort();
    out.outside.dedup();
    Ok(out)
}

/// Whether a file is the same one, without reading it: how long it is and when it last changed.
fn stamp(at: &Path) -> String {
    let Ok(m) = std::fs::metadata(at) else { return String::new() };
    let when = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
    #[cfg(unix)]
    let more = {
        use std::os::unix::fs::MetadataExt as _;
        format!("{} {} {}", m.ino(), m.ctime(), m.ctime_nsec())
    };
    #[cfg(not(unix))]
    let more = "";
    format!("{} {when} {more}", m.len())
}

/// What's kept of one plugin. `user.a.b` and `user.a-b` share a folder's name, and never this one.
fn record(root: &Path, id: &str) -> PathBuf {
    let mut h = Sha256::new();
    h.update(id.as_bytes());
    root.join(KEPT).join(format!("{}.{}", slug(id), hex(h)))
}

fn copy_of(root: &Path, id: &str) -> PathBuf {
    record(root, id).join("plugin")
}

/// Where the manifest and the modules of the plugin that runs are read from.
pub fn home(root: &Path, id: &str) -> PathBuf {
    let copy = copy_of(root, id);
    if copy.join(MANIFEST).is_file() { copy } else { root.join(slug(id)) }
}

/// Where the plugin itself runs: a program in its own folder, anything else where it's read from.
pub fn place(root: &Path, m: &Manifest) -> PathBuf {
    if m.exec().is_some() { root.join(slug(&m.id)) } else { home(root, &m.id) }
}

pub fn has_copy(root: &Path, id: &str) -> bool {
    copy_of(root, id).join(MANIFEST).is_file()
}

/// Trusted as it was kept: with nothing kept there's nothing you trusted.
pub fn trusted(root: &Path, id: &str) -> bool {
    record(root, id).join("trusted").is_file() && has_copy(root, id)
}

/// Whether its folder is what runs, as someone writing it asked.
pub fn runs_its_folder(root: &Path, id: &str) -> bool {
    record(root, id).join("folder").is_file()
}

/// Whether a program's folder is there and its own: another plugin's program would run as this one.
pub fn has_program_blocking(root: &Path, m: &Manifest) -> bool {
    let dir = root.join(slug(&m.id));
    dir.is_dir() && manifest_blocking(&dir).ok().and_then(|t| Manifest::parse(&t).ok()).is_none_or(|h| h.id == m.id)
}

fn gone_is_fine(r: io::Result<()>) -> io::Result<()> {
    match r {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

pub async fn trust(root: &Path, id: &str, yes: bool) -> Result<()> {
    let at = record(root, id).join("trusted");
    let done = if yes { tokio::fs::write(at, "").await } else { gone_is_fine(tokio::fs::remove_file(at).await) };
    done.map_err(|e| failed(&e))
}

/// What was kept last.
pub async fn kept_mark(root: &Path, id: &str) -> Option<String> {
    tokio::fs::read_to_string(record(root, id).join("mark")).await.ok()
}

pub async fn turned_on(root: &Path, id: &str) {
    let at = record(root, id);
    let put = async {
        tokio::fs::create_dir_all(&at).await?;
        tokio::fs::write(at.join("on"), wisp_kernel::ids::uuid7()).await
    };
    if let Err(e) = put.await {
        tracing::warn!(plugin = %id, "when it was turned on isn't kept: {e}");
    }
}

/// When it was turned on last, as a word that sorts so. One from before that was written comes first.
pub async fn on_since(root: &Path, id: &str) -> String {
    tokio::fs::read_to_string(record(root, id).join("on")).await.unwrap_or_default()
}

fn write(root: &Path, id: &str, shot: &Shot) -> io::Result<()> {
    let at = record(root, id);
    let next = at.join(format!("next.{}", wisp_kernel::ids::uuid7()));
    let put = || {
        std::fs::create_dir_all(&next)?;
        std::fs::write(next.join(MANIFEST), &shot.text)?;
        let texts = shot.modules.iter().map(|(path, t)| (path, t.as_bytes()));
        let pictures = shot.pictures.iter().filter_map(|(path, p)| Some((path, p.as_deref().ok()?)));
        for (path, what) in texts.chain(pictures) {
            let to = next.join(path);
            if let Some(up) = to.parent() {
                std::fs::create_dir_all(up)?;
            }
            std::fs::write(to, what)?;
        }
        drop_copy_blocking(root, id)?;
        gone_is_fine(std::fs::remove_file(at.join("folder")))?;
        std::fs::rename(&next, copy_of(root, id))?;
        std::fs::write(at.join("mark"), &shot.mark)
    };
    put().inspect_err(|_| {
        let _ = wisp_proc::remove_tree_blocking(&next);
    })
}

/// `shot` becomes what runs. Trust ends when it isn't what you trusted.
pub async fn put(root: &Path, id: &str, shot: &Shot) -> Result<()> {
    if shot.manifest.id != id {
        return Err(WireError::invalid(format!("{} holds {}, not {id}", root.join(slug(id)).display(), shot.manifest.id)));
    }
    // one that can't run never takes the place of the one that does
    install::read(root, &shot.text, false)?;
    if kept_mark(root, id).await.as_ref() != Some(&shot.mark) {
        trust(root, id, false).await?;
    }
    let (root, id, shot) = (root.to_owned(), id.to_owned(), shot.clone());
    apart(move || write(&root, &id, &shot)).await.and_then(|r| r).map_err(|e| failed(&e))
}

/// The folder as it is now becomes what runs, if it's still what was shown (`shown`).
pub async fn keep(root: &Path, id: &str, shown: &str) -> Result<()> {
    let changed = || WireError::conflict("It changed since you looked at it. Look at its card again, then keep it.");
    let shot = Shot::read(&root.join(slug(id))).await.map_err(|_| changed())?;
    if shown != shot.mark && shown != shot.whole {
        return Err(changed());
    }
    put(root, id, &shot).await
}

/// Its folder is what runs, as someone writing it wants. What's in there and wasn't trusted isn't.
pub async fn use_folder(root: &Path, id: &str) -> Result<()> {
    if trusted(root, id) {
        let now = Shot::read(&root.join(slug(id))).await?;
        if kept_mark(root, id).await.as_ref() == Some(&now.mark) {
            return Ok(());
        }
        trust(root, id, false).await?;
    }
    let (root, id) = (root.to_owned(), id.to_owned());
    let use_it = move || {
        std::fs::create_dir_all(record(&root, &id))?;
        std::fs::write(record(&root, &id).join("folder"), "")?;
        drop_copy_blocking(&root, &id)
    };
    apart(use_it).await.and_then(|r| r).map_err(|e| failed(&e))
}

fn remove(at: &Path) -> io::Result<()> {
    if at.exists() { wisp_proc::remove_tree_blocking(at).map_err(io::Error::other) } else { Ok(()) }
}

fn drop_copy_blocking(root: &Path, id: &str) -> io::Result<()> {
    remove(&copy_of(root, id))?;
    gone_is_fine(std::fs::remove_file(record(root, id).join("mark")))
}

/// It's taken out, or another took its place: nothing is kept of it, its trust neither.
pub async fn forget(root: &Path, id: &str) -> Result<()> {
    let at = record(root, id);
    apart(move || remove(&at)).await.and_then(|r| r).map_err(|e| failed(&e))
}

/// At start: the manifest of every plugin that was kept. Its folder may be half written, another plugin's or gone by now:
/// it runs all the same. Only a program needs its folder: without it, it's still listed, so it can be taken out.
pub fn copies_blocking(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(root.join(KEPT)).into_iter().flatten().flatten() {
        let at = e.path().join("plugin");
        let Ok(text) = manifest_blocking(&at) else { continue };
        let Ok(m) = Manifest::parse(&text) else { continue };
        if copy_of(root, &m.id) == at {
            out.push(text);
        }
    }
    out.sort();
    out
}

/// Once, at the first start of a wisp that keeps trust apart: what was trusted before stays so, as it is now. Any mark
/// found in a folder after that says nothing.
pub fn bring_trust_blocking(root: &Path) {
    if root.join(KEPT).is_dir() {
        return;
    }
    for e in std::fs::read_dir(root).into_iter().flatten().flatten().filter(|e| e.path().join(OLD_TRUST).is_file()) {
        let Ok(shot) = Shot::read_blocking(&e.path()) else { continue };
        let id = &shot.manifest.id;
        if e.file_name() != *slug(id) {
            continue;
        }
        if let Err(e) = write(root, id, &shot).and_then(|()| std::fs::write(record(root, id).join("trusted"), "")) {
            tracing::warn!(plugin = %id, "its trust isn't kept: {e}");
        }
    }
    if let Err(e) = std::fs::create_dir_all(root.join(KEPT)) {
        tracing::warn!("plugins: {}: {e}", root.join(KEPT).display());
    }
}

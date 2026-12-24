//! What *Keep it* keeps (ADR-0230): the plugin as its card showed it. Its folder is where its agent goes on writing, so
//! what wisp knows of it is kept apart from it, in `<plugins>/.kept/<name>` (hidden: never loaded as a plugin of its own):
//!
//! - `plugin/`: the copy that runs. The next *Keep it* replaces it; switching it on from a terminal goes back to the folder.
//! - `mark`: what was kept, as one word. A plugin with a program of its own runs from its folder, which holds what that
//!   program writes, so the mark is all there is to say it changed since.
//! - `trusted`: you trusted it. In its folder an agent could write that itself.
//! - `on`: when it was last turned on, so the look you turned on last is the one you see.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use wisp_kernel::{Manifest, Result, WireError};

use crate::install::{MANIFEST, slug};
use crate::remote;

/// `mark` for "whatever its folder holds now": someone writing their own plugin.
pub const FOLDER: &str = "folder";
/// Where all of it is.
const KEPT: &str = ".kept";
/// The mark a trusted plugin had in its own folder before it was kept apart from it.
const OLD_TRUST: &str = ".wisp-trusted";
/// The files a program is made of, as their names end: what it writes for itself rarely ends so.
const CODE: [&str; 19] =
    ["js", "mjs", "cjs", "ts", "mts", "tsx", "jsx", "py", "rb", "pl", "php", "lua", "sh", "bash", "zsh", "ps1", "bat", "cmd", "wasm"];
/// How much of a program's folder is read for its mark.
const FILES: usize = 5_000;

fn hex(h: Sha256) -> String {
    let mut out = String::new();
    for b in h.finalize().iter().take(16) {
        let _ = write!(out, "{b:02x}");
    }
    out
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

/// Where the plugin that runs is read from.
pub fn home(root: &Path, id: &str) -> PathBuf {
    let copy = copy_of(root, id);
    if copy.join(MANIFEST).is_file() { copy } else { root.join(slug(id)) }
}

pub async fn has_copy(root: &Path, id: &str) -> bool {
    tokio::fs::metadata(copy_of(root, id).join(MANIFEST)).await.is_ok()
}

pub async fn trusted(root: &Path, id: &str) -> bool {
    tokio::fs::metadata(record(root, id).join("trusted")).await.is_ok()
}

async fn put(root: &Path, id: &str, name: &str, text: &str) -> std::io::Result<()> {
    let at = record(root, id);
    tokio::fs::create_dir_all(&at).await?;
    tokio::fs::write(at.join(name), text).await
}

/// Trusted, as it is now, or not any more.
pub async fn trust(root: &Path, id: &str, yes: bool) -> std::io::Result<()> {
    if !yes {
        return match tokio::fs::remove_file(record(root, id).join("trusted")).await {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    if let Some(m) = mark(&home(root, id)).await {
        put(root, id, "mark", &m).await?;
    }
    put(root, id, "trusted", "").await
}

/// What was kept, or trusted, last.
pub async fn kept_mark(root: &Path, id: &str) -> Option<String> {
    tokio::fs::read_to_string(record(root, id).join("mark")).await.ok()
}

pub async fn turned_on(root: &Path, id: &str) {
    if let Err(e) = put(root, id, "on", &wisp_kernel::ids::uuid7()).await {
        tracing::warn!(plugin = %id, "when it was turned on isn't kept: {e}");
    }
}

/// When it was turned on last, as a word that sorts so. One from before that was written comes first.
pub async fn on_since(root: &Path, id: &str) -> String {
    tokio::fs::read_to_string(record(root, id).join("on")).await.unwrap_or_default()
}

/// The files `dir`'s program is made of: what its command names, and everything that reads as code. In order.
async fn program(dir: &Path, command: &[String]) -> Vec<PathBuf> {
    let named: Vec<PathBuf> = command.iter().map(|c| dir.join(c)).collect();
    let (mut out, mut left) = (Vec::new(), vec![dir.to_owned()]);
    while let Some(d) = left.pop() {
        let Ok(mut rd) = tokio::fs::read_dir(&d).await else { continue };
        while let Ok(Some(e)) = rd.next_entry().await {
            let (at, Ok(kind)) = (e.path(), e.file_type().await) else { continue };
            let ends = at.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
            if kind.is_dir() {
                if e.file_name() != ".git" {
                    left.push(at);
                }
            } else if CODE.contains(&ends.as_str()) || e.file_name() == "package.json" || named.contains(&at) {
                out.push(at);
            }
        }
        if out.len() > FILES {
            break;
        }
    }
    out.sort();
    out
}

/// What the plugin in `dir` is, as one word: its manifest, everything it draws with, and its program.
pub async fn mark(dir: &Path) -> Option<String> {
    let text = tokio::fs::read_to_string(dir.join(MANIFEST)).await.ok()?;
    let m = Manifest::parse(&text).ok()?;
    let mut h = Sha256::new();
    h.update(text.as_bytes());
    for u in remote::drawn(dir, &m).await {
        h.update([0]);
        h.update(u.id.as_bytes());
        h.update([0]);
        h.update(u.module.as_bytes());
    }
    let files = if let Some(command) = m.exec() { program(dir, &command).await } else { Vec::new() };
    for f in files {
        h.update([0]);
        h.update(f.strip_prefix(dir).unwrap_or(&f).to_string_lossy().as_bytes());
        h.update([0]);
        h.update(tokio::fs::read(&f).await.unwrap_or_default());
    }
    Some(hex(h))
}

/// The folder as it is now becomes what runs, if it's still what was shown (`shown`).
pub async fn keep(root: &Path, id: &str, shown: &str) -> Result<()> {
    let changed = || WireError::conflict("It changed since you looked at it. Look at its card again, then keep it.");
    let failed = |e: std::io::Error| WireError::internal(format!("It couldn't be kept: {e}"));
    let from = root.join(slug(id));
    let text = tokio::fs::read_to_string(from.join(MANIFEST)).await.map_err(|_| changed())?;
    let m = Manifest::parse(&text)?;
    if m.id != id {
        return Err(WireError::invalid(format!("{} holds {}, not {id}", from.display(), m.id)));
    }
    if mark(&from).await.as_deref() != Some(shown) {
        return Err(changed());
    }
    // one that can't run never takes the place of the one that does
    crate::install::read(&from, &text, false)?;
    // you trusted the one you had
    if kept_mark(root, id).await.as_deref() != Some(shown) {
        trust(root, id, false).await.map_err(failed)?;
    }
    if m.exec().is_some() {
        drop_copy(root, id).await.map_err(failed)?;
        return put(root, id, "mark", shown).await.map_err(failed);
    }
    // only what it is: its manifest and its modules, read once and checked again as the copy has them
    let next = record(root, id).join(format!("next.{}", wisp_kernel::ids::uuid7()));
    let write = async {
        tokio::fs::create_dir_all(&next).await?;
        tokio::fs::write(next.join(MANIFEST), &text).await?;
        for (path, module) in remote::modules(&from, &m).await {
            let to = next.join(&path);
            if let Some(up) = to.parent() {
                tokio::fs::create_dir_all(up).await?;
            }
            tokio::fs::write(to, module).await?;
        }
        Ok(())
    };
    let done: std::io::Result<()> = write.await;
    let same = done.is_ok() && mark(&next).await.as_deref() == Some(shown);
    if !same {
        let _ = wisp_proc::remove_tree(&next).await;
        return Err(done.err().map_or_else(changed, failed));
    }
    drop_copy(root, id).await.map_err(failed)?;
    tokio::fs::rename(&next, copy_of(root, id)).await.map_err(failed)?;
    put(root, id, "mark", shown).await.map_err(failed)
}

async fn remove(at: &Path) -> std::io::Result<()> {
    if tokio::fs::metadata(at).await.is_ok() { wisp_proc::remove_tree(at).await.map_err(std::io::Error::other) } else { Ok(()) }
}

/// Its folder is what runs again.
pub async fn drop_copy(root: &Path, id: &str) -> std::io::Result<()> {
    remove(&copy_of(root, id)).await?;
    match tokio::fs::remove_file(record(root, id).join("mark")).await {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// It's taken out, or another took its place: nothing is kept of it, its trust neither.
pub async fn forget(root: &Path, id: &str) -> std::io::Result<()> {
    remove(&record(root, id)).await
}

/// At start (blocking is fine there): the folder and id of each plugin with a copy whose own folder is still there. What
/// it holds may be half written, or another plugin's by now: the one that was kept runs all the same.
pub fn copies_blocking(root: &Path) -> Vec<(PathBuf, String)> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(root.join(KEPT)).into_iter().flatten().flatten() {
        let at = e.path().join("plugin");
        let Ok(text) = std::fs::read_to_string(at.join(MANIFEST)) else { continue };
        let Ok(m) = Manifest::parse(&text) else { continue };
        if copy_of(root, &m.id) == at && root.join(slug(&m.id)).is_dir() {
            out.push((at, text));
        }
    }
    out
}

pub fn trusted_blocking(root: &Path, id: &str) -> bool {
    record(root, id).join("trusted").is_file()
}

/// Once, at the first start of a wisp that keeps trust apart: what was trusted before stays so. Any mark found in a
/// folder after that says nothing.
pub fn bring_trust_blocking(root: &Path) {
    if root.join(KEPT).is_dir() {
        return;
    }
    for e in std::fs::read_dir(root).into_iter().flatten().flatten().filter(|e| e.path().join(OLD_TRUST).is_file()) {
        let text = std::fs::read_to_string(e.path().join(MANIFEST)).unwrap_or_default();
        let Ok(m) = Manifest::parse(&text) else { continue };
        let at = record(root, &m.id);
        if let Err(e) = std::fs::create_dir_all(&at).and_then(|()| std::fs::write(at.join("trusted"), "")) {
            tracing::warn!(plugin = %m.id, "its trust isn't kept: {e}");
        }
    }
    if let Err(e) = std::fs::create_dir_all(root.join(KEPT)) {
        tracing::warn!("plugins: {}: {e}", root.join(KEPT).display());
    }
}

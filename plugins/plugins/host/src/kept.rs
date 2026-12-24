//! What *Keep it* keeps (ADR-0230): the plugin as its card showed it. Its folder is where its agent goes on writing, so a
//! copy is what runs: `<plugins>/.kept/<name>` (hidden: never loaded as a plugin of its own). The next *Keep it* replaces
//! it, switching it on from a terminal goes back to the folder itself. A plugin with a program of its own always runs from
//! its folder, which holds what that program writes.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use wisp_kernel::{Manifest, Result, WireError};

use crate::install::{MANIFEST, slug};
use crate::remote;

/// `mark` for "whatever its folder holds now": someone writing their own plugin.
pub const FOLDER: &str = "folder";

fn copy_of(root: &Path, id: &str) -> PathBuf {
    root.join(".kept").join(slug(id))
}

/// Where the plugin that runs is read from.
pub fn home(root: &Path, id: &str) -> PathBuf {
    let copy = copy_of(root, id);
    if copy.join(MANIFEST).is_file() { copy } else { root.join(slug(id)) }
}

/// What the plugin in `dir` is, as one word: its manifest and everything it draws with.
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
    let mut out = String::new();
    for b in h.finalize().iter().take(16) {
        let _ = write!(out, "{b:02x}");
    }
    Some(out)
}

/// The folder as it is now becomes what runs, if it's still what was shown (`shown`).
pub async fn keep(root: &Path, id: &str, shown: &str) -> Result<()> {
    let changed = || WireError::conflict("It changed since you looked at it. Look at its card again, then keep it.");
    let failed = |e: std::io::Error| WireError::internal(format!("It couldn't be kept: {e}"));
    let from = root.join(slug(id));
    let text = tokio::fs::read_to_string(from.join(MANIFEST)).await.map_err(|_| changed())?;
    let m = Manifest::parse(&text)?;
    if mark(&from).await.as_deref() != Some(shown) {
        return Err(changed());
    }
    // one that can't run never takes the place of the one that does
    crate::install::read(&from, &text, false)?;
    if m.exec().is_some() {
        return drop_copy(root, id).await.map_err(failed);
    }
    // only what it is: its manifest and its modules, read once and checked again as the copy has them
    let next = root.join(".kept").join(format!(".{}.{}", slug(id), wisp_kernel::ids::uuid7()));
    let put = async {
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
    let done: std::io::Result<()> = put.await;
    let same = done.is_ok() && mark(&next).await.as_deref() == Some(shown);
    if !same {
        let _ = wisp_proc::remove_tree(&next).await;
        return Err(done.err().map_or_else(changed, failed));
    }
    drop_copy(root, id).await.map_err(failed)?;
    tokio::fs::rename(&next, copy_of(root, id)).await.map_err(failed)
}

/// Its folder is what runs again.
pub async fn drop_copy(root: &Path, id: &str) -> std::io::Result<()> {
    let copy = copy_of(root, id);
    if tokio::fs::metadata(&copy).await.is_ok() { wisp_proc::remove_tree(&copy).await.map_err(std::io::Error::other) } else { Ok(()) }
}

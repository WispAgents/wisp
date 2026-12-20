//! Changes (edge case Git 10): every file the work changed since it left its base, from the merge-base
//! so what lands on the base later is never the work's; untracked files whole (≤ 200, binary when a NUL
//! is in the first 8000 bytes); ≤ 2000 rows per file. Big diffs parse off the runtime's workers, and a
//! result past `INLINE_MAX` goes to the blob store by reference.

use std::path::Path;

use tokio::task::JoinSet;
use wisp_git_api::{Body, Changes, DiffRequest, FileDiff, FileStat};
use wisp_git_core::diff::{UNTRACKED_MAX, finish, parse_diff, untracked_file};
use wisp_git_core::numstat::{finish_stats, parse_stats};
use wisp_git_core::porcelain::paths;
use wisp_git_core::stage::{APPLY_DIFF, hunk_states, hunkable, split_diff};

use crate::error::{GitError, Result};
use crate::repo::Inner;

/// Changes before it is packed into inline files or a blob.
#[derive(Debug)]
pub struct Collected {
    pub base: String,
    pub at: String,
    pub files: Vec<FileDiff>,
    pub untracked: u32,
    pub staged: Option<u32>,
}

/// Changes' counts only (`Inner::stats`).
#[derive(Debug)]
pub struct Counted {
    pub base: String,
    pub at: String,
    pub stats: Vec<FileStat>,
    pub untracked: u32,
}

/// A diff's files sent inline up to this much JSON; past it, a blob ref.
pub const INLINE_MAX: usize = 512 * 1024;
/// Output this big is parsed on the blocking pool, not a runtime worker.
const PARSE_OFF_THREAD: usize = 256 * 1024;

async fn parse(out: Vec<u8>) -> Result<Vec<FileDiff>> {
    if out.len() < PARSE_OFF_THREAD {
        return Ok(parse_diff(&String::from_utf8_lossy(&out)));
    }
    tokio::task::spawn_blocking(move || parse_diff(&String::from_utf8_lossy(&out))).await.map_err(|e| GitError::Io(e.to_string()))
}

impl Inner {
    pub async fn changes(&self, base: &str, inline: bool) -> Result<Option<Changes>> {
        let Some(c) = self.collect(base, &[]).await? else {
            return Ok(None);
        };
        Ok(Some(self.pack(c, inline).await?))
    }

    /// Changes' files, not yet packed: the command layer adds stage state and masking first. `only` narrows the read
    /// to those paths (a held file's rows): git diffs them alone, and untracked files outside them aren't read.
    pub async fn collect(&self, base: &str, only: &[String]) -> Result<Option<Collected>> {
        let Some(at) = self.merge_base("HEAD", base).await? else {
            return Ok(None);
        };
        // `--relative`: from a subfolder of a monorepo, diff paths are the subfolder's like `ls-files`', so
        // every path in Changes is one frame and Stage, Revert and Undo resolve it in `dir` (outside it, unseen)
        let mut diff_args = vec!["diff", "--relative", "--no-color", "--no-ext-diff", "-M", "-U3", at.as_str()];
        if !only.is_empty() {
            diff_args.push("--");
            diff_args.extend(only.iter().map(String::as_str));
        }
        let (out, listed) = tokio::join!(
            self.git.raw(&self.dir, &diff_args),
            self.git.raw(&self.dir, &["ls-files", "--others", "--exclude-standard", "-z"]),
        );
        let mut files = parse(out?).await?;
        let mut untracked = paths(&String::from_utf8_lossy(&listed?));
        if !only.is_empty() {
            untracked.retain(|p| only.contains(p));
        }
        let extra = untracked.len().saturating_sub(UNTRACKED_MAX);
        files.extend(read_untracked(&self.dir, untracked.into_iter().take(UNTRACKED_MAX).collect()).await);
        let files = tokio::task::spawn_blocking(move || {
            let mut files = files;
            finish(&mut files);
            files
        })
        .await
        .map_err(|e| GitError::Io(e.to_string()))?;
        let base = base.strip_prefix("refs/remotes/").and_then(|b| b.split_once('/')).map_or(base, |(_, b)| b).to_owned();
        Ok(Some(Collected { base, at, files, untracked: u32::try_from(extra).unwrap_or(u32::MAX), staged: None }))
    }

    /// `collect`'s counts without its rows: `git diff --numstat` and `--name-status` from the same merge-base (no
    /// line of any file comes back), untracked files counted as `collect` reads them. Same stats, same order.
    pub async fn stats(&self, base: &str) -> Result<Option<Counted>> {
        let Some(at) = self.merge_base("HEAD", base).await? else {
            return Ok(None);
        };
        let common = ["diff", "--relative", "--no-color", "--no-ext-diff", "-M", "-z"];
        let numstat: Vec<&str> = common.iter().copied().chain(["--numstat", at.as_str()]).collect();
        let names: Vec<&str> = common.iter().copied().chain(["--name-status", at.as_str()]).collect();
        let (counts, named, listed) = tokio::join!(
            self.git.raw(&self.dir, &numstat),
            self.git.raw(&self.dir, &names),
            self.git.raw(&self.dir, &["ls-files", "--others", "--exclude-standard", "-z"]),
        );
        let mut stats = parse_stats(&String::from_utf8_lossy(&counts?), &String::from_utf8_lossy(&named?));
        let untracked = paths(&String::from_utf8_lossy(&listed?));
        let extra = untracked.len().saturating_sub(UNTRACKED_MAX);
        stats.extend(read_untracked(&self.dir, untracked.into_iter().take(UNTRACKED_MAX).collect()).await.iter().map(FileDiff::stat));
        finish_stats(&mut stats);
        let base = base.strip_prefix("refs/remotes/").and_then(|b| b.split_once('/')).map_or(base, |(_, b)| b).to_owned();
        Ok(Some(Counted { base, at, stats, untracked: u32::try_from(extra).unwrap_or(u32::MAX) }))
    }

    pub async fn pack(&self, c: Collected, inline: bool) -> Result<Changes> {
        let (c, stats) = tokio::task::spawn_blocking(move || {
            let stats: Vec<FileStat> = c.files.iter().map(FileDiff::stat).collect();
            (c, stats)
        })
        .await
        .map_err(|e| GitError::Io(e.to_string()))?;
        let body = self.body(c.files, inline).await?;
        Ok(Changes { base: c.base, at: c.at, stats, body, untracked: c.untracked, staged: c.staged })
    }

    pub async fn diff(&self, req: DiffRequest) -> Result<Body> {
        let mut a: Vec<&str> = vec!["diff", "--relative", "--no-color", "--no-ext-diff", "-M", "-U3", &req.from];
        if let Some(to) = &req.to {
            a.push(to);
        }
        a.push("--");
        a.extend(req.paths.iter().map(String::as_str));
        let mut files = parse(self.git.raw(&self.dir, &a).await?).await?;
        finish(&mut files);
        self.body(files, false).await
    }

    /// Inline when small or when no blob store is installed; else the files' JSON as a blob.
    async fn body(&self, files: Vec<FileDiff>, inline: bool) -> Result<Body> {
        let Some(blobs) = self.blobs.clone().filter(|_| !inline) else {
            return Ok(Body::Inline { files });
        };
        let (files, json) = tokio::task::spawn_blocking(move || {
            let json = serde_json::to_vec(&files).unwrap_or_default();
            (files, json)
        })
        .await
        .map_err(|e| GitError::Io(e.to_string()))?;
        if json.len() <= INLINE_MAX {
            return Ok(Body::Inline { files });
        }
        let blob = blobs.put("application/json", json).await.map_err(|e| GitError::Io(e.message))?;
        Ok(Body::Blob { blob })
    }

    /// Each file's stage state (v1 stageState): staged, still to stage (untracked counts), and per
    /// hunk for files staged hunk by hunk. Committed-only files are neither.
    /// git's own two diffs (index → folder, HEAD → index) and the untracked list, side by side:
    /// lock-free reads, so they may run with the Changes diff itself.
    pub async fn stage_reads(&self, only: &[String]) -> StageReads {
        // in Changes' frame (see `collect`), narrowed to `only` as it is
        let mut un: Vec<&str> = APPLY_DIFF.to_vec();
        un.push("--relative");
        let mut cached = un.clone();
        cached.push("--cached");
        if !only.is_empty() {
            for a in [&mut un, &mut cached] {
                a.push("--");
                a.extend(only.iter().map(String::as_str));
            }
        }
        let (un, st, ut) = tokio::join!(
            self.git.raw(&self.dir, &un),
            self.git.raw(&self.dir, &cached),
            self.git.quiet(&self.dir, &["ls-files", "--others", "--exclude-standard", "-z"]),
        );
        let un = un.unwrap_or_default();
        let st = st.unwrap_or_default();
        tokio::task::spawn_blocking(move || StageReads {
            unstaged: split_diff(&String::from_utf8_lossy(&un)),
            staged: split_diff(&String::from_utf8_lossy(&st)),
            untracked: paths(&ut).into_iter().collect(),
        })
        .await
        .unwrap_or_default()
    }
}

#[derive(Debug, Default)]
pub struct StageReads {
    pub unstaged: Vec<wisp_git_core::stage::GitFile>,
    pub staged: Vec<wisp_git_core::stage::GitFile>,
    pub untracked: std::collections::HashSet<String>,
}

/// Each file's stage state from `reads` (by path: no scans, a change can touch thousands of files).
pub fn apply_stage_state(files: &mut [FileDiff], reads: &StageReads) -> u32 {
    let un: std::collections::HashMap<&str, &wisp_git_core::stage::GitFile> = reads.unstaged.iter().map(|g| (g.path.as_str(), g)).collect();
    let st: std::collections::HashMap<&str, &wisp_git_core::stage::GitFile> = reads.staged.iter().map(|g| (g.path.as_str(), g)).collect();
    {
        let (unstaged, staged, untracked) = (&un, &st, &reads.untracked);
        let mut n = 0;
        for f in files.iter_mut() {
            let names: Vec<&str> = std::iter::once(f.path.as_str()).chain(f.from.as_deref()).collect();
            let s = names.iter().any(|p| staged.contains_key(*p));
            let u = names.iter().any(|p| unstaged.contains_key(*p) || untracked.contains(*p));
            f.staged = Some(s);
            f.unstaged = Some(u);
            if hunkable(f) && (s || u) {
                let un = unstaged.get(f.path.as_str()).copied();
                let st = staged.get(f.path.as_str()).copied();
                f.hunk_stage = Some(hunk_states(&f.rows, un, st));
            }
            n += u32::from(s);
        }
        n
    }
}

/// Reads untracked files side by side; one that went since ls-files, or is a folder (a nested repo), is
/// left out.
async fn read_untracked(dir: &Path, list: Vec<String>) -> Vec<FileDiff> {
    let mut set = JoinSet::new();
    for (i, p) in list.into_iter().enumerate() {
        let file = dir.join(&p);
        set.spawn(async move { tokio::fs::read(&file).await.ok().map(|b| (i, untracked_file(&p, &b))) });
    }
    let mut out: Vec<(usize, FileDiff)> = Vec::new();
    while let Some(r) = set.join_next().await {
        if let Ok(Some(f)) = r {
            out.push(f);
        }
    }
    out.sort_by_key(|(i, _)| *i);
    out.into_iter().map(|(_, f)| f).collect()
}

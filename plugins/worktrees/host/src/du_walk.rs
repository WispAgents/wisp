//! `du -k -d <depth> <dir>`'s answer without `du`: Windows has none, so wisp's worktrees there never had a size, no
//! build output was ever found, and a low disk took none of it (CI's Windows run timed out on it, from ADR-0144 on).
//! Each folder down to `depth` with its kilobytes (each file rounded up, as `du` counts blocks), `/` between parts
//! (`build::key`), children before their parent as `du` prints them. Links aren't followed: a link to a big folder
//! elsewhere isn't this one's. Blocking: run it on a blocking thread.

use std::fmt::Write as _;
use std::path::Path;

use wisp_worktrees_core::build;

pub fn walk(dir: &str, depth: u32) -> String {
    let mut out = String::new();
    go(Path::new(dir), 0, depth, &mut out);
    out
}

/// The kilobytes under `p`, its line written when it's within `max` of the top.
fn go(p: &Path, at: u32, max: u32, out: &mut String) -> u64 {
    let mut kb = 0u64;
    if let Ok(rd) = std::fs::read_dir(p) {
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                kb += go(&e.path(), at + 1, max, out);
            } else if let Ok(m) = e.metadata() {
                kb += m.len().div_ceil(1024);
            }
        }
    }
    if at <= max {
        let _ = writeln!(out, "{kb}\t{}", build::key(&p.to_string_lossy()));
    }
    kb
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// What `du -k -d` says, read the same way: each worktree's size, and its build output found under it.
    #[test]
    fn a_walk_reads_as_du_does_sizes_and_build_output() {
        let d = std::env::temp_dir().join(format!("wisp-du-walk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("t1/target/debug")).unwrap();
        std::fs::create_dir_all(d.join("t1/src")).unwrap();
        std::fs::write(d.join("t1/target/debug/big"), vec![0u8; 3000]).unwrap();
        std::fs::write(d.join("t1/src/a.rs"), "fn main() {}").unwrap();
        std::fs::create_dir_all(d.join("t2/a/b/c/d/e")).unwrap();
        std::fs::write(d.join("t2/a/b/c/d/e/deep"), vec![0u8; 1024]).unwrap();
        let dir = d.to_string_lossy().into_owned();
        let (sizes, builds) = build::parse_du(&walk(&dir, build::DEPTH), &dir);
        let k = |t: &str| build::key(&format!("{dir}/{t}"));
        assert_eq!(sizes.get(&k("t1")), Some(&(4 * 1024)), "3000 B is 3 KB, 12 B is 1 KB: {sizes:?}");
        assert_eq!(sizes.get(&k("t2")), Some(&1024), "a file deeper than the walk still counts in its tree");
        assert_eq!(builds.get(&k("t1")).map(|b| b.iter().map(|(_, n)| n).sum::<u64>()), Some(3 * 1024), "{builds:?}");
        let _ = std::fs::remove_dir_all(&d);
    }
}

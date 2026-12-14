//! The harnesses' own disk (v1 server/harness-disk.js, design/machine.md → Harness data), pure: what This Mac →
//! Space shows of each harness's folders and what Remove may take. The host measures (`du -sk`, a walk on Windows) and
//! lists files by name and `lstat` alone: those folders hold sign-ins and keys, so nothing opens a file.
//!
//! Only two kinds of thing are wisp's to remove: crash dumps over an hour old, and `<harness id>-<hex>-cwd` temp
//! files over a day old that no running process names. The rest is the CLI's own; its `how` says how to keep less.

use std::collections::HashMap;

use wisp_accounts_api::model::{DiskHarness, DiskPart, DiskRemovable, DiskView};

/// A measure this recent stands (a removal measures again).
pub const FRESH_MS: i64 = 6 * 3_600_000;
/// A crash dump this young may still be being written.
pub const CRASH_MIN_MS: i64 = 3_600_000;
/// A cwd file this young may belong to a command still running.
pub const CWD_MIN_MS: i64 = 86_400_000;
/// A `Crashpad` folder's dumps are in these.
pub const CRASHPAD_PARTS: [&str; 3] = ["completed", "pending", "new"];
/// Files looked at per crash folder, and how deep.
pub const WALK_MAX: usize = 5000;
pub const WALK_DEPTH: u32 = 4;

/// One harness's folders, as its plugin declared them (`Harness::folders`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listed {
    pub id: String,
    pub name: String,
    /// (label, path)
    pub parts: Vec<(String, String)>,
    pub how: String,
}

/// A file Remove may take.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Removable {
    pub path: String,
    pub bytes: u64,
}

/// `du -sk a b …`: bytes by path. A line it couldn't read is skipped (du prints the rest and fails).
pub fn parse_du(out: &str) -> HashMap<String, u64> {
    out.lines()
        .filter_map(|l| {
            let (k, p) = l.split_once('\t')?;
            Some((p.to_owned(), k.trim().parse::<u64>().ok()? * 1024))
        })
        .collect()
}

/// A Claude-Code-style cwd temp file of harness `id`: `<id>-<4 or more lower hex>-cwd`.
pub fn is_cwd_file(name: &str, id: &str) -> bool {
    name.strip_prefix(id)
        .and_then(|r| r.strip_prefix('-'))
        .and_then(|r| r.strip_suffix("-cwd"))
        .is_some_and(|hex| hex.len() >= 4 && hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
}

/// Whether a running process's command line names this file (it's still in use).
pub fn named(name: &str, commands: &[String]) -> bool {
    commands.iter().any(|c| c.contains(name))
}

/// `path` with `~` for the home folder.
pub fn tilde(path: &str, home: &str, sep: char) -> String {
    let home = home.trim_end_matches(sep);
    if home.is_empty() {
        return path.to_owned();
    }
    match path.strip_prefix(home) {
        Some("") => "~".to_owned(),
        Some(rest) if rest.starts_with(sep) => format!("~{rest}"),
        _ => path.to_owned(),
    }
}

/// The reclaim group for This Mac (kind `harness`), biggest harness first; `None` when no harness has a folder here
/// or anything to remove. `ids`: the harnesses with something to remove.
#[allow(clippy::implicit_hasher)]
pub fn view(
    list: &[Listed],
    sizes: &HashMap<String, u64>,
    removable: &HashMap<String, Vec<Removable>>,
    home: &str,
    sep: char,
    at: i64,
) -> Option<DiskView> {
    let mut harnesses: Vec<DiskHarness> = list
        .iter()
        .map(|h| {
            let parts: Vec<DiskPart> = h
                .parts
                .iter()
                .filter_map(|(label, path)| {
                    sizes.get(path).map(|&bytes| DiskPart { label: label.clone(), path: tilde(path, home, sep), bytes })
                })
                .collect();
            let files = removable.get(&h.id).map_or(&[][..], Vec::as_slice);
            DiskHarness {
                id: h.id.clone(),
                name: h.name.clone(),
                bytes: parts.iter().map(|p| p.bytes).sum(),
                parts,
                removable: DiskRemovable {
                    count: u32::try_from(files.len()).unwrap_or(u32::MAX),
                    bytes: files.iter().map(|f| f.bytes).sum(),
                },
                how: h.how.clone(),
            }
        })
        .filter(|h| !h.parts.is_empty() || h.removable.count > 0)
        .collect();
    if harnesses.is_empty() {
        return None;
    }
    harnesses.sort_by_key(|h| std::cmp::Reverse(h.bytes));
    Some(DiskView {
        kind: "harness".into(),
        count: harnesses.iter().map(|h| h.removable.count).sum(),
        bytes: harnesses.iter().map(|h| h.removable.bytes).sum(),
        ids: harnesses.iter().filter(|h| h.removable.count > 0).map(|h| h.id.clone()).collect(),
        total: harnesses.iter().map(|h| h.bytes).sum(),
        measured_at: at,
        harnesses,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    fn listed(id: &str, parts: &[&str]) -> Listed {
        Listed {
            id: id.into(),
            name: id.to_uppercase(),
            parts: parts.iter().map(|p| ((*p).to_owned(), (*p).to_owned())).collect(),
            how: format!("{id} how"),
        }
    }

    #[test]
    fn du_lines_are_bytes_by_path_and_unreadable_lines_are_skipped() {
        let m = parse_du("12\t/h/.claude\ndu: /h/.codex/x: Permission denied\n3\t/h/my dir\n");
        assert_eq!(m.len(), 2);
        assert_eq!(m["/h/.claude"], 12 * 1024);
        assert_eq!(m["/h/my dir"], 3 * 1024, "a path with a space stays whole");
    }

    #[test]
    fn a_cwd_file_is_the_harness_id_four_or_more_hex_and_cwd() {
        assert!(is_cwd_file("claude-1a2b-cwd", "claude"));
        assert!(is_cwd_file("claude-0123456789abcdef-cwd", "claude"));
        assert!(!is_cwd_file("claude-1a2-cwd", "claude"), "three hex is too short");
        assert!(!is_cwd_file("claude-1A2B-cwd", "claude"), "upper case isn't what it writes");
        assert!(!is_cwd_file("claude-1a2b-cwd.txt", "claude"));
        assert!(!is_cwd_file("codex-1a2b-cwd", "claude"), "another harness's id");
        assert!(!is_cwd_file("claude-501", "claude"), "the per-user temp folder is not a cwd file");
    }

    #[test]
    fn a_file_a_running_command_names_is_in_use() {
        let cmds = vec!["/bin/zsh -c pwd -P >| /tmp/claude-1a2b-cwd".to_owned()];
        assert!(named("claude-1a2b-cwd", &cmds));
        assert!(!named("claude-ffff-cwd", &cmds));
    }

    #[test]
    fn home_becomes_a_tilde_only_on_a_whole_name() {
        assert_eq!(tilde("/Users/a/.claude", "/Users/a", '/'), "~/.claude");
        assert_eq!(tilde("/Users/a", "/Users/a/", '/'), "~");
        assert_eq!(tilde("/Users/ab/.claude", "/Users/a", '/'), "/Users/ab/.claude", "a sibling home isn't this one");
        assert_eq!(tilde(r"C:\Users\a\.codex", r"C:\Users\a", '\\'), r"~\.codex");
        assert_eq!(tilde("/tmp/claude-501", "/Users/a", '/'), "/tmp/claude-501");
    }

    /// v1 HarnessDisk.view: only folders that were measured, harnesses with nothing here left out, biggest first, the
    /// group's count and bytes are the removable files', `ids` only the harnesses with some, `total` all measured.
    #[test]
    fn the_view_lists_measured_harnesses_biggest_first_with_what_may_go() {
        let list =
            vec![listed("claude", &["/h/.claude", "/tmp/claude-501"]), listed("codex", &["/h/.codex"]), listed("grok", &["/h/.grok"])];
        let sizes: HashMap<String, u64> = [("/h/.claude".to_owned(), 100), ("/h/.codex".to_owned(), 500)].into();
        let removable: HashMap<String, Vec<Removable>> = [(
            "claude".to_owned(),
            vec![Removable { path: "/tmp/claude-1a2b-cwd".into(), bytes: 7 }, Removable { path: "/x".into(), bytes: 3 }],
        )]
        .into();
        let v = view(&list, &sizes, &removable, "/h", '/', 42).unwrap();
        assert_eq!(v.kind, "harness");
        assert_eq!(v.harnesses.iter().map(|h| h.id.as_str()).collect::<Vec<_>>(), ["codex", "claude"], "grok has no folder here");
        assert_eq!(v.harnesses[1].parts.len(), 1, "an unmeasured folder isn't listed");
        assert_eq!(v.harnesses[1].parts[0].path, "~/.claude");
        assert_eq!((v.count, v.bytes, v.total, v.measured_at), (2, 10, 600, 42));
        assert_eq!(v.ids, ["claude"]);
        assert_eq!(v.harnesses[0].removable, DiskRemovable { count: 0, bytes: 0 });
    }

    #[test]
    fn nothing_measured_and_nothing_to_remove_is_no_group() {
        assert!(view(&[listed("claude", &["/h/.claude"])], &HashMap::new(), &HashMap::new(), "/h", '/', 1).is_none());
        let removable: HashMap<String, Vec<Removable>> = [("claude".to_owned(), vec![Removable { path: "/d".into(), bytes: 1 }])].into();
        let v = view(&[listed("claude", &["/h/.claude"])], &HashMap::new(), &removable, "/h", '/', 1).unwrap();
        assert_eq!((v.count, v.total), (1, 0), "dumps alone still make a group");
    }
}

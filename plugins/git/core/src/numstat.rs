//! Changes' counts without its rows: `git diff --numstat -z` and `--name-status -z` read into the same
//! `FileStat`s a full diff gives (`diff::parse_diff` then `FileDiff::stat`), for what only shows the figures (the
//! task head's Changes +n −n, the side panel's background count). git sends no line of any file, so a big change
//! costs what its list of paths costs.

use std::collections::HashMap;

use wisp_git_api::FileStat;

use crate::diff::generated_path;

/// `--name-status -z`: each changed path's status, by its new path. A rename (`R<score>`) is 'R', an add 'A', a
/// delete 'D', anything else (a modification, a type or mode change, an unmerged path) 'M', as `parse_diff` says.
fn statuses(out: &str) -> HashMap<&str, char> {
    let mut by = HashMap::new();
    let mut it = out.split('\0').filter(|s| !s.is_empty());
    while let Some(code) = it.next() {
        let letter = code.chars().next().unwrap_or('M');
        // a rename or copy names its old path, then its new one
        let path = if matches!(letter, 'R' | 'C') {
            it.next();
            it.next()
        } else {
            it.next()
        };
        let Some(path) = path else { break };
        let status = match letter {
            'A' => 'A',
            'D' => 'D',
            'R' => 'R',
            _ => 'M',
        };
        by.insert(path, status);
    }
    by
}

/// `--numstat -z` (with `-M`) and `--name-status -z` of the same diff → one `FileStat` per file, in path order and
/// with generated files flagged (`diff::finish`'s order). A binary file (`-\t-`) has no counts, as in a full diff.
pub fn parse_stats(numstat: &str, name_status: &str) -> Vec<FileStat> {
    let status = statuses(name_status);
    let mut out = Vec::new();
    let mut it = numstat.split('\0');
    while let Some(rec) = it.next() {
        if rec.is_empty() {
            continue;
        }
        let mut parts = rec.splitn(3, '\t');
        let (Some(add), Some(del), Some(path)) = (parts.next(), parts.next(), parts.next()) else { continue };
        // a rename's record ends at its counts: its old path, then its new one, follow as their own fields
        let path = if path.is_empty() {
            it.next();
            match it.next() {
                Some(p) => p,
                None => break,
            }
        } else {
            path
        };
        let binary = add == "-" && del == "-";
        out.push(FileStat {
            path: path.to_owned(),
            status: status.get(path).copied().unwrap_or('M'),
            add: add.parse().unwrap_or(0),
            del: del.parse().unwrap_or(0),
            binary,
            generated: false,
        });
    }
    finish_stats(&mut out);
    out
}

/// `diff::finish` for counts: generated files flagged, sorted by path (byte order).
pub fn finish_stats(stats: &mut [FileStat]) {
    for f in stats.iter_mut() {
        if generated_path(&f.path) {
            f.generated = true;
        }
    }
    stats.sort_by(|x, y| x.path.cmp(&y.path));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stat(path: &str, status: char, add: u32, del: u32) -> FileStat {
        FileStat { path: path.into(), status, add, del, binary: false, generated: false }
    }

    #[test]
    fn counts_statuses_renames_and_binaries() {
        let numstat =
            ["3\t2\tz.txt", "0\t0\t", "old.rs", "new.rs", "-\t-\timg.png", "5\t0\tadded.md", "0\t4\tgone.txt", "1\t1\tCargo.lock", ""]
                .join("\0");
        let names = "M\0z.txt\0R100\0old.rs\0new.rs\0M\0img.png\0A\0added.md\0D\0gone.txt\0M\0Cargo.lock\0";
        let got = parse_stats(&numstat, names);
        let mut lock = stat("Cargo.lock", 'M', 1, 1);
        lock.generated = true;
        let mut img = stat("img.png", 'M', 0, 0);
        img.binary = true;
        assert_eq!(
            got,
            vec![lock, stat("added.md", 'A', 5, 0), stat("gone.txt", 'D', 0, 4), img, stat("new.rs", 'R', 0, 0), stat("z.txt", 'M', 3, 2)]
        );
    }

    #[test]
    fn nothing_changed_is_no_files() {
        assert_eq!(parse_stats("", ""), Vec::<FileStat>::new());
    }

    #[test]
    fn a_path_with_tabs_and_spaces_stays_whole() {
        let got = parse_stats("1\t0\ta b\tc.txt\0", "M\0a b\tc.txt\0");
        assert_eq!(got, vec![stat("a b\tc.txt", 'M', 1, 0)]);
    }

    #[test]
    fn a_cut_short_answer_keeps_what_it_read() {
        // a rename whose new path never came: nothing made up for it
        let numstat = ["1\t1\ta.txt", "0\t0\t", "old"].join("\0");
        assert_eq!(parse_stats(&numstat, "M\0a.txt\0R100\0old"), vec![stat("a.txt", 'M', 1, 1)]);
    }
}

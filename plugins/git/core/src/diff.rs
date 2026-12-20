//! `git diff` output → one `FileDiff` per file, as the side panel's Changes draws it (v1 parseDiff,
//! edge case Git 10): rows capped at 2000 per file (the rest counted in `more`), gaps between hunks
//! as '…' rows, lockfiles and build output flagged generated, untracked files read whole.

use wisp_git_api::{FileDiff, Row};

/// A file's rows past this are counted, not sent.
pub const DIFF_LINES: usize = 2000;
/// Untracked files sent whole; the rest are only counted.
pub const UNTRACKED_MAX: usize = 200;
/// A NUL in this many first bytes makes a file binary (git's own test).
pub const BINARY_SNIFF: usize = 8000;

const LOCKFILES: &[&str] = &[
    "package-lock.json",
    "npm-shrinkwrap.json",
    "yarn.lock",
    "pnpm-lock.yaml",
    "bun.lock",
    "bun.lockb",
    "Cargo.lock",
    "Gemfile.lock",
    "poetry.lock",
    "composer.lock",
    "go.sum",
];

/// Lockfiles, `*.lock`, `*.min.js|css`, and anything under a `dist/` or `build/` folder.
pub fn generated_path(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    if LOCKFILES.contains(&name)
        || std::path::Path::new(name).extension().is_some_and(|e| e.eq_ignore_ascii_case("lock"))
        || name.ends_with(".min.js")
        || name.ends_with(".min.css")
    {
        return true;
    }
    path.starts_with("dist/") || path.starts_with("build/") || path.contains("/dist/") || path.contains("/build/")
}

/// `diff --git a/<x> b/<y>`: the new path. Both halves are the same path unless it is a rename (whose
/// `rename to` line then names it), so an even split wins over the last " b/" (a name may hold " b/").
fn header_path(line: &str) -> Option<&str> {
    let rest = line.strip_prefix("diff --git a/")?;
    if rest.len() >= 3 && (rest.len() - 3) % 2 == 0 {
        let half = (rest.len() - 3) / 2;
        if rest.is_char_boundary(half) && rest[half..].starts_with(" b/") && rest[..half] == rest[half + 3..] {
            return Some(&rest[half + 3..]);
        }
    }
    let at = rest.rfind(" b/")?;
    Some(&rest[at + 3..])
}

/// `@@ -a[,n] +b[,m] @@`: the first old and new line numbers.
pub(crate) fn hunk_starts(line: &str) -> Option<(u32, u32)> {
    let rest = line.strip_prefix("@@ -")?;
    let (old, rest) = rest.split_once(' ')?;
    let new = rest.strip_prefix('+')?.split([' ', ',']).next()?;
    let old = old.split(',').next()?;
    Some((old.parse().ok()?, new.parse().ok()?))
}

/// `@@ -a[,n] +b[,m] @@`: how many old and new lines the hunk holds (a missing count means 1).
pub(crate) fn hunk_counts(line: &str) -> Option<(u32, u32)> {
    let rest = line.strip_prefix("@@ -")?;
    let (old, rest) = rest.split_once(' ')?;
    let new = rest.strip_prefix('+')?.split(' ').next()?;
    let count = |s: &str| s.split_once(',').map_or(Some(1), |(_, n)| n.parse().ok());
    Some((count(old)?, count(new)?))
}

struct Parser {
    files: Vec<FileDiff>,
    a: u32,
    b: u32,
    /// Old and new lines the open hunk still holds. While either is above 0 a line starting with
    /// '---' or '+++' is a row (a removed "-- note", an added "++x"), not the next file's header.
    old_left: u32,
    new_left: u32,
}

impl Parser {
    fn push(&mut self, row: Row) {
        if let Some(f) = self.files.last_mut() {
            if f.rows.len() < DIFF_LINES {
                f.rows.push(row);
            } else {
                f.more += 1;
            }
        }
    }

    fn line(&mut self, line: &str) {
        if let Some(path) = header_path(line) {
            self.files.push(FileDiff::new(path, 'M'));
            self.a = 1;
            self.b = 1;
            self.old_left = 0;
            self.new_left = 0;
            return;
        }
        if self.old_left > 0 || self.new_left > 0 {
            self.hunk_line(line);
            return;
        }
        let Some(f) = self.files.last_mut() else {
            return;
        };
        if line.starts_with("new file mode") {
            f.status = 'A';
        } else if line.starts_with("deleted file mode") {
            f.status = 'D';
        } else if let Some(from) = line.strip_prefix("rename from ") {
            f.from = Some(from.to_owned());
            f.status = 'R';
        } else if let Some(to) = line.strip_prefix("rename to ") {
            to.clone_into(&mut f.path);
        } else if line.starts_with("Binary files ") || line == "GIT binary patch" {
            f.binary = true;
        } else if line.starts_with("@@") {
            let (a, b) = hunk_starts(line).unwrap_or((1, 1));
            if b > self.b {
                let gap = b - self.b;
                self.push(Row::gap(gap));
            }
            self.a = a;
            self.b = b;
            (self.old_left, self.new_left) = hunk_counts(line).unwrap_or((0, 0));
        } else if line.starts_with("+++") || line.starts_with("---") || line.starts_with("index ") || line.starts_with("similarity ") {
        } else if let Some(text) = line.strip_prefix('+') {
            f.add += 1;
            let b = self.b;
            self.b += 1;
            self.push(Row::added(text, b));
        } else if let Some(text) = line.strip_prefix('-') {
            f.del += 1;
            let a = self.a;
            self.a += 1;
            self.push(Row::removed(text, a));
        } else if let Some(text) = line.strip_prefix(' ') {
            let (a, b) = (self.a, self.b);
            self.a += 1;
            self.b += 1;
            self.push(Row::context(text, a, b));
        }
    }

    /// A line inside a hunk, counted against what its header said is left.
    fn hunk_line(&mut self, line: &str) {
        let Some(f) = self.files.last_mut() else {
            return;
        };
        if let Some(text) = line.strip_prefix('+') {
            f.add += 1;
            self.new_left = self.new_left.saturating_sub(1);
            let b = self.b;
            self.b += 1;
            self.push(Row::added(text, b));
        } else if let Some(text) = line.strip_prefix('-') {
            f.del += 1;
            self.old_left = self.old_left.saturating_sub(1);
            let a = self.a;
            self.a += 1;
            self.push(Row::removed(text, a));
        } else if let Some(text) = line.strip_prefix(' ') {
            self.old_left = self.old_left.saturating_sub(1);
            self.new_left = self.new_left.saturating_sub(1);
            let (a, b) = (self.a, self.b);
            self.a += 1;
            self.b += 1;
            self.push(Row::context(text, a, b));
        } else if !line.starts_with('\\') {
            // A header that over-counted: the hunk ended early, so this line is read outside it.
            self.old_left = 0;
            self.new_left = 0;
            self.line(line);
        }
    }
}

/// Parses `git diff --no-color --no-ext-diff -M -U3` output.
pub fn parse_diff(out: &str) -> Vec<FileDiff> {
    let mut p = Parser { files: Vec::new(), a: 1, b: 1, old_left: 0, new_left: 0 };
    for line in out.split('\n') {
        p.line(line);
    }
    p.files
}

/// An untracked file as an added one: whole, binary when a NUL is in its first 8000 bytes.
pub fn untracked_file(path: &str, bytes: &[u8]) -> FileDiff {
    let mut f = FileDiff::new(path, 'A');
    if bytes[..bytes.len().min(BINARY_SNIFF)].contains(&0) {
        f.binary = true;
        return f;
    }
    let text = String::from_utf8_lossy(bytes);
    let body = text.strip_suffix('\n').unwrap_or(&text);
    let mut n: u32 = 0;
    for line in body.split('\n') {
        n += 1;
        if f.rows.len() < DIFF_LINES {
            f.rows.push(Row::added(line, n));
        } else {
            f.more += 1;
        }
    }
    f.add = if bytes.is_empty() { 0 } else { n };
    if bytes.is_empty() {
        f.rows.clear();
    }
    f
}

/// Flags generated files and sorts by path (v1: localeCompare; byte order is stable across locales).
pub fn finish(files: &mut [FileDiff]) {
    for f in files.iter_mut() {
        if generated_path(&f.path) {
            f.generated = true;
        }
    }
    files.sort_by(|x, y| x.path.cmp(&y.path));
}

/// A row's text past this many characters counts as one row more for each (`hold`): a minified file's one line can
/// be a megabyte.
pub const ROW_CHARS: usize = 120;

/// What a file's rows weigh against `hold`'s budget: one per row, one more per `ROW_CHARS` of a long row's text.
pub fn weight(f: &FileDiff) -> usize {
    f.rows.iter().map(|r| 1 + r.text().len() / ROW_CHARS).sum()
}

/// Keeps rows for at most `max` in all (`weight`: about `ROW_CHARS` bytes each), in list order, and holds back the
/// rest (`held`, rows cleared, counts and stage state kept): a big change's list shows at once, and an opened file
/// reads its own rows (`only`). A file that doesn't fit is held, and a smaller one after it may still fit. Generated
/// files (lockfiles, dist/) are held whatever their size, as the page folds them. Files with no rows (binary, a bare
/// rename) hold nothing.
pub fn hold(files: &mut [FileDiff], max: u32) {
    let mut left = usize::try_from(max).unwrap_or(usize::MAX);
    for f in files.iter_mut() {
        if f.rows.is_empty() {
            continue;
        }
        let w = weight(f);
        if !f.generated && w <= left {
            left -= w;
            continue;
        }
        f.rows = Vec::new();
        f.held = true;
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use super::*;

    const DIFF: &str = "diff --git a/f.txt b/f.txt\nindex 1..2 100644\n--- a/f.txt\n+++ b/f.txt\n@@ -1,5 +1,5 @@\n l1\n-l2\n+L2\n l3\n l4\n l5\n@@ -15,6 +15,7 @@\n l15\n l16\n l17\n-l18\n+L18\n l19\n l20\n+l21\n";

    #[test]
    fn rows_gaps_and_counts() {
        let files = parse_diff(DIFF);
        assert_eq!(files.len(), 1);
        let f = &files[0];
        assert_eq!((f.path.as_str(), f.status, f.add, f.del), ("f.txt", 'M', 3, 2));
        assert_eq!(f.rows[0], Row::context("l1", 1, 1));
        assert_eq!(f.rows[1], Row::removed("l2", 2));
        assert_eq!(f.rows[2], Row::added("L2", 2));
        // after l5 (b=6) the next hunk starts at 15: a gap of 9
        assert_eq!(f.rows[6], Row::gap(9));
        assert_eq!(f.rows.last(), Some(&Row::added("l21", 21)));
    }

    #[test]
    fn statuses_renames_binaries() {
        let out = "diff --git a/new.txt b/new.txt\nnew file mode 100644\n@@ -0,0 +1 @@\n+hi\ndiff --git a/gone.txt b/gone.txt\ndeleted file mode 100644\n@@ -1 +0,0 @@\n-bye\ndiff --git a/old name.txt b/new name.txt\nsimilarity index 90%\nrename from old name.txt\nrename to new name.txt\ndiff --git a/img.png b/img.png\nBinary files a/img.png and b/img.png differ\n";
        let f = parse_diff(out);
        assert_eq!(f.iter().map(|x| x.status).collect::<String>(), "ADRM");
        assert_eq!(f[2].path, "new name.txt");
        assert_eq!(f[2].from.as_deref(), Some("old name.txt"));
        assert!(f[3].binary);
        assert_eq!(f[0].rows, vec![Row::added("hi", 1)]);
        assert_eq!(f[1].rows, vec![Row::removed("bye", 1)]);
    }

    #[test]
    fn a_path_with_b_in_it() {
        let f = parse_diff("diff --git a/x b/y b/x b/y\n");
        assert_eq!(f[0].path, "x b/y");
        assert_eq!(parse_diff("diff --git a/old b/new\n")[0].path, "new");
    }

    #[test]
    fn rows_cap_at_2000_and_count_the_rest() {
        let mut out = String::from("diff --git a/big b/big\n@@ -0,0 +1,2500 @@\n");
        for i in 0..2500 {
            let _ = writeln!(out, "+line {i}");
        }
        let f = &parse_diff(&out)[0];
        assert_eq!((f.rows.len(), f.more, f.add), (DIFF_LINES, 500, 2500));
    }

    #[test]
    fn untracked_whole_binary_and_empty() {
        let f = untracked_file("a.txt", b"one\ntwo\n");
        assert_eq!((f.add, f.rows.len(), f.status), (2, 2, 'A'));
        assert_eq!(f.rows[1], Row::added("two", 2));
        let mut bin = vec![b'x'; 100];
        bin[50] = 0;
        assert!(untracked_file("b.bin", &bin).binary);
        let mut late = vec![b'x'; 9000];
        late[8500] = 0;
        assert!(!untracked_file("late", &late).binary, "a NUL past 8000 bytes is text");
        let e = untracked_file("empty", b"");
        assert_eq!((e.add, e.rows.len()), (0, 0));
        let big: String = (0..2100).fold(String::new(), |mut s, i| {
            let _ = writeln!(s, "{i}");
            s
        });
        let g = untracked_file("g", big.as_bytes());
        assert_eq!((g.rows.len(), g.more, g.add), (DIFF_LINES, 100, 2100));
    }

    #[test]
    fn dashes_and_pluses_inside_a_hunk_are_rows() {
        let out = "diff --git a/n.md b/n.md\nindex 1..2 100644\n--- a/n.md\n+++ b/n.md\n@@ -1,4 +1,4 @@\n top\n----\n--- note\n+++x\n++++y\n end\n";
        let f = &parse_diff(out)[0];
        assert_eq!((f.add, f.del), (2, 2));
        assert_eq!(
            f.rows,
            vec![
                Row::context("top", 1, 1),
                Row::removed("---", 2),
                Row::removed("-- note", 3),
                Row::added("++x", 2),
                Row::added("+++y", 3),
                Row::context("end", 4, 4),
            ]
        );
    }

    #[test]
    fn a_second_file_right_after_a_hunk() {
        let out = "diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -1 +1 @@\n-x\n+y\ndiff --git a/b b/b\nindex 1..2 100644\n--- a/b\n+++ b/b\n@@ -1,2 +1 @@\n---\n keep\n\\ No newline at end of file\n";
        let f = parse_diff(out);
        assert_eq!(f.len(), 2);
        assert_eq!((f[0].path.as_str(), f[0].add, f[0].del), ("a", 1, 1));
        assert_eq!(f[0].rows, vec![Row::removed("x", 1), Row::added("y", 1)]);
        assert_eq!((f[1].path.as_str(), f[1].add, f[1].del), ("b", 0, 1));
        assert_eq!(f[1].rows, vec![Row::removed("--", 1), Row::context("keep", 2, 1)]);
    }

    #[test]
    fn generated_paths() {
        for p in
            ["package-lock.json", "web/yarn.lock", "Cargo.lock", "x.lock", "a/b.min.js", "s.min.css", "dist/a.js", "pkg/build/x", "go.sum"]
        {
            assert!(generated_path(p), "{p}");
        }
        for p in ["src/lib.rs", "distance.rs", "builder/x.rs", "lock.rs", "README.md"] {
            assert!(!generated_path(p), "{p}");
        }
    }

    #[test]
    fn finish_flags_and_sorts() {
        let mut v = vec![FileDiff::new("z", 'M'), FileDiff::new("Cargo.lock", 'M'), FileDiff::new("a", 'A')];
        finish(&mut v);
        assert_eq!(v.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["Cargo.lock", "a", "z"]);
        assert!(v[0].generated && !v[1].generated);
    }

    #[test]
    fn hold_keeps_rows_up_to_the_budget_in_list_order_and_holds_the_rest() {
        let rows = |n: u32| (1..=n).map(|i| Row::context("x", i, i)).collect::<Vec<_>>();
        let file = |p: &str, n: u32| {
            let mut f = FileDiff::new(p, 'M');
            f.rows = rows(n);
            f.add = n;
            f
        };
        let mut lock = file("package-lock.json", 2);
        lock.generated = true;
        let mut files = vec![file("a.ts", 3), file("b.ts", 5), lock, file("c.ts", 2), FileDiff::new("d.png", 'A'), file("e.ts", 1)];
        hold(&mut files, 5);
        let kept: Vec<(&str, usize, bool)> = files.iter().map(|f| (f.path.as_str(), f.rows.len(), f.held)).collect();
        // a (3) fits, b (5) doesn't and is held, the lockfile is held whatever its size, c (2) still fits, the
        // binary holds nothing, e is over what's left
        assert_eq!(
            kept,
            vec![
                ("a.ts", 3, false),
                ("b.ts", 0, true),
                ("package-lock.json", 0, true),
                ("c.ts", 2, false),
                ("d.png", 0, false),
                ("e.ts", 0, true)
            ]
        );
        // counts stay: the list's +n −n read them
        assert_eq!(files[1].add, 5);
        // one long row weighs as many as its text's ROW_CHARS: a minified file's single line doesn't slip through
        let mut min = FileDiff::new("app.min.css", 'M');
        min.rows = vec![Row::context("x".repeat(ROW_CHARS * 10), 1, 1)];
        let mut files = vec![min, file("z.ts", 4)];
        assert_eq!(weight(&files[0]), 11);
        hold(&mut files, 10);
        assert_eq!((files[0].held, files[1].held), (true, false));
    }
}

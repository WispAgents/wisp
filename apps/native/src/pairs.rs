//! What went beside what came: the lines of a change matched up, for a diff in two columns, and for one that leaves out
//! lines where only the spaces are different.

use wisp_git_api::Row;

/// A line that went, the one that came in its place, and whether they're the same but for their spaces.
pub type Pair = (Option<usize>, Option<usize>, bool);

/// A line without its spaces, never empty: a blank line is a line.
fn bare(t: &str) -> String {
    std::iter::once('\u{1}').chain(t.chars().filter(|c| !c.is_whitespace())).collect()
}

/// Two lines that say the same, whatever their spaces.
#[must_use]
pub fn alike(a: &Row, b: &Row) -> bool {
    bare(a.text()) == bare(b.text())
}

/// The lines of one change (`went` and `came` are places in `rows`), matched up in order. With `quiet`, lines that only
/// moved their spaces are found first, and the rest fall between them.
#[must_use]
pub fn pairs(rows: &[Row], went: &[usize], came: &[usize], quiet: bool) -> Vec<Pair> {
    let (mut out, mut a, mut b) = (Vec::new(), Vec::new(), Vec::new());
    let flush = |a: &mut Vec<usize>, b: &mut Vec<usize>, out: &mut Vec<Pair>| {
        for i in 0..a.len().max(b.len()) {
            out.push((a.get(i).copied(), b.get(i).copied(), false));
        }
        a.clear();
        b.clear();
    };
    if !quiet {
        a.extend(went);
        b.extend(came);
        flush(&mut a, &mut b, &mut out);
        return out;
    }
    let all = |of: &[usize]| of.iter().map(|i| bare(rows[*i].text())).collect::<Vec<_>>().join("\n");
    let (mut i, mut j) = (0, 0);
    for (op, _) in crate::edits::all_lines(&all(went), &all(came)) {
        match op {
            '-' => {
                a.push(went[i]);
                i += 1;
            }
            '+' => {
                b.push(came[j]);
                j += 1;
            }
            _ => {
                flush(&mut a, &mut b, &mut out);
                out.push((Some(went[i]), Some(came[j]), true));
                (i, j) = (i + 1, j + 1);
            }
        }
    }
    flush(&mut a, &mut b, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use wisp_git_api::Row;

    use super::pairs;

    fn rows(list: &[(char, &str)]) -> Vec<Row> {
        list.iter().map(|(op, t)| Row { op: *op, text: Some((*t).to_owned()), a: None, b: None, count: None }).collect()
    }

    #[test]
    fn what_came_stands_beside_what_went() {
        let r = rows(&[('-', "a"), ('-', "b"), ('+', "c")]);
        assert_eq!(pairs(&r, &[0, 1], &[2], false), [(Some(0), Some(2), false), (Some(1), None, false)]);
    }

    #[test]
    fn a_line_that_only_moved_its_spaces_is_the_same() {
        let r = rows(&[('-', "if x {"), ('-', "go();"), ('-', ""), ('+', "if y {"), ('+', "    go();"), ('+', ""), ('+', "stop();")]);
        let got = pairs(&r, &[0, 1, 2], &[3, 4, 5, 6], true);
        assert_eq!(got, [(Some(0), Some(3), false), (Some(1), Some(4), true), (Some(2), Some(5), true), (None, Some(6), false)]);
    }

    #[test]
    fn a_long_run_that_only_moved_is_all_there() {
        let list: Vec<(char, String)> =
            (0..40).map(|i| (if i < 20 { '-' } else { '+' }, format!("{}l{}", " ".repeat(i / 20 * 4), i % 20))).collect();
        let r = rows(&list.iter().map(|(o, t)| (*o, t.as_str())).collect::<Vec<_>>());
        let got = pairs(&r, &(0..20).collect::<Vec<_>>(), &(20..40).collect::<Vec<_>>(), true);
        assert_eq!(got, (0..20).map(|i| (Some(i), Some(i + 20), true)).collect::<Vec<_>>());
    }
}

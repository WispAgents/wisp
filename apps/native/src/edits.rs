//! What a turn changed, as rows of a diff: worked out once a turn, and only for the turns on screen.

use serde_json::Value;

use wisp_view::model::s;

/// One file a turn changed.
#[derive(Debug)]
pub struct Edited {
    pub file: String,
    pub change: &'static str,
    pub rows: Vec<(char, String)>,
}

impl Edited {
    #[must_use]
    pub fn count(&self, op: char) -> usize {
        self.rows.iter().filter(|r| r.0 == op).count()
    }
}

#[must_use]
pub fn edited(changes: &[Value]) -> Vec<Edited> {
    let one = |x: &Value| Edited {
        file: s(x, "file").to_owned(),
        change: match s(x, "op") {
            "create" | "add" => "added",
            "delete" => "deleted",
            _ => "modified",
        },
        rows: x
            .get("edits")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .flat_map(|e| lines_of(s(e, "before"), s(e, "after")))
            .collect(),
    };
    changes.iter().map(one).collect()
}

/// Lines kept around a change.
const NEAR: usize = 2;
/// Past this many pairs to compare, what's between the first and the last difference is shown as all taken away and put back.
const PAIRS: usize = 1 << 20;

/// The lines that differ and a few around them.
#[must_use]
pub fn lines_of(before: &str, after: &str) -> Vec<(char, String)> {
    let all = all_lines(before, after);
    let near = |i: usize| all[i.saturating_sub(NEAR)..(i + NEAR + 1).min(all.len())].iter().any(|l| l.0 != ' ');
    (0..all.len()).filter(|i| near(*i)).map(|i| (all[i].0, all[i].1.to_owned())).collect()
}

/// Every line of both, the ones far from a change too.
pub(crate) fn all_lines<'a>(before: &'a str, after: &'a str) -> Vec<(char, &'a str)> {
    let (a, b): (Vec<&str>, Vec<&str>) = (before.lines().collect(), after.lines().collect());
    let head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let tail = a[head..].iter().rev().zip(b[head..].iter().rev()).take_while(|(x, y)| x == y).count();
    let (x, y) = (&a[head..a.len() - tail], &b[head..b.len() - tail]);
    let mut all: Vec<(char, &str)> = a[..head].iter().map(|l| (' ', *l)).collect();
    middle(x, y, &mut all);
    all.extend(a[a.len() - tail..].iter().map(|l| (' ', *l)));
    all
}

/// The longest run of lines both have stays; the rest went or came.
fn middle<'a>(x: &[&'a str], y: &[&'a str], out: &mut Vec<(char, &'a str)>) {
    let w = y.len() + 1;
    if x.is_empty() || y.is_empty() || x.len() * y.len() > PAIRS {
        out.extend(x.iter().map(|l| ('-', *l)));
        out.extend(y.iter().map(|l| ('+', *l)));
        return;
    }
    let mut best = vec![0_u32; (x.len() + 1) * w];
    for i in (0..x.len()).rev() {
        for j in (0..y.len()).rev() {
            best[i * w + j] = if x[i] == y[j] { best[(i + 1) * w + j + 1] + 1 } else { best[(i + 1) * w + j].max(best[i * w + j + 1]) };
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < x.len() && j < y.len() {
        if x[i] == y[j] {
            out.push((' ', x[i]));
            (i, j) = (i + 1, j + 1);
        } else if best[(i + 1) * w + j] >= best[i * w + j + 1] {
            out.push(('-', x[i]));
            i += 1;
        } else {
            out.push(('+', y[j]));
            j += 1;
        }
    }
    out.extend(x[i..].iter().map(|l| ('-', *l)));
    out.extend(y[j..].iter().map(|l| ('+', *l)));
}

#[cfg(test)]
mod tests {
    use super::lines_of;

    fn got(a: &str, b: &str) -> String {
        lines_of(a, b).iter().map(|(c, t)| [&c.to_string(), t.as_str(), " "].concat()).collect()
    }

    #[test]
    fn a_diff_shows_what_changed_and_a_little_around_it() {
        assert_eq!(got("a\nb\nc\nd\ne", "a\nb\nc\nX\ne"), " b  c -d +X  e ");
        assert_eq!(got("a\nb\nc", "a\nB\nc\nd"), " a -b +B  c +d ");
        assert_eq!(got("same", "same"), "");
        assert_eq!(got("", "new"), "+new ");
        assert_eq!(got("1\nx\nx\nx\nx\nx\nx\n2", "3\nx\nx\nx\nx\nx\nx\n4"), "-1 +3  x  x  x  x -2 +4 ");
    }
}

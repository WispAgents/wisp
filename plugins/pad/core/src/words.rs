//! What a line's words are: its kind, its inline markdown, and a pasted list taken apart.

use wisp_pad_api::{DEPTH, Line};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Blank,
    /// `# ` to `### `: names the lines under it
    Heading,
    /// only a thought
    Note,
    /// it was spoken: a voice note or a meeting note, whose parts can run
    Heard,
    /// something to do
    Do,
}

/// The heading's words, without its signs.
#[must_use]
pub fn heading(text: &str) -> Option<&str> {
    let t = text.trim_start_matches('#');
    let n = text.len() - t.len();
    ((1..=3).contains(&n) && t.starts_with(' ') && !text.contains('\n')).then(|| t.trim()).filter(|t| !t.is_empty())
}

#[must_use]
pub fn kind(l: &Line) -> Kind {
    if l.task.is_some() || l.done.is_some() {
        Kind::Do
    } else if l.heard.is_some() {
        Kind::Heard
    } else if l.text.trim().is_empty() && l.files.is_empty() {
        Kind::Blank
    } else if heading(&l.text).is_some() {
        Kind::Heading
    } else if l.note {
        Kind::Note
    } else {
        Kind::Do
    }
}

/// The words without the marks that begin a line: a heading's, a quote's, a list's.
#[must_use]
pub fn bare(text: &str) -> &str {
    let t = text.trim();
    heading(t).unwrap_or_else(|| mark(t).map_or(t, |m| t[m..].trim_start()))
}

/// How a line is called where there's one row for it: its first line, without markdown.
#[must_use]
pub fn title(text: &str) -> String {
    let first = bare(text).lines().map(str::trim).find(|x| !x.is_empty() && !x.starts_with("```")).unwrap_or_default();
    inline(first).into_iter().map(|p| p.text).collect()
}

/// Where a list item's words begin: `- `, `* `, `+ `, `1. `, `1) `, `• `.
fn mark(t: &str) -> Option<usize> {
    if let Some(m) = ["- ", "* ", "+ ", "\u{2022} ", "\u{2013} "].iter().find(|m| t.starts_with(**m)) {
        return Some(m.len());
    }
    let n = t.bytes().take_while(u8::is_ascii_digit).count();
    ((1..=3).contains(&n) && (t[n..].starts_with(". ") || t[n..].starts_with(") "))).then_some(n + 2)
}

/// A piece of a line and how it's set.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)] // each is one mark of markdown
pub struct Piece {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    pub link: Option<String>,
}

/// A line's inline markdown. A mark that isn't closed is only a sign.
#[must_use]
pub fn inline(text: &str) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    walk(text, &Piece::default(), &mut out);
    out
}

fn push(out: &mut Vec<Piece>, like: &Piece, text: &str) {
    if text.is_empty() {
        return;
    }
    if let Some(last) = out.last_mut().filter(|p| Piece { text: String::new(), ..(*p).clone() } == *like) {
        last.text.push_str(text);
    } else {
        out.push(Piece { text: text.to_owned(), ..like.clone() });
    }
}

fn walk(text: &str, like: &Piece, out: &mut Vec<Piece>) {
    let (mut i, mut from) = (0, 0);
    while i < text.len() {
        let rest = &text[i..];
        let word_before = text[..i].chars().next_back().is_some_and(char::is_alphanumeric);
        let found = code(rest).or_else(|| link(rest)).or_else(|| marked(rest, word_before)).or_else(|| address(rest, word_before));
        let Some((len, piece, inner)) = found else {
            i += rest.chars().next().map_or(1, char::len_utf8);
            continue;
        };
        push(out, like, &text[from..i]);
        let set = Piece {
            text: String::new(),
            bold: like.bold || piece.bold,
            italic: like.italic || piece.italic,
            strike: like.strike || piece.strike,
            code: piece.code,
            link: piece.link.or_else(|| like.link.clone()),
        };
        // an address's own words hold no marks
        if set.code || inner.starts_with("http") {
            push(out, &set, inner);
        } else {
            walk(inner, &set, out);
        }
        i += len;
        from = i;
    }
    push(out, like, &text[from..]);
}

type Found<'a> = Option<(usize, Piece, &'a str)>;

fn code(t: &str) -> Found<'_> {
    let inner = t.strip_prefix('`')?;
    let end = inner.find('`').filter(|e| *e > 0)?;
    Some((end + 2, Piece { code: true, ..Piece::default() }, &inner[..end]))
}

fn link(t: &str) -> Found<'_> {
    let inner = t.strip_prefix('[')?;
    let mid = inner.find("](").filter(|e| *e > 0)?;
    let url = &inner[mid + 2..];
    let end = url.find(')').filter(|e| *e > 0 && !url[..*e].contains(char::is_whitespace))?;
    // only what a browser opens: never a script, never a file
    let to = &url[..end];
    let safe = ["https://", "http://", "mailto:"].iter().any(|p| to.starts_with(p));
    safe.then(|| (mid + end + 4, Piece { link: Some(to.to_owned()), ..Piece::default() }, &inner[..mid]))
}

fn address(t: &str, word_before: bool) -> Found<'_> {
    if word_before || !(t.starts_with("https://") || t.starts_with("http://")) {
        return None;
    }
    let end = t.find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '`')).unwrap_or(t.len());
    let url = t[..end].trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']', '*', '_', '~']);
    (url.len() > 8).then(|| (url.len(), Piece { link: Some(url.to_owned()), ..Piece::default() }, url))
}

fn marked(t: &str, word_before: bool) -> Found<'_> {
    let set = |m: &str| match m {
        "**" | "__" => Piece { bold: true, ..Piece::default() },
        "~~" => Piece { strike: true, ..Piece::default() },
        _ => Piece { italic: true, ..Piece::default() },
    };
    for m in ["**", "__", "~~", "*", "_"] {
        let Some(inner) = t.strip_prefix(m) else { continue };
        // snake_case_names keep their signs
        if m.starts_with('_') && word_before || inner.starts_with(char::is_whitespace) {
            return None;
        }
        let sign = m.chars().next().unwrap_or('*');
        let end = inner.match_indices(m).map(|x| x.0).find(|e| {
            let (a, b) = (&inner[..*e], &inner[e + m.len()..]);
            let ends_word = !m.starts_with('_') || !b.starts_with(char::is_alphanumeric);
            // `*` inside `**` isn't its end
            let alone = m.len() == 2 || !(b.starts_with(sign) || a.ends_with(sign));
            *e > 0 && !a.ends_with(char::is_whitespace) && ends_word && alone
        });
        if let Some(e) = end {
            return Some((e + 2 * m.len(), set(m), &inner[..e]));
        }
        if m.len() == 2 {
            return None;
        }
    }
    None
}

/// One line of what was pasted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pasted {
    pub text: String,
    pub depth: u8,
    pub done: bool,
}

/// A pasted list as lines: one for each, its list marks gone, what's indented under the one above it. A checked box is
/// done, and code between fences stays in one line.
#[must_use]
pub fn pasted(raw: &str) -> Vec<Pasted> {
    let mut out: Vec<Pasted> = Vec::new();
    // how far in each depth began
    let mut at: Vec<usize> = Vec::new();
    let mut fence: Option<String> = None;
    for l in raw.replace("\r\n", "\n").replace('\r', "\n").lines() {
        if let Some(code) = &mut fence {
            code.push('\n');
            code.push_str(l);
            if l.trim() == "```" {
                put_code(&mut out, fence.take().unwrap_or_default());
            }
            continue;
        }
        if l.trim_start().starts_with("```") {
            fence = Some(l.trim().to_owned());
            continue;
        }
        if l.trim().is_empty() {
            continue;
        }
        let into: usize = l.chars().take_while(|c| c.is_whitespace()).map(|c| if c == '\t' { 4 } else { 1 }).sum();
        let t = l.trim();
        if heading(t).is_some() {
            at.clear();
            out.push(Pasted { text: t.to_owned(), ..Pasted::default() });
            continue;
        }
        while at.last().is_some_and(|x| *x > into) {
            at.pop();
        }
        if at.last() != Some(&into) {
            at.push(into);
        }
        let depth = u8::try_from(at.len().saturating_sub(1)).unwrap_or(DEPTH).min(DEPTH);
        let body = mark(t).map_or(t, |m| t[m..].trim_start());
        let boxed = |p: &str| body.get(..3).filter(|b| b.eq_ignore_ascii_case(p)).map(|_| body[3..].trim_start());
        let (text, done) = match (boxed("[x]"), boxed("[ ]")) {
            (Some(rest), _) => (rest, true),
            (_, Some(rest)) => (rest, false),
            _ => (body, false),
        };
        if !text.is_empty() {
            out.push(Pasted { text: text.to_owned(), depth, done });
        }
    }
    // never closed: it's kept as it came
    if let Some(code) = fence {
        put_code(&mut out, code);
    }
    out
}

/// Code belongs to the words above it.
fn put_code(out: &mut Vec<Pasted>, code: String) {
    match out.last_mut().filter(|p| heading(&p.text).is_none()) {
        Some(p) => {
            p.text.push('\n');
            p.text.push_str(&code);
        }
        None => out.push(Pasted { text: code, ..Pasted::default() }),
    }
}

/// Where the `n`th byte of a line's words, as they're drawn, is in what was typed: the marks between are stepped over.
#[must_use]
pub fn typed(text: &str, drawn: &str, n: usize) -> usize {
    let mut at = 0;
    for c in drawn.get(..n).unwrap_or(drawn).chars() {
        let Some(i) = text[at..].find(c) else { break };
        at += i + c.len_utf8();
    }
    at
}

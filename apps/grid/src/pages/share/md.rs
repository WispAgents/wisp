//! An agent's markdown as the shared page draws it: headings, lists, tables, quotes, code, links. Every character goes
//! through [`esc`] and every tag is written here, so nothing in the text is ever markup (`<project>`, `<secret>` and
//! `<script>` read as they're written). A link is only `http(s)` or `mailto`; a picture in the text is a link to it, so
//! opening a share never fetches from an address somebody else chose.
//!
//! Its cost grows with the text's length and no faster: every search for a closing mark is remembered ([`Seek`]).

use super::super::esc;

/// How deep quotes and lists nest, and marks inside marks; past it the text stands as written.
const DEEP: u8 = 6;

/// `text` as HTML blocks.
pub(super) fn html(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + text.len() / 4);
    let lines: Vec<&str> = text.lines().collect();
    blocks(&mut out, &lines, 0, false);
    out
}

fn indent(l: &str) -> usize {
    l.len() - l.trim_start_matches([' ', '\t']).len()
}

/// The fence a line opens: its mark and how long it is.
fn fence(l: &str) -> Option<(char, usize)> {
    let t = l.trim_start();
    let c = t.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let n = t.len() - t.trim_start_matches(c).len();
    (n >= 3 && !(c == '`' && t[n..].contains('`'))).then_some((c, n))
}

fn heading(l: &str) -> Option<(usize, &str)> {
    let t = l.trim_start();
    let n = t.len() - t.trim_start_matches('#').len();
    let rest = t[n..].strip_prefix(' ')?;
    (1..=6).contains(&n).then(|| (n, rest.trim().trim_end_matches('#').trim_end()))
}

fn rule(l: &str) -> bool {
    let mut all = l.chars().filter(|c| !c.is_whitespace());
    let Some(c) = all.next().filter(|c| matches!(c, '-' | '*' | '_')) else { return false };
    let mut n = 1;
    all.all(|x| {
        n += 1;
        x == c
    }) && n >= 3
}

/// A list item's mark: its number when it's ordered, and where its words start.
fn mark(l: &str) -> Option<(Option<u32>, usize)> {
    let at = indent(l);
    let t = &l[at..];
    if let Some(r) = t.strip_prefix(['-', '*', '+']) {
        return (r.starts_with(' ') || r.is_empty()).then_some((None, at + 1 + indent(r).clamp(1, 4)));
    }
    let n = t.bytes().take_while(u8::is_ascii_digit).count();
    if n == 0 || n > 9 {
        return None;
    }
    let r = t[n..].strip_prefix(['.', ')'])?;
    (r.starts_with(' ') || r.is_empty()).then(|| (t[..n].parse().ok(), at + n + 1 + indent(r).clamp(1, 4)))
}

fn cells(l: &str) -> Vec<&str> {
    let t = l.trim();
    let t = t.strip_prefix('|').unwrap_or(t);
    let t = t.strip_suffix('|').unwrap_or(t);
    let mut out = Vec::new();
    let (mut from, mut code, mut was) = (0, false, ' ');
    for (i, c) in t.char_indices() {
        if c == '`' {
            code = !code;
        } else if c == '|' && !code && was != '\\' {
            out.push(t[from..i].trim());
            from = i + 1;
        }
        was = c;
    }
    out.push(t[from..].trim());
    out
}

/// The row of dashes under a table's head: whether each column stands at its right.
fn under(l: &str) -> Option<Vec<bool>> {
    if !l.contains('-') || !l.contains('|') {
        return None;
    }
    cells(l)
        .into_iter()
        .map(|c| {
            let d = c.trim_start_matches(':').trim_end_matches(':');
            (!d.is_empty() && d.bytes().all(|b| b == b'-')).then(|| c.ends_with(':') && !c.starts_with(':'))
        })
        .collect()
}

/// Whether a line ends the paragraph above it.
fn starts(lines: &[&str], i: usize) -> bool {
    let l = lines[i];
    l.trim().is_empty()
        || fence(l).is_some()
        || heading(l).is_some()
        || rule(l)
        || l.trim_start().starts_with('>')
        || mark(l).is_some_and(|(n, _)| n.is_none_or(|n| n == 1))
        || l.contains('|') && lines.get(i + 1).is_some_and(|u| under(u).is_some())
}

/// A box that scrolls sideways can be reached and moved with the keyboard, when it may need to be.
pub(super) fn pre(body: &str, class: &str) -> String {
    let wide = body.lines().any(|l| l.chars().nth(38).is_some());
    format!("<pre class=\"{class}\"{}>{}</pre>", if wide { r#" tabindex="0""# } else { "" }, esc(body))
}

fn blocks(out: &mut String, lines: &[&str], depth: u8, tight: bool) {
    let mut i = 0;
    while i < lines.len() {
        let l = lines[i];
        if l.trim().is_empty() {
            i += 1;
        } else if let Some((c, n)) = fence(l) {
            let from = i + 1;
            let ends = |x: &&str| fence(x).is_some_and(|(d, m)| d == c && m >= n) && x.trim().chars().all(|y| y == c);
            let to = lines[from..].iter().position(ends).map_or(lines.len(), |p| from + p);
            let off = indent(l);
            let body: Vec<&str> = lines[from..to].iter().map(|x| x.get(off.min(indent(x))..).unwrap_or(x)).collect();
            out.push_str(&pre(&body.join("\n"), "code"));
            i = to + 1;
        } else if let Some((n, t)) = heading(l) {
            // the page's own headings are the title and who answered: these come under them
            let h = (n + 2).min(6);
            out.push_str(&format!("<h{h} class=\"h{n}\">"));
            inline(out, t, 0, true);
            out.push_str(&format!("</h{h}>"));
            i += 1;
        } else if rule(l) {
            out.push_str("<hr>");
            i += 1;
        } else if l.trim_start().starts_with('>') && depth < DEEP {
            let to = lines[i..].iter().position(|x| !x.trim_start().starts_with('>')).map_or(lines.len(), |p| i + p);
            let inner: Vec<&str> = lines[i..to].iter().map(|x| &x.trim_start()[1..]).map(|x| x.strip_prefix(' ').unwrap_or(x)).collect();
            out.push_str("<blockquote>");
            blocks(out, &inner, depth + 1, false);
            out.push_str("</blockquote>");
            i = to;
        } else if let Some((n, _)) = mark(l).filter(|_| depth < DEEP) {
            i = list(out, lines, i, n, depth);
        } else if let Some(right) = lines.get(i + 1).filter(|_| l.contains('|')).and_then(|u| under(u)) {
            i = table(out, lines, i, &right);
        } else {
            let mut to = i + 1;
            while to < lines.len() && !starts(lines, to) {
                to += 1;
            }
            let t = lines[i..to].iter().map(|x| x.trim_start()).collect::<Vec<_>>().join("\n");
            if !tight {
                out.push_str("<p>");
            }
            inline(out, t.trim_end(), 0, true);
            if !tight {
                out.push_str("</p>");
            }
            i = to;
        }
    }
}

/// One list from line `i`; where it ends. What's under an item is lines set in as far as its words.
fn list(out: &mut String, lines: &[&str], mut i: usize, first: Option<u32>, depth: u8) -> usize {
    let base = indent(lines[i]);
    let tag = if first.is_some() { "ol" } else { "ul" };
    match first {
        Some(n) if n != 1 => out.push_str(&format!("<ol start=\"{n}\">")),
        _ => out.push_str(&format!("<{tag}>")),
    }
    while i < lines.len() {
        let l = lines[i];
        let Some((n, words)) = mark(l).filter(|_| indent(l) < base + 2) else { break };
        if n.is_some() != first.is_some() || rule(l) {
            break;
        }
        let mut item = vec![l.get(words..).unwrap_or("")];
        i += 1;
        while i < lines.len() {
            let l = lines[i];
            if l.trim().is_empty() {
                // a gap belongs to the item only when something of it follows
                let next = lines[i..].iter().position(|x| !x.trim().is_empty()).map(|p| i + p);
                let Some(next) = next.filter(|n| indent(lines[*n]) >= base + 2) else { break };
                item.resize(item.len() + (next - i), "");
                i = next;
            } else if indent(l) >= base + 2 {
                item.push(l.get(words.min(indent(l))..).unwrap_or(l));
                i += 1;
            } else if starts(lines, i) || mark(l).is_some() {
                break;
            } else {
                item.push(l);
                i += 1;
            }
        }
        let (did, rest) = match item[0].get(..4) {
            Some("[ ] ") => (Some(false), &item[0][4..]),
            Some("[x] " | "[X] ") => (Some(true), &item[0][4..]),
            _ => (None, item[0]),
        };
        item[0] = rest;
        match did {
            Some(d) => out.push_str(&format!("<li class=\"todo\">{}<div>", super::blocks::disc(if d { "done" } else { "open" }))),
            None => out.push_str("<li>"),
        }
        let loose = item.iter().any(|x| x.trim().is_empty()) && item.len() > 1;
        blocks(out, &item, depth + 1, !loose);
        out.push_str(if did.is_some() { "</div></li>" } else { "</li>" });
        // the gap between two items
        while i < lines.len() && lines[i].trim().is_empty() && lines[i..].iter().take(3).any(|x| mark(x).is_some()) {
            i += 1;
        }
    }
    out.push_str(&format!("</{tag}>"));
    i
}

fn table(out: &mut String, lines: &[&str], i: usize, right: &[bool]) -> usize {
    let row = |out: &mut String, l: &str, tag: &str| {
        out.push_str("<tr>");
        for (n, c) in cells(l).into_iter().take(right.len()).enumerate() {
            out.push_str(&format!("<{tag}{}>", if right[n] { " class=\"r\"" } else { "" }));
            inline(out, &c.replace("\\|", "|"), 0, true);
            out.push_str(&format!("</{tag}>"));
        }
        out.push_str("</tr>");
    };
    out.push_str(r#"<div class="table" tabindex="0"><table><thead>"#);
    row(out, lines[i], "th");
    out.push_str("</thead><tbody>");
    let mut at = i + 2;
    while at < lines.len() && lines[at].contains('|') && !lines[at].trim().is_empty() {
        row(out, lines[at], "td");
        at += 1;
    }
    out.push_str("</tbody></table></div>");
    at
}

/// Where each closing mark is next, remembered: looking for the same one again from further on costs nothing until it's
/// passed, and one that isn't there is looked for once.
struct Seek<'a> {
    text: &'a str,
    /// inside a link's own words an address is only words
    links: bool,
    known: Vec<(&'static str, usize)>,
}

impl Seek<'_> {
    fn next(&mut self, what: &'static str, from: usize) -> Option<usize> {
        let known = self.known.iter().position(|k| k.0 == what);
        if let Some(at) = known.map(|k| self.known[k].1).filter(|at| *at >= from) {
            return (at < usize::MAX).then_some(at);
        }
        let at = self.text.get(from..).and_then(|t| t.find(what)).map_or(usize::MAX, |p| from + p);
        match known {
            Some(k) => self.known[k].1 = at,
            None => self.known.push((what, at)),
        }
        (at < usize::MAX).then_some(at)
    }
}

/// Only an address a browser opens as a page or a letter.
fn safe(url: &str) -> bool {
    let head: String = url.chars().take(8).collect::<String>().to_ascii_lowercase();
    ["http://", "https://", "mailto:"].iter().any(|p| head.starts_with(p)) && !url.chars().any(|c| c.is_whitespace() || c.is_control())
}

fn anchor(out: &mut String, url: &str, words: impl FnOnce(&mut String)) {
    out.push_str(&format!(r#"<a href="{}" target="_blank" rel="noopener noreferrer nofollow ugc">"#, esc(url)));
    words(out);
    out.push_str("</a>");
}

/// `[words](to)` or `![words](to)` whose `[` is at `at`; where it ends.
fn link(out: &mut String, s: &mut Seek<'_>, at: usize, depth: u8) -> Option<usize> {
    let text = s.text;
    let mid = s.next("](", at)?;
    let mut end = s.next(")", mid)?;
    let from = mid + 2;
    // an address may hold a pair of its own: (…/Rust_(language))
    if text[from..end].contains('(')
        && let Some(e) = text[end + 1..].find(')').filter(|e| !text[end + 1..end + 1 + e].contains(char::is_whitespace))
    {
        end += 1 + e;
    }
    let words = &text[at + 1..mid];
    if words.contains('\n') && words.contains("\n\n") {
        return None;
    }
    let to = text[from..end].trim();
    // a title after the address isn't shown
    let to = to.split_once(" \"").map_or(to, |x| x.0).trim_start_matches('<').trim_end_matches('>');
    if s.links && safe(to) {
        anchor(out, to, |o| if words.is_empty() { o.push_str(&esc(to)) } else { inline(o, words, depth + 1, false) });
    } else {
        inline(out, words, depth + 1, s.links);
    }
    Some(end + 1)
}

/// A mark with words between: `**so**`. Where it ends.
fn around(out: &mut String, s: &mut Seek<'_>, at: usize, m: &'static str, tag: &str, depth: u8) -> Option<usize> {
    let text = s.text;
    let from = at + m.len();
    let end = s.next(m, from)?;
    let words = &text[from..end];
    let alnum = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    if words.is_empty() || words.starts_with(char::is_whitespace) || words.ends_with(char::is_whitespace) {
        return None;
    }
    // snake_case is a name
    if m.starts_with('_') && (alnum(text[..at].chars().next_back()) || alnum(text[end + m.len()..].chars().next())) {
        return None;
    }
    out.push_str(&format!("<{tag}>"));
    inline(out, words, depth + 1, s.links);
    out.push_str(&format!("</{tag}>"));
    Some(end + m.len())
}

/// Code in a line: up to the same run of marks.
fn code(out: &mut String, s: &mut Seek<'_>, at: usize) -> Option<usize> {
    let run = if s.text[at..].starts_with("``") { "``" } else { "`" };
    let from = at + run.len();
    let end = s.next(run, from).filter(|e| *e > from)?;
    out.push_str(&format!("<code>{}</code>", esc(s.text[from..end].trim())));
    Some(end + run.len())
}

/// An address by itself in the text; where it ends.
fn bare(out: &mut String, text: &str, at: usize) -> Option<usize> {
    let r = &text[at..];
    let host = r.strip_prefix("https://").or_else(|| r.strip_prefix("http://"))?;
    if !host.starts_with(|c: char| c.is_alphanumeric() || c == '[') || text[..at].ends_with(char::is_alphanumeric) {
        return None;
    }
    let end = r.find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '`' | '|')).unwrap_or(r.len());
    let mut url = r[..end].trim_end_matches(['.', ',', ';', ':', '!', '?', '*', '_', '\'']);
    if url.ends_with(')') && !url.contains('(') {
        url = url.trim_end_matches(')');
    }
    anchor(out, url, |o| o.push_str(&esc(url)));
    Some(at + url.len())
}

/// A mention of a task or a crew member, `@[Name](wisp:id)`: its name.
pub(super) fn mention(text: &str, at: usize) -> Option<(&str, usize)> {
    let r = text[at..].strip_prefix("@[")?;
    let mid = r.char_indices().take(202).find(|(_, c)| matches!(c, ']' | '\n')).map(|(i, _)| i)?;
    let to = r[mid..].strip_prefix("](")?;
    let id = to.strip_prefix("wisp:").or_else(|| to.strip_prefix("crew:"))?;
    let n = id.bytes().take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')).count();
    id[n..].starts_with(')').then(|| (&r[..mid], at + 2 + mid + 2 + 5 + n + 1))
}

fn inline(out: &mut String, text: &str, depth: u8, links: bool) {
    if depth > DEEP {
        out.push_str(&esc(text));
        return;
    }
    let mut s = Seek { text, links, known: Vec::new() };
    // plain words since the last mark, written in one go
    let (mut i, mut plain) = (0, 0);
    while i < text.len() {
        let r = &text[i..];
        let mut mine = String::new();
        let end = match r.as_bytes()[0] {
            b'\\' => r[1..].chars().next().filter(char::is_ascii_punctuation).map(|c| {
                mine.push_str(&esc(c.encode_utf8(&mut [0; 4])));
                i + 2
            }),
            b'`' => code(&mut mine, &mut s, i),
            b'*' if r.starts_with("**") => around(&mut mine, &mut s, i, "**", "strong", depth),
            b'*' => around(&mut mine, &mut s, i, "*", "em", depth),
            b'_' if r.starts_with("__") => around(&mut mine, &mut s, i, "__", "strong", depth),
            b'_' => around(&mut mine, &mut s, i, "_", "em", depth),
            b'~' if r.starts_with("~~") => around(&mut mine, &mut s, i, "~~", "s", depth),
            b'@' => mention(text, i).map(|(name, to)| {
                mine.push_str(&format!("@{}", esc(name)));
                to
            }),
            b'[' => link(&mut mine, &mut s, i, depth),
            b'!' if r.starts_with("![") => link(&mut mine, &mut s, i + 1, depth),
            b'h' if links => bare(&mut mine, text, i),
            b'\n' if text[..i].ends_with("  ") => {
                mine.push_str("<br>");
                Some(i + 1)
            }
            _ => None,
        };
        if let Some(end) = end {
            out.push_str(&esc(&text[plain..i]));
            out.push_str(&mine);
            (i, plain) = (end, end);
        } else {
            // a mark that opens nothing is itself, both of its characters at once
            let two = ["**", "__", "~~", "``"].iter().any(|m| r.starts_with(m));
            i += if two { 2 } else { r.chars().next().map_or(1, char::len_utf8) };
        }
    }
    out.push_str(&esc(&text[plain..]));
}

#[cfg(test)]
mod tests {
    use super::html;

    #[test]
    fn words_read_as_written() {
        assert_eq!(
            html("a **b** _c_ `d<e>` snake_case_name 2 * 3"),
            "<p>a <strong>b</strong> <em>c</em> <code>d&#60;e&#62;</code> snake_case_name 2 * 3</p>"
        );
        assert_eq!(html("# One\ntwo\nthree\n\n---"), "<h3 class=\"h1\">One</h3><p>two\nthree</p><hr>");
        assert_eq!(html("in <project>/src, key <secret>"), "<p>in &#60;project&#62;/src, key &#60;secret&#62;</p>");
        assert_eq!(html("ask @[Ada](crew:ada01) \\*so\\*"), "<p>ask @Ada *so*</p>");
        assert_eq!(html("> a\n> > b"), "<blockquote><p>a</p><blockquote><p>b</p></blockquote></blockquote>");
        assert_eq!(html("é** ü ~~ 漢"), "<p>é** ü ~~ 漢</p>");
    }

    #[test]
    fn lists_nest_and_keep_their_numbers() {
        assert_eq!(html("- a\n- b\n  - c\n- d"), "<ul><li>a</li><li>b<ul><li>c</li></ul></li><li>d</li></ul>");
        assert_eq!(html("3. x\n4. y\nafter it"), "<ol start=\"3\"><li>x</li><li>y\nafter it</li></ol>");
        assert_eq!(html("1. a\n\n   ```\n   x\n   ```\n\nend"), "<ol><li><p>a</p><pre class=\"code\">x</pre></li></ol><p>end</p>");
        let t = html("- [x] did\n- [ ] not yet");
        assert!(t.contains("aria-label=\"Done\"") && t.contains("aria-label=\"To do\"") && t.contains("did"), "{t}");
    }

    #[test]
    fn a_table_keeps_a_bar_inside_code() {
        let t = html("| a | b |\n|---|--:|\n| `x|y` | 2 |\nend");
        assert!(t.contains("<th>a</th><th class=\"r\">b</th>") && t.contains("<td><code>x|y</code></td><td class=\"r\">2</td>"), "{t}");
        assert!(t.ends_with("</div><p>end</p>"), "{t}");
    }

    #[test]
    fn only_web_and_mail_addresses_are_links_and_pictures_are_never_fetched() {
        let to = |u: &str| format!("<a href=\"{u}\" target=\"_blank\" rel=\"noopener noreferrer nofollow ugc\">");
        assert_eq!(html("[a](https://x.test/b_(c))"), format!("<p>{}a</a></p>", to("https://x.test/b_(c)")));
        assert_eq!(html("see https://x.test/a."), format!("<p>see {}https://x.test/a</a>.</p>", to("https://x.test/a")));
        assert_eq!(html("![shot](https://x.test/a.png)"), format!("<p>{}shot</a></p>", to("https://x.test/a.png")));
        for bad in ["javascript:alert(1)", "JaVaScRiPt:alert(1)", "data:text/html,x", "src/a.ts:12", "//x.test", "java\tscript:x"] {
            assert!(!html(&format!("[x]({bad})")).contains("<a "), "{bad}");
        }
        // never a link inside a link
        assert_eq!(html("[https://x.test](https://y.test)").matches("<a ").count(), 1);
        let h = html("[a](https://x.test/\"onmouseover=alert(1))");
        assert!(!h.contains("\"onmouseover"), "{h}");
    }

    /// 200 KB of marks that never close: a search that starts over at each would take minutes.
    #[test]
    fn marks_that_never_close_cost_no_more_than_words() {
        let t = std::time::Instant::now();
        for m in ["[", "*a ", "**a ", "`a ``", "_a ", "~~", "![", "> ", "- ", "| ", "@[", "http://", "[a](", "(("] {
            let h = html(&m.repeat(200_000 / m.len()));
            assert!(!h.is_empty(), "{m}");
        }
        assert!(t.elapsed().as_secs() < 20, "{:?}", t.elapsed());
    }
}

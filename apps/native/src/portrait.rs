//! What a web page looks like from afar: its own colours and where its big things sit, read from its HTML. An answer's
//! page is covered by this, blurred, until you ask for the page itself: nothing of it runs before that.

/// Red, green and blue, as a page writes them.
pub type Rgb = [u8; 3];

/// The most parts drawn, and the most of a page that's read.
const PARTS: usize = 22;
const READ: usize = 400_000;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Part {
    /// across the top
    Bar,
    /// words, by how many letters
    Head(u16),
    Words(u16),
    Button,
    Field,
    Picture,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Portrait {
    pub title: String,
    pub bg: Option<Rgb>,
    pub ink: Option<Rgb>,
    /// the one colour it's known by
    pub hot: Option<Rgb>,
    pub parts: Vec<Part>,
}

/// What a page that says nothing before it runs is taken for.
const PLAIN: [Part; 9] = [
    Part::Bar,
    Part::Head(18),
    Part::Words(90),
    Part::Button,
    Part::Picture,
    Part::Words(120),
    Part::Field,
    Part::Words(60),
    Part::Words(140),
];

impl Portrait {
    /// `dark`: which of its two looks a page that has both shows.
    #[must_use]
    pub fn of(html: &str, dark: bool) -> Self {
        let html = &html[..html.floor_char_boundary(READ)];
        let bare = without(html, "script");
        let css = inside(&bare, "style");
        let (day, night) = by_look(&css);
        let look = if dark && !night.is_empty() { format!("{night}{day}") } else { day };
        let body = without(&bare, "style");
        let own = body.find("<body").map_or("", |i| body[i..].split('>').next().unwrap_or_default());
        let get = |names: &[&str]| {
            let styled = attr(own, "style").and_then(|x| said(x, names).map(str::to_owned));
            let v = styled.or_else(|| ["body", ":root", "html", "main"].iter().find_map(|r| rule(&look, r, names).map(str::to_owned)))?;
            colour(&look, &v, 0)
        };
        let meta = || {
            let at = body.find("name=\"theme-color\"")?;
            let tag = &body[body[..at].rfind('<')?..];
            hex(attr(tag.split('>').next()?, "content")?)
        };
        let hot = colours(&look).chain(colours(&body)).filter(|c| vivid(*c) > 0.25).max_by(|a, b| vivid(*a).total_cmp(&vivid(*b)));
        let mut parts = parts(&body);
        if parts.len() < 3 {
            parts = PLAIN.to_vec();
        }
        Self {
            title: written(inside(&body, "title").trim()).chars().take(80).collect(),
            bg: get(&["background-color", "background"]).or_else(meta),
            ink: get(&["color"]),
            hot,
            parts,
        }
    }

    #[must_use]
    pub fn plain() -> Self {
        Self { parts: PLAIN.to_vec(), ..Self::default() }
    }
}

/// The page without what's in `tag`.
fn without(html: &str, tag: &str) -> String {
    let (open, shut) = (format!("<{tag}"), format!("</{tag}"));
    let (mut out, mut rest) = (String::with_capacity(html.len()), html);
    while let Some(i) = rest.find(&open) {
        out.push_str(&rest[..i]);
        rest = rest[i..].find(&shut).map_or("", |j| &rest[i + j..]);
        rest = rest.find('>').map_or("", |j| &rest[j + 1..]);
    }
    out + rest
}

fn inside(html: &str, tag: &str) -> String {
    let (open, shut) = (format!("<{tag}"), format!("</{tag}"));
    let (mut out, mut rest) = (String::new(), html);
    while let Some(i) = rest.find(&open) {
        rest = rest[i..].split_once('>').map_or("", |x| x.1);
        let end = rest.find(&shut).unwrap_or(rest.len());
        out.push_str(&rest[..end]);
        out.push('\n');
        rest = &rest[end..];
    }
    out
}

/// Words as they're read, their signs written out in the page.
fn written(x: &str) -> String {
    let signs = [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&#39;", "'"), ("&nbsp;", " "), ("&amp;", "&")];
    signs.iter().fold(x.to_owned(), |x, (a, b)| x.replace(a, b))
}

/// Its rules by day, and those it keeps for the dark.
fn by_look(css: &str) -> (String, String) {
    let (mut day, mut night, mut rest) = (String::new(), String::new(), css);
    while let Some(i) = rest.find("@media") {
        day.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(open) = rest.find('{') else { break };
        let mut deep = 0_i32;
        let end = rest[open..].char_indices().find(|(_, c)| {
            deep += i32::from(*c == '{') - i32::from(*c == '}');
            deep == 0
        });
        let end = end.map_or(rest.len(), |x| open + x.0);
        if rest[..open].contains("prefers-color-scheme") && rest[..open].contains("dark") {
            night.push_str(&rest[open + 1..end]);
        }
        rest = rest.get(end + 1..).unwrap_or_default();
    }
    day.push_str(rest);
    (day, night)
}

/// What the rule for `of` says of the first of `names`.
fn rule<'a>(css: &'a str, of: &str, names: &[&str]) -> Option<&'a str> {
    css.split('}').find_map(|r| {
        let (who, what) = r.rsplit_once('{')?;
        who.rsplit([';', '\n']).next()?.split(',').any(|w| w.trim() == of).then(|| said(what, names))?
    })
}

fn said<'a>(what: &'a str, names: &[&str]) -> Option<&'a str> {
    names.iter().find_map(|n| what.split(';').filter_map(|d| d.split_once(':')).find(|(k, _)| k.trim() == *n).map(|x| x.1.trim()))
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let rest = &tag[tag.find(&format!(" {name}="))? + name.len() + 2..];
    let q = rest.chars().next().filter(|q| "\"'".contains(*q))?;
    rest[1..].split(q).next()
}

fn colour(css: &str, v: &str, deep: u8) -> Option<Rgb> {
    if let Some(name) = v.find("var(").map(|i| v[i + 4..].split([',', ')']).next().unwrap_or_default().trim()) {
        let to = css.match_indices(name).find_map(|(i, _)| css[i + name.len()..].trim_start().strip_prefix(':'))?;
        return (deep < 4).then(|| colour(css, to.split([';', '}']).next().unwrap_or_default().trim(), deep + 1))?;
    }
    colours(v).next().or_else(|| match v.split_whitespace().next()? {
        "white" => Some([255; 3]),
        "black" => Some([0; 3]),
        _ => None,
    })
}

/// Every colour written out in `css`, in order.
fn colours(css: &str) -> impl Iterator<Item = Rgb> + '_ {
    css.match_indices(['#', '(']).filter_map(|(i, x)| {
        if x == "#" {
            return hex(&css[i..]);
        }
        let before = &css[..i];
        let nums: Vec<f32> = css[i + 1..]
            .split(')')
            .next()?
            .split([',', ' ', '/'])
            .filter_map(|n| n.trim_matches(['%', 'd', 'e', 'g']).parse().ok())
            .collect();
        let [a, b, c, ..] = nums[..] else { return None };
        if before.ends_with("rgb") || before.ends_with("rgba") {
            return Some(rgb(a / 255.0, b / 255.0, c / 255.0));
        }
        (before.ends_with("hsl") || before.ends_with("hsla")).then(|| hsl(a, b / 100.0, c / 100.0))
    })
}

fn rgb(r: f32, g: f32, b: f32) -> Rgb {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // held between 0 and 255
    let x = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    [x(r), x(g), x(b)]
}

fn hsl(h: f32, s: f32, l: f32) -> Rgb {
    let f = |n: f32| {
        let k = (n + h / 30.0).rem_euclid(12.0);
        l - s * l.min(1.0 - l) * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    };
    rgb(f(0.0), f(8.0), f(4.0))
}

fn hex(s: &str) -> Option<Rgb> {
    let d = s.strip_prefix('#')?;
    let d = &d[..d.find(|c: char| !c.is_ascii_hexdigit()).unwrap_or(d.len())];
    let two = |i: usize| u8::from_str_radix(d.get(i..i + 2)?, 16).ok();
    let one = |i: usize| u8::from_str_radix(d.get(i..=i)?, 16).ok().map(|x| x * 17);
    match d.len() {
        3 | 4 => Some([one(0)?, one(1)?, one(2)?]),
        6 | 8 => Some([two(0)?, two(2)?, two(4)?]),
        _ => None,
    }
}

/// How far from grey, near black or near white being no colour at all.
fn vivid(c: Rgb) -> f32 {
    let [r, g, b] = c.map(|x| f32::from(x) / 255.0);
    let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
    if hi < 0.25 { 0.0 } else { (hi - lo) * hi.sqrt() }
}

fn parts(html: &str) -> Vec<Part> {
    let mut out = Vec::new();
    let mut rest = html.find("<body").map_or(html, |i| &html[i..]);
    while let Some(i) = rest.find('<') {
        rest = &rest[i + 1..];
        let end = rest.find(|c: char| !c.is_ascii_alphanumeric()).unwrap_or(rest.len());
        let tag = rest[..end].to_ascii_lowercase();
        let Some((_, after)) = rest.split_once('>') else { break };
        let letters = || {
            let n = after.split('<').next().unwrap_or_default().split_whitespace().map(|w| w.chars().count() + 1).sum::<usize>();
            u16::try_from(n.min(400)).unwrap_or(400)
        };
        let part = match tag.as_str() {
            "nav" | "header" => (!out.contains(&Part::Bar)).then_some(Part::Bar),
            "h1" | "h2" | "h3" => Some(Part::Head(letters().clamp(6, 40))),
            "button" => Some(Part::Button),
            "input" | "select" | "textarea" => Some(Part::Field),
            "img" | "svg" | "video" | "canvas" => Some(Part::Picture),
            // the names in a page's bar are drawn with it
            "p" | "li" | "td" | "label" | "span" | "div" | "a" => {
                Some(letters()).filter(|n| *n > if out.last() == Some(&Part::Bar) { 24 } else { 3 }).map(Part::Words)
            }
            _ => None,
        };
        // an icon in every row is not a picture each
        if part.is_some_and(|p| p != Part::Picture || !out.contains(&p)) {
            out.extend(part);
        }
        if out.len() >= PARTS {
            break;
        }
        rest = after;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{Part, Portrait, colours, hsl};
    #[test]
    fn a_page_is_known_by_its_colours_and_its_big_things() {
        let html = r#"<!doctype html><title>Orders &amp; more</title><style>
            :root{--bg:#fafafa;--hot:rgb(240, 90, 40)} body { margin:0; background: var(--bg); color:#222 }
            @media (prefers-color-scheme: dark){ :root{--bg:#101010} body{color:#eee} } button{background:var(--hot)}</style>
            <body><header>x</header><h1>Orders today</h1><p>Twelve came in since the morning.</p>
            <script>const x = "<h1>no</h1>";</script><button>Ship</button><svg></svg><svg></svg></body>"#;
        let p = Portrait::of(html, false);
        assert_eq!(p.title, "Orders & more");
        assert_eq!((p.bg, p.ink, p.hot), (Some([250, 250, 250]), Some([34, 34, 34]), Some([240, 90, 40])));
        assert_eq!(p.parts, [Part::Bar, Part::Head(13), Part::Words(34), Part::Button, Part::Picture]);
        let night = Portrait::of(html, true);
        assert_eq!((night.bg, night.ink), (Some([16, 16, 16]), Some([238, 238, 238])));
    }

    #[test]
    fn a_page_that_only_starts_a_script_is_still_a_page() {
        let p = Portrait::of("<div id=root></div><script src=/main.tsx></script>", false);
        assert_eq!((p.parts.len(), p.bg), (9, None));
    }

    #[test]
    fn a_broken_page_ends() {
        for x in ["", "<", "<style>", "<style>body{", "@media{", "<body style=\"", "<style>:root{--a:var(--a)}body{color:var(--a)}", "é<h1"]
        {
            let _ = Portrait::of(x, true);
        }
        assert_eq!(colours("#ab #abc #12345678 rgb(1,2)").count(), 2);
        assert_eq!(hsl(0.0, 1.0, 0.5), [255, 0, 0]);
    }
}

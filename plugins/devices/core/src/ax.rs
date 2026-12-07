//! A screen's elements for an agent (`wisp_device ui`, `tap label:`): the tree `devices.ui` answers (iOS's or
//! Android's, one shape) flattened to the elements worth naming, one line each, and found by their words.

use serde_json::Value;

/// The longest label a `ui` line shows.
const LABEL: usize = 80;

/// One element: what it is, its words, its id, and its frame (in `ui` units).
#[derive(Debug, Clone, PartialEq)]
pub struct Element {
    pub kind: String,
    pub label: String,
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Element {
    pub fn middle(&self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    /// `Button "Sign in"`, `TextField #email`, or its kind alone; a long label (a list row's whole text) is cut to
    /// its first 80 characters, which still find it.
    pub fn name(&self) -> String {
        if !self.label.is_empty() {
            let label = match self.label.char_indices().nth(LABEL) {
                Some((at, _)) => format!("{}…", self.label[..at].trim_end()),
                None => self.label.clone(),
            };
            format!("{} \"{label}\"", self.kind)
        } else if !self.id.is_empty() {
            format!("{} #{}", self.kind, self.id)
        } else {
            self.kind.clone()
        }
    }

    /// One line for the agent: `Button "Sign in" #login at 20,600 350×44`.
    pub fn line(&self) -> String {
        let id = if self.id.is_empty() || self.label.is_empty() || self.id.eq_ignore_ascii_case(&self.label) {
            String::new()
        } else {
            format!(" #{}", self.id)
        };
        format!("{}{id} at {:.0},{:.0} {:.0}×{:.0}", self.name(), self.x, self.y, self.w, self.h)
    }
}

fn str_of<'a>(n: &'a Value, k: &str) -> &'a str {
    n.get(k).and_then(Value::as_str).map_or("", str::trim)
}

fn frame(n: &Value) -> Option<(f64, f64, f64, f64)> {
    let f = n.get("frame")?;
    let g = |k: &str| f.get(k).and_then(Value::as_f64);
    Some((g("x")?, g("y")?, g("width")?, g("height")?))
}

/// The screen's size: the first element's frame (the application, or Android's root layout).
pub fn screen(tree: &Value) -> Option<(f64, f64)> {
    let (_, _, w, h) = frame(tree.as_array()?.first()?)?;
    (w > 0.0 && h > 0.0).then_some((w, h))
}

/// An element's words: its label, else its value, else its first labelled child's (Compose keeps a button's text in a
/// child).
fn words(n: &Value, depth: usize) -> String {
    let own = if str_of(n, "AXLabel").is_empty() { str_of(n, "AXValue") } else { str_of(n, "AXLabel") };
    if !own.is_empty() || depth > 3 {
        return own.split_whitespace().collect::<Vec<_>>().join(" ");
    }
    n.get("children")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|c| words(c, depth + 1))
        .find(|w| !w.is_empty())
        .unwrap_or_default()
}

const SKIP: &[&str] =
    &["Application", "Window", "Other", "Group", "FrameLayout", "LinearLayout", "ViewGroup", "ScrollView", "RecyclerView"];

/// The elements worth naming (with words or an id, on screen, not a bare container), top to bottom, left to right;
/// a child that only repeats its parent's words is left out.
pub fn elements(tree: &Value) -> Vec<Element> {
    let (sw, sh) = screen(tree).unwrap_or((f64::MAX, f64::MAX));
    let mut out = Vec::new();
    let mut stack: Vec<(&Value, String, usize)> =
        tree.as_array().map(|a| a.iter().rev().map(|n| (n, String::new(), 0)).collect()).unwrap_or_default();
    while let Some((n, parent, depth)) = stack.pop() {
        if depth > 64 || out.len() > 2000 {
            break;
        }
        let kind = str_of(n, "type");
        let label = words(n, 0);
        let own = !str_of(n, "AXLabel").is_empty() || !str_of(n, "AXValue").is_empty();
        let id = str_of(n, "AXUniqueId");
        let id = id.rsplit_once(":id/").map_or(id, |(_, tail)| tail);
        let mut mine = parent.clone();
        if let Some((x, y, w, h)) = frame(n) {
            let visible = w > 0.0 && h > 0.0 && x < sw && y < sh && x + w > 0.0 && y + h > 0.0;
            let whole = x <= 0.0 && y <= 0.0 && w >= sw && h >= sh;
            let named = !label.is_empty() || !id.is_empty();
            // a layout named only by a child's words is the child's place, not a thing to tap
            let container = SKIP.contains(&kind) && !own;
            if visible && named && !whole && !container && label != parent {
                out.push(Element {
                    kind: if kind.is_empty() { "Element".into() } else { kind.into() },
                    label: label.clone(),
                    id: id.into(),
                    x,
                    y,
                    w,
                    h,
                });
                mine = label;
            }
        }
        for c in n.get("children").and_then(Value::as_array).into_iter().flatten().rev() {
            stack.push((c, mine.clone(), depth + 1));
        }
    }
    out.sort_by(|a, b| (a.y, a.x).partial_cmp(&(b.y, b.x)).unwrap_or(std::cmp::Ordering::Equal));
    out
}

/// The element `q` names: its words or id exactly (any case), else the smallest whose words hold `q`.
pub fn find<'a>(els: &'a [Element], q: &str) -> Option<&'a Element> {
    let q = q.trim().to_lowercase();
    let q = q.trim_start_matches('#');
    let exact =
        els.iter().filter(|e| e.label.to_lowercase() == q || e.id.to_lowercase() == q).min_by(|a, b| (a.w * a.h).total_cmp(&(b.w * b.h)));
    exact.or_else(|| els.iter().filter(|e| e.label.to_lowercase().contains(q)).min_by(|a, b| (a.w * a.h).total_cmp(&(b.w * b.h))))
}

/// A PNG's size from its header.
pub fn png_size(png: &[u8]) -> Option<(u32, u32)> {
    if png.len() < 24 || !png.starts_with(b"\x89PNG") {
        return None;
    }
    Some((u32::from_be_bytes([png[16], png[17], png[18], png[19]]), u32::from_be_bytes([png[20], png[21], png[22], png[23]])))
}

/// The last `lines` lines of a log, at most `bytes` long, cut on a line.
pub fn tail(text: &str, lines: usize, bytes: usize) -> String {
    let all: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let mut out: Vec<&str> = Vec::new();
    let mut size = 0;
    for l in all.iter().rev().take(lines) {
        if size + l.len() + 1 > bytes {
            break;
        }
        size += l.len() + 1;
        out.push(l);
    }
    out.reverse();
    if out.is_empty() { "The log is empty.".to_owned() } else { out.join("\n") }
}

/// From a simulator's `log stream --style compact` lines (`2026-12-06 22:08:47.293 E  Shop[991:3e9] (UIKit) …`): one
/// app's (its process named `exe`), or every process's errors and faults when `exe` is empty.
pub fn ios_log<'a>(lines: impl Iterator<Item = &'a str>, exe: &str) -> Vec<&'a str> {
    lines
        .filter(|l| {
            let mut w = l.split_whitespace().skip(2);
            let (Some(kind), Some(process)) = (w.next(), w.next()) else { return false };
            if exe.is_empty() { matches!(kind, "E" | "F") } else { process.split('[').next() == Some(exe) }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn tree() -> Value {
        json!([{ "type": "FrameLayout", "frame": { "x": 0, "y": 0, "width": 1080, "height": 2400 }, "children": [
            { "type": "View", "AXUniqueId": "dev.app:id/add", "frame": { "x": 400, "y": 700, "width": 280, "height": 90 }, "children": [
                { "type": "TextView", "AXLabel": "Add files", "frame": { "x": 450, "y": 720, "width": 180, "height": 50 } }
            ]},
            { "type": "TextView", "AXLabel": "Keep what your agents make", "frame": { "x": 100, "y": 500, "width": 880, "height": 60 } },
            { "type": "View", "frame": { "x": 0, "y": 3000, "width": 10, "height": 10 }, "AXLabel": "off screen" }
        ]}])
    }

    #[test]
    fn elements_are_the_named_ones_on_screen_top_down() {
        let els = elements(&tree());
        let lines: Vec<String> = els.iter().map(Element::line).collect();
        assert_eq!(lines, ["TextView \"Keep what your agents make\" at 100,500 880×60", "View \"Add files\" #add at 400,700 280×90"]);
        assert_eq!(screen(&tree()), Some((1080.0, 2400.0)));
    }

    #[test]
    fn a_tap_finds_an_element_by_its_words_or_id() {
        let els = elements(&tree());
        assert_eq!(find(&els, "add files").map(Element::middle), Some((540.0, 745.0)));
        assert_eq!(find(&els, "#add").map(|e| e.kind.as_str()), Some("View"));
        assert_eq!(find(&els, "agents").map(|e| e.label.as_str()), Some("Keep what your agents make"));
        assert!(find(&els, "nothing like it").is_none());
        let row = Element { kind: "View".into(), label: "word ".repeat(40), id: String::new(), x: 0.0, y: 0.0, w: 1.0, h: 1.0 };
        assert_eq!(row.name(), format!("View \"{}…\"", "word ".repeat(16).trim_end()));
        assert!(find(std::slice::from_ref(&row), "word word").is_some());
    }

    #[test]
    fn an_ios_log_keeps_one_app_or_every_error() {
        let log = "Timestamp               Ty Process[PID:TID]\n\
                   2026-12-06 22:08:47.293 Df Shop[991:3e9] (UIKit) tapped\n\
                   2026-12-06 22:08:47.300 E  SpringBoard[12:1] lost\n\
                   2026-12-06 22:08:47.301 F  Shop[991:3e9] crashed\n\
                   2026-12-06 22:08:47.302 Df ShopKit[5:1] other";
        assert_eq!(ios_log(log.lines(), "Shop").len(), 2);
        let errors = ios_log(log.lines(), "");
        assert_eq!(errors.len(), 2);
        assert!(errors[0].contains("SpringBoard"));
    }

    #[test]
    fn png_size_and_log_tail() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend_from_slice(&1080u32.to_be_bytes());
        png.extend_from_slice(&2400u32.to_be_bytes());
        assert_eq!(png_size(&png), Some((1080, 2400)));
        assert_eq!(tail("a\nb\n\nc\n", 2, 100), "b\nc");
        assert_eq!(tail("", 2, 100), "The log is empty.");
    }
}

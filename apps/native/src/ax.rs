//! What a phone's screen says it holds (its accessibility tree), and which of it a mark is about. Places come as
//! fractions of the screen as it's seen; the notes keep them in points, like the tree (`plugins/design/ui/src/device.ts`).

use serde_json::{Value, json};
use wisp_view::model::s;

use crate::member::all as list;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Box4 {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

fn num(v: &Value, k: &str) -> f64 {
    v.get(k).and_then(Value::as_f64).unwrap_or(0.0)
}

fn frame(n: &Value) -> Option<Box4> {
    let f = n.get("frame").filter(|f| f.is_object())?;
    Some(Box4 { x: num(f, "x"), y: num(f, "y"), w: num(f, "width"), h: num(f, "height") }).filter(|b| b.w > 0.0 && b.h > 0.0)
}

fn flat<'a>(n: &'a Value, deep: usize, out: &mut Vec<(&'a Value, Box4)>) {
    if deep > 64 || out.len() > 5000 {
        return;
    }
    if let Some(b) = frame(n) {
        out.push((n, b));
    }
    for c in list(n, "children") {
        flat(c, deep + 1, out);
    }
}

/// An element's words: its own, else its first named child's (Android keeps a button's text in a child).
fn words(n: &Value, deep: usize) -> &str {
    let own = [s(n, "AXLabel"), s(n, "AXValue")].into_iter().map(str::trim).find(|t| !t.is_empty()).unwrap_or("");
    if !own.is_empty() || deep > 3 {
        return own;
    }
    list(n, "children").iter().map(|c| words(c, deep + 1)).find(|t| !t.is_empty()).unwrap_or("")
}

fn kind(n: &Value) -> &str {
    [s(n, "type"), s(n, "role_description")].into_iter().find(|t| !t.is_empty()).unwrap_or("element")
}

fn name(n: &Value) -> String {
    let w = words(n, 0).split_whitespace().collect::<Vec<_>>().join(" ");
    if w.is_empty() {
        return kind(n).to_owned();
    }
    let w = if w.chars().count() > 60 { w.chars().take(59).chain(['…']).collect() } else { w };
    format!("{} \"{w}\"", kind(n))
}

/// The same box in a screen turned `t` back.
fn spin(b: Box4, t: i64) -> Box4 {
    let at = |x: f64, y: f64| match t {
        90 => (y, 1.0 - x),
        -90 => (1.0 - y, x),
        180 => (1.0 - x, 1.0 - y),
        _ => (x, y),
    };
    let ((ax, ay), (bx, by)) = (at(b.x, b.y), at(b.x + b.w, b.y + b.h));
    Box4 { x: ax.min(bx), y: ay.min(by), w: (bx - ax).abs(), h: (by - ay).abs() }
}

/// A mark's note as the page's own script would send it, with what's under it in place of the page's element.
#[must_use]
pub fn note(m: &Value, tree: &Value, android: bool, device: &str) -> Value {
    let turn = m.get("turn").and_then(Value::as_i64).unwrap_or(0);
    // a simulator's picture is three pixels to a point and stays upright
    let k = if android { 1.0 } else { 3.0 };
    let (fw, fh) = (num(m, "fw") / k, num(m, "fh") / k);
    let seen = if turn.abs() == 90 { (fh, fw) } else { (fw, fh) };
    let mut all = Vec::new();
    for n in tree.as_array().into_iter().flatten() {
        flat(n, 0, &mut all);
    }
    let own = tree.as_array().and_then(|t| t.first()).and_then(frame).map(|b| (b.w, b.h));
    let screen = own.unwrap_or(seen);
    // an iPhone's home screen doesn't turn with the phone: its tree is upright under a turned picture
    let up = match (own, turn) {
        (Some(_), 180) if !android && !device.to_lowercase().contains("ipad") => 180,
        (Some(o), 90 | -90) if !android && (o.0 > o.1) != (seen.0 > seen.1) => turn,
        _ => 0,
    };
    let f = spin(Box4 { x: num(m, "x"), y: num(m, "y"), w: num(m, "w"), h: num(m, "h") }, up);
    let at = Box4 { x: f.x * screen.0, y: f.y * screen.1, w: f.w * screen.0, h: f.h * screen.1 };
    let rect = |b: Box4| json!({ "x": b.x.round(), "y": b.y.round(), "w": b.w.round(), "h": b.h.round() });
    let root = |n: &Value, b: &Box4| {
        matches!(s(n, "type"), "Application" | "Window") || (b.x <= 0.0 && b.y <= 0.0 && b.w >= screen.0 && b.h >= screen.1)
    };
    all.retain(|(n, b)| !root(n, b));
    let mut out = json!({ "kind": s(m, "kind"), "turn": turn, "rect": rect(at), "viewport": { "width": screen.0.round(), "height": screen.1.round() } });
    match s(m, "kind") {
        "element" => {
            let holds = |b: &Box4| at.x >= b.x && at.y >= b.y && at.x <= b.x + b.w && at.y <= b.y + b.h;
            let hit = all.iter().filter(|(_, b)| holds(b)).min_by(|a, b| (a.1.w * a.1.h).total_cmp(&(b.1.w * b.1.h)));
            if let Some((n, b)) = hit {
                out["rect"] = rect(*b);
                out["tag"] = json!(kind(n));
                out["text"] = json!(words(n, 0));
                out["selector"] = json!(s(n, "AXUniqueId"));
            }
        }
        "area" => {
            let inside = |b: &Box4| b.x >= at.x && b.y >= at.y && b.x + b.w <= at.x + at.w && b.y + b.h <= at.y + at.h;
            let mut l: Vec<_> = all.iter().filter(|(n, b)| inside(b) && !words(n, 0).is_empty()).collect();
            l.sort_by(|a, b| (a.1.w * a.1.h).total_cmp(&(b.1.w * b.1.h)));
            out["inside"] = l.iter().take(6).map(|(n, _)| json!(name(n))).collect();
        }
        _ => {}
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(w: f64, h: f64) -> Value {
        let f = |x: f64, y: f64, w: f64, h: f64| json!({ "x": x, "y": y, "width": w, "height": h });
        json!([{ "type": "Application", "frame": f(0.0, 0.0, w, h), "children": [
            { "type": "Group", "frame": f(0.0, 100.0, w, 200.0), "children": [
                { "type": "Button", "AXUniqueId": "buy", "frame": f(20.0, 120.0, 100.0, 40.0), "children": [{ "type": "StaticText", "AXLabel": " Buy  now " }] }
            ]}
        ]}])
    }

    fn mark(kind: &str, x: f64, y: f64, w: f64, h: f64, turn: i64) -> Value {
        json!({ "kind": kind, "x": x, "y": y, "w": w, "h": h, "turn": turn, "fw": 1200, "fh": 2400 })
    }

    #[test]
    fn a_mark_names_the_smallest_thing_under_it() {
        let n = note(&mark("element", 0.1, 0.17, 0.0, 0.0, 0), &tree(400.0, 800.0), false, "iPhone 17");
        assert_eq!((s(&n, "tag"), s(&n, "text"), s(&n, "selector")), ("Button", "Buy  now", "buy"));
        assert_eq!(n["rect"], json!({ "x": 20.0, "y": 120.0, "w": 100.0, "h": 40.0 }));
        let n = note(&mark("area", 0.0, 0.1, 1.0, 0.3, 0), &tree(400.0, 800.0), false, "iPhone 17");
        assert_eq!(n["inside"], json!(["Button \"Buy now\"", "Group \"Buy now\""]));
    }

    #[test]
    fn a_home_screen_that_stayed_upright_is_read_upright() {
        // the picture is turned a quarter, the tree isn't: the button is where the hand is, not where the numbers say
        let n = note(&mark("element", 1.0 - 0.17, 0.1, 0.0, 0.0, 90), &tree(400.0, 800.0), false, "iPhone 17");
        assert_eq!(s(&n, "tag"), "Button");
    }

    #[test]
    fn without_a_tree_the_place_is_said_in_points() {
        let n = note(&mark("shot", 0.0, 0.0, 1.0, 1.0, 0), &Value::Null, false, "");
        assert_eq!(n["viewport"], json!({ "width": 400.0, "height": 800.0 }));
    }
}

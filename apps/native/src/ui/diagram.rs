//! Diagrams in an answer: a fence of Mermaid and a `flow` block, drawn alike. A press opens one over the window, as a
//! picture is.

use std::fmt::Write as _;

use rune::{El, col, el};
use rune_kit::markdown::{Markdown, MarkdownStyle};
use rune_kit::mermaid::{self, Drawing};
use serde_json::Value;
use wisp_view::model::s;

use super::{Look, blocks, pics};
use crate::state::App;

/// What's left around an opened one.
const AROUND: f32 = 24.0;

fn style(l: &Look) -> MarkdownStyle {
    crate::reading(&l.t).diagram_max_width(blocks::wide(l))
}

/// Words that may have diagrams among them.
pub fn among(md: Markdown, l: &Look) -> Markdown {
    // the frame holds nothing that changes
    md.style(style(l)).diagram_frame(|card, d| if d.open { card } else { opens(card, d.source) }).diagram_frame_key(())
}

fn opens(card: El, source: &str) -> El {
    let source = source.to_owned();
    col()
        .key("diagram")
        .w_full()
        .role("button")
        .label("Open the diagram")
        .focusable(true)
        .cursor(rune::Cursor::Pointer)
        .child(card)
        .on_press(move |s: &mut App| (s.drawn, s.zoom) = (Some(source.clone()), Some(pics::DRAWN.to_owned())))
}

/// One that's open: how big it is, and what draws it.
pub struct Opened {
    pub size: [f32; 2],
    drawing: Drawing,
}

/// The diagram laid out anew for the room there is.
pub fn opened(source: &str, room: [f32; 2], l: &Look) -> Option<Opened> {
    let look = crate::reading(&l.t).diagram_min_scale(0.0);
    let drawing = mermaid::drawing(source, &look, (room[0] - AROUND * 2.0).max(120.0))?;
    Some(Opened { size: drawing.size.map(|x| x + AROUND * 2.0), drawing })
}

impl Opened {
    /// It in `place`, which is this big.
    pub fn within(self, place: El, [w, h]: [f32; 2]) -> El {
        let [dw, dh] = self.drawing.size;
        let drawn =
            el().absolute((w - dw) / 2.0, (h - dh) / 2.0).size(dw, dh).scale(w / self.size[0]).instant_changes().child(self.drawing.el);
        place.radius(crate::theme::round(12.0)).fill(self.drawing.surface).child(drawn)
    }
}

/// A `flow` block. `None`: more than can be drawn.
pub fn flow(b: &Value, l: &Look) -> Option<El> {
    let (source, look) = (source(b), style(l));
    Some(opens(mermaid::render(&source, &look)?, &source))
}

/// A `flow` block as Mermaid writes one. One with no edges goes through its nodes in order.
fn source(b: &Value) -> String {
    let list = |k: &str| b.get(k).and_then(Value::as_array).into_iter().flatten();
    let mut ids: Vec<&str> = Vec::new();
    let mut out = "flowchart LR\n".to_owned();
    for n in list("nodes") {
        let id = if s(n, "id").is_empty() { s(n, "label") } else { s(n, "id") };
        if ids.contains(&id) {
            continue;
        }
        let name = if s(n, "label").is_empty() { id } else { s(n, "label") };
        let note = if s(n, "note").is_empty() { String::new() } else { format!("<br>{}", quoted(s(n, "note"))) };
        let _ = writeln!(out, "n{}[\"{}{note}\"]", ids.len(), quoted(name));
        ids.push(id);
    }
    let named = ids.len();
    let mut ways = String::new();
    for e in list("edges").filter_map(Value::as_array) {
        let at = |i: usize| e.get(i).and_then(Value::as_str).unwrap_or_default();
        let mut place = |id| {
            ids.iter().position(|x| *x == id).unwrap_or_else(|| {
                // an edge to what no node names
                let _ = writeln!(out, "n{}[\"{}\"]", ids.len(), quoted(id));
                ids.push(id);
                ids.len() - 1
            })
        };
        let (from, to) = (place(at(0)), place(at(1)));
        let why = if at(2).is_empty() { String::new() } else { format!("|\"{}\"|", quoted(at(2))) };
        let _ = writeln!(ways, "n{from} -->{why} n{to}");
    }
    if ways.is_empty() {
        for n in 1..named {
            let _ = writeln!(ways, "n{} --> n{n}", n - 1);
        }
    }
    out + &ways
}

/// Words that stay words between Mermaid's quotes.
fn quoted(words: &str) -> String {
    let mut out = String::with_capacity(words.len());
    for c in words.split_whitespace().collect::<Vec<_>>().join(" ").chars() {
        match c {
            '#' => out.push_str("#35;"),
            '"' => out.push_str("#quot;"),
            '<' => out.push_str("#lt;"),
            '>' => out.push_str("#gt;"),
            '`' => out.push_str("#96;"),
            '\\' => out.push_str("#92;"),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use rune::{Env, Runtime};
    use serde_json::json;

    use super::source;
    use crate::link::{Link, News};
    use crate::state::{App, Page};
    use crate::ui;
    use wisp_protocol::Row;

    #[test]
    fn a_flow_is_written_as_mermaid() {
        let b = json!({ "nodes": [{ "id": "a", "label": "Say \"hi\"", "note": "x < y" }, { "id": "b" }], "edges": [["a", "b", "yes"], ["b", "c"]] });
        assert_eq!(
            source(&b),
            "flowchart LR\nn0[\"Say #quot;hi#quot;<br>x #lt; y\"]\nn1[\"b\"]\nn2[\"c\"]\nn0 -->|\"yes\"| n1\nn1 --> n2\n"
        );
        let chain = json!({ "nodes": [{ "id": "a" }, { "id": "b" }, { "id": "c" }] });
        assert!(source(&chain).ends_with("n0 --> n1\nn1 --> n2\n"));
    }

    fn told(size: (f32, f32), blocks: &serde_json::Value) -> Runtime<App> {
        let mut rt = Runtime::new(App::with(Link::offline()), ui::view, size, Env::new(true, 2.0));
        let row = |e: &str, id: &str, v| Row { e: e.to_owned(), id: id.to_owned(), v };
        let task = json!({ "id": "t", "agent": "claude", "state": "idle", "title": "Flow", "created_at": 1, "updated_at": 2,
        "body": { "cwd": "/code/web" }, "summary": { "project": "web", "status": "done" } });
        let turn = json!({ "id": "u0", "idx": 0, "session_id": "t", "status": "done", "by": "user", "prompt": "Draw it",
        "started_at": 1, "answer": "Done.", "presentation": { "blocks": blocks } });
        rt.update(move |s, _| {
            s.waker = Some(std::sync::Arc::new(|| {}));
            s.hear(vec![News::Snapshot("list".to_owned(), vec![row("session", "t", task.clone())])]);
            s.go(Page::Task("t".to_owned()));
            s.hear(vec![News::Snapshot("session:t".to_owned(), vec![row("session", "t", task), row("turn", "u0", turn)])]);
        });
        for _ in 0..30 {
            rt.frame(0.02);
        }
        rt
    }

    #[test]
    fn a_fence_and_a_flow_are_drawn_and_open_whole() {
        let fence = json!([{ "type": "markdown", "text": "So:\n\n```mermaid\nflowchart LR\nA[Ask] --> B[Answer]\n```" }]);
        let flow = json!([{ "type": "flow", "title": "Path", "nodes": [{ "id": "a", "label": "Ask" }, { "id": "b", "label": "Answer" }] }]);
        for size in [(1200.0, 800.0), (390.0, 844.0)] {
            for blocks in [&fence, &flow] {
                let mut rt = told(size, blocks);
                let at = rt.elements().iter().find(|e| e.key.as_deref() == Some("diagram")).map(|e| e.rect);
                let Some([x, _, w, h]) = at else { panic!("{size:?}: {blocks} isn't drawn") };
                assert!(h > 40.0 && x >= 0.0 && x + w <= size.0, "{size:?}: {at:?}");
                rt.click("diagram");
                rt.frame(0.02);
                let words = rt.elements().iter().filter(|e| e.path.contains("whole-pic") && e.text.is_some()).count();
                assert!(words >= 2, "{size:?}: {blocks} opens without its words");
            }
        }
    }
}

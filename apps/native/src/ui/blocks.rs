//! An answer's rich blocks. The ones drawn here read as text; a kind this app doesn't draw yet says what it is and that
//! the browser shows it, so nothing in an answer goes missing silently.

use rune::{El, col, el, row, text};
use rune_kit::markdown::Markdown;
use serde_json::Value;
use wisp_view::model::s;

use super::{Look, button, ic, words};
use crate::icons;
use crate::state::App;
use crate::theme;

fn items(b: &Value) -> impl Iterator<Item = &Value> {
    b.get("items").and_then(Value::as_array).into_iter().flatten()
}

pub fn view(id: &str, b: &Value, i: usize, last: bool, l: &Look) -> El {
    let c = col().key(format!("block-{i}")).w_full().mt(18.0).gap(6.0);
    let titled = |c: El| {
        let t = s(b, "title");
        if t.is_empty() { c } else { c.child(words("title", t, theme::ROW_B, l.t.ink)) }
    };
    match s(b, "type") {
        "markdown" => c.child(
            Markdown::new(s(b, "text").to_owned())
                .key(format!("block-md-{i}"))
                .selectable(true)
                .scroll_wide(true)
                .style(crate::reading(l.t.dark))
                .build(&crate::kit(l.t.dark))
                .w_full(),
        ),
        "hero" => {
            let sum = s(b, "summary");
            let c = c.child(words("title", s(b, "title"), theme::HEAD, l.t.ink));
            if sum.is_empty() { c } else { c.child(words("sum", sum, theme::BODY, l.t.ink)) }
        }
        "callout" => {
            let tone = match s(b, "tone") {
                "danger" => l.t.bad,
                "warn" => l.t.ask,
                "success" => l.t.fin,
                _ => l.t.mut_,
            };
            titled(c).child(
                row()
                    .w_full()
                    .gap(10.0)
                    .items_start()
                    .child(el().mt(8.0).size(7.0, 7.0).radius(3.5).fill(tone))
                    .child(words("text", s(b, "text"), theme::ROW, l.t.ink).grow(1.0).min_w(0.0)),
            )
        }
        "checklist" | "steps" => titled(c).children(items(b).enumerate().map(|(n, x)| step(n, x, l))),
        "tests" => {
            let n = |k: &str| b.get(k).and_then(Value::as_i64).unwrap_or(0);
            let (pass, fail) = (n("passed"), n("failed"));
            let said = if fail > 0 { format!("{pass} passed, {fail} failed") } else { format!("{pass} passed") };
            c.child(
                row()
                    .gap(10.0)
                    .center_y()
                    .child(ic(if fail > 0 { &icons::X } else { &icons::CHECK }, 15.0, if fail > 0 { l.t.bad } else { l.t.fin }))
                    .child(text(said).font(theme::ROW).color(l.t.ink))
                    .child(text(s(b, "command").to_owned()).font(theme::CODE).color(l.t.mut_).truncate()),
            )
        }
        "files" | "tree" => titled(c).children(
            items(b)
                .enumerate()
                .map(|(n, x)| text(s(x, "path").to_owned()).key(format!("f{n}")).font(theme::CODE).color(l.t.ink).truncate()),
        ),
        "question" => {
            let mut r = row().key("options").w_full().gap(8.0).flex_wrap();
            for (n, o) in b.get("options").and_then(Value::as_array).into_iter().flatten().enumerate().filter(|_| last) {
                let say = if s(o, "reply").is_empty() { s(o, "label") } else { s(o, "reply") }.to_owned();
                let id = id.to_owned();
                r = r.child(button(&format!("o{n}"), s(o, "label"), false, l).on_press(move |s: &mut App| s.answer(&id, None, &say)));
            }
            c.gap(12.0).child(words("q", s(b, "question"), theme::STRONG, l.t.ink)).child(r)
        }
        "next" | "actions" => c.children(items(b).filter(|_| last).enumerate().filter_map(|(n, x)| {
            // a shell command isn't run from here yet: only replies
            let (label, say) = x.as_str().map_or_else(|| (s(x, "label"), s(x, "reply")), |t| (t, t));
            let (id, say2) = (id.to_owned(), say.to_owned());
            (!say.is_empty()).then(|| {
                row()
                    .key(format!("n{n}"))
                    .role("button")
                    .label(label.to_owned())
                    .focusable(true)
                    .w_full()
                    .min_h(if l.phone { 44.0 } else { 32.0 })
                    .gap(9.0)
                    .center_y()
                    .child(ic(&icons::CHEV, 13.0, l.t.mut_))
                    .child(text(label.to_owned()).font(theme::ROW).color(l.t.mut_).truncate())
                    .on_press(move |s: &mut App| s.answer(&id, None, &say2))
            })
        })),
        other => {
            let name = if s(b, "title").is_empty() { s(b, "caption") } else { s(b, "title") };
            let kind = if other.is_empty() { "block" } else { other };
            let said =
                if name.is_empty() { format!("A {kind}, shown in the browser") } else { format!("{name} ({kind}, shown in the browser)") };
            c.child(words("other", said, theme::SMALL, l.t.mut_))
        }
    }
}

/// A line of a checklist, or of the steps a turn says it took.
fn step(n: usize, x: &Value, l: &Look) -> El {
    let done = x.get("done").and_then(Value::as_bool).unwrap_or(s(x, "status") == "done");
    let label = if s(x, "text").is_empty() { s(x, "title") } else { s(x, "text") };
    let mark = if done { ic(&icons::CHECK, 15.0, l.t.fin) } else { el().size(9.0, 9.0).radius(4.5).border(1.5, l.t.mut_) };
    row()
        .key(format!("i{n}"))
        .w_full()
        .gap(10.0)
        .items_start()
        .child(el().size(18.0, 20.0).center().child(mark))
        .child(words("t", label, theme::ROW, l.t.ink).grow(1.0).min_w(0.0))
}

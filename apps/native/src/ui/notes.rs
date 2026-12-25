//! What a task keeps in mind, beside it: its notes section by section, how long its conversation has got, and what each
//! shortening of it lost.

use rune::{El, PopupItem, PopupMenu, Tx, col, row, text};
use serde_json::{Value, json};
use wisp_view::model::{Transcript, s};

use super::desk::act;
use super::{Look, button, ic, icon_button, words};
use crate::desk::{Kind, Sheet, field};
use crate::icons;
use crate::link::{For, Then};
use crate::state::{App, now_ms};
use crate::theme;

/// A section, its name, and what goes in it.
const PARTS: [(&str, &str, &str); 7] = [
    ("goal", "Goal", "What done looks like, in a sentence or two"),
    ("constraints", "Rules", "What it must and must not do, one a line"),
    ("decisions", "Decided", "What was chosen and why, one a line"),
    ("failed", "Tried, didn't work", "What didn't work and why, so nobody tries it again"),
    ("state", "Where it stands", "What's done and what's next"),
    ("open", "Still open", "What's not decided or not known yet, one a line"),
    ("files", "Files that matter", "Paths, with a word on each"),
];

/// Asked for longer ago than this, a check of what was kept was cut off.
const CUT: i64 = 10 * 60_000;

/// How worn the conversation is, and why, in words. Nothing while it's fine.
#[must_use]
pub fn worn(h: &Value) -> Option<(bool, String)> {
    let level = s(h, "level");
    if !matches!(level, "heavy" | "worn") {
        return None;
    }
    let n = |k: &str| h.get(k).and_then(Value::as_i64).unwrap_or(0);
    let mut why = Vec::new();
    let share = h.get("share").and_then(Value::as_f64).unwrap_or(0.0);
    if share >= 0.6 {
        why.push(format!("its memory is {} full", crate::ends::pct(share)));
    }
    match n("compactions") {
        0 => {}
        1 => why.push("it was shortened once".to_owned()),
        c => why.push(format!("it was shortened {c} times")),
    }
    let again = h.pointer("/repeat/n").and_then(Value::as_i64).unwrap_or(0);
    if again >= 2 {
        why.push(format!("the same error came {again} times"));
    }
    if n("reverted") >= 2 {
        why.push(format!("{} of its edits were undone", n("reverted")));
    }
    if n("turns") >= 20 {
        why.push(format!("{} messages so far", n("turns")));
    }
    Some((level == "worn", why.join(", ")))
}

/// Whether you wrote something since its agent last read the notes.
fn unread(o: &Transcript) -> bool {
    let n = |k: &str| o.of("threads_meta").next().and_then(|m| m.get(k)).and_then(Value::as_i64).unwrap_or(0);
    n("rev") > n("seen") && o.of("threads_notes").any(|r| s(r, "by") == "you" && !s(r, "text").is_empty())
}

pub fn view(app: &App, id: &str, l: &Look) -> El {
    let Some(o) = app.open_of(id) else { return rune::el() };
    let t = app.task(id).unwrap_or(&Value::Null);
    // a helper reads its lead's; a side discussion has its own (ADR-0239)
    let lead = !s(t, "parentId").is_empty() && t.get("sideOf").is_none_or(Value::is_null);
    let mut c = col().key("notes").w_full().px(24.0).pt(8.0).pb(32.0).gap(20.0);
    if let Some(x) = health(id, &o.thread_health(), s(t, "state") == "running" || lead, l) {
        c = c.child(x);
    }
    let row_of = |sec: &str| o.of("threads_notes").find(|r| s(r, "section") == sec && !s(r, "text").trim().is_empty());
    let full: Vec<_> = PARTS.iter().filter_map(|p| Some((p, row_of(p.0)?))).collect();
    if full.is_empty() {
        c = c.child(
            col().key("none").w_full().gap(6.0).child(text("Nothing noted yet").font(theme::strong()).color(l.t.ink)).child(words(
                "none-says",
                if lead { "Its lead keeps the notes." } else { "The agent writes down the goal, what was decided and what didn't work. It reads them again with each message, so they outlast a long conversation." },
                theme::row(),
                l.t.mut_,
            )),
        );
    }
    for (p, r) in &full {
        c = c.child(section(id, p, r, lead, l));
    }
    if unread(o) && !lead {
        c = c.child(words("unread", "It reads what you changed with your next message.", theme::small(), l.t.mut_));
    }
    let empty: Vec<_> = PARTS.iter().filter(|p| row_of(p.0).is_none()).collect();
    if !lead && !empty.is_empty() {
        let adds = empty.into_iter().map(|p| {
            let id = id.to_owned();
            act(&format!("add-{}", p.0), &format!("+ {}", p.1), l).on_press(move |s: &mut App, tx: &mut Tx| s.write_note(&id, p, "", tx))
        });
        c = c.child(row().key("adds").w_full().ml(-8.0).flex_wrap().gap(2.0).children(adds.collect::<Vec<_>>()));
    }
    col().key("notes-scroll").w_full().grow(1.0).min_h(0.0).scroll(rune::ScrollSpec::default()).child(c.children(kept(o, l)))
}

fn health(id: &str, h: &Value, busy: bool, l: &Look) -> Option<El> {
    let (bad, why) = worn(h)?;
    let mut top = col().key("health").w_full().gap(4.0).child(
        text(if bad { "This conversation is worn" } else { "This conversation is getting long" }).font(theme::strong()).color(l.t.ink),
    );
    if !why.is_empty() {
        let mut why = why;
        if let Some(c) = why.get(0..1).map(str::to_uppercase) {
            why.replace_range(0..1, &c);
        }
        top = top.child(words("why", format!("{why}."), theme::row(), l.t.mut_));
    }
    if !busy {
        let of = id.to_owned();
        top = top.child(
            row().mt(6.0).child(
                button("fresh", "Start it fresh", bad, l)
                    .help("The same task goes on in a new conversation, from a brief you read first")
                    .on_press(move |s: &mut App| s.brief(&of)),
            ),
        );
    }
    Some(top)
}

fn section(id: &str, p: &'static (&'static str, &'static str, &'static str), r: &Value, lead: bool, l: &Look) -> El {
    let who = if s(r, "by") == "you" { "you" } else { "its agent" };
    let at = r.get("at").and_then(Value::as_i64).unwrap_or(0);
    let mut head = row().w_full().h(28.0).gap(8.0).center_y().child(text(p.1).font(theme::row_b()).color(l.t.ink)).child(
        text(format!("{who}, {}", crate::ui::ago(at)))
            .font(theme::small())
            .color(l.t.mut_)
            .grow(1.0)
            .truncate()
            .group_opacity(l.kept(), 1.0),
    );
    if !lead {
        let (a, b) = (id.to_owned(), id.to_owned());
        let now = s(r, "text").to_owned();
        let mut tools = row().gap(2.0).group_opacity(if l.finger { 1.0 } else { 0.0 }, 1.0);
        if r.get("rev").and_then(Value::as_i64).unwrap_or(0) > 1 {
            tools = tools.child(
                icon_button(&format!("before-{}", p.0), &icons::CLOCK, "Earlier versions", l)
                    .size(l.tall(28.0), l.tall(28.0))
                    .help("Earlier versions")
                    .on_press(move |s: &mut App, tx: &mut Tx| s.note_versions(&a, p, tx)),
            );
        }
        tools = tools.child(
            icon_button("edit", &icons::PEN, "Change it", l)
                .size(l.tall(28.0), l.tall(28.0))
                .help("Change it")
                .on_press(move |s: &mut App, tx: &mut Tx| s.write_note(&b, p, &now, tx)),
        );
        head = head.child(tools);
    }
    let body = super::task::prose(&format!("note-{}", p.0), &listed(p.0, s(r, "text")), false, l);
    col().key(p.0).w_full().hover_group().child(head).child(body)
}

/// A section of one-a-line things is kept as lines: read, it's a list.
fn listed(part: &str, words: &str) -> String {
    let lines = || words.lines().map(str::trim).filter(|x| !x.is_empty());
    if matches!(part, "goal" | "state") || lines().count() < 2 || lines().any(|x| x.starts_with(['-', '*', '#', '`'])) {
        return words.to_owned();
    }
    lines().map(|x| format!("- {x}")).collect::<Vec<_>>().join("\n")
}

/// What each shortening of the conversation kept of the notes, newest first.
/// The line under a turn whose start was shortened: what was asked of it, and how much it still knew.
pub fn after(o: &Transcript, turn: &str, l: &Look) -> Option<El> {
    let a = o.of("threads_audit").filter_map(|r| r.get("body")).find(|b| s(b, "turn") == turn && s(b, "status") == "done")?;
    let n = |k: &str| a.get(k).and_then(Value::as_i64).unwrap_or(0);
    let lost: Vec<&str> = a.get("lost").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
    let says = if lost.is_empty() {
        "The conversation was shortened, and it remembered everything.".to_owned()
    } else {
        format!("The conversation was shortened, and it remembered {} of {}.", n("kept"), n("total"))
    };
    let line = words("shortened", says, theme::small(), l.t.mut_).mt(8.0);
    Some(if lost.is_empty() { line } else { line.help(format!("It forgot: {}", lost.join("; "))) })
}

fn kept(o: &Transcript, l: &Look) -> Option<El> {
    let mut list: Vec<&Value> = o.of("threads_audit").filter_map(|r| r.get("body")).collect();
    let at = |v: &Value| v.get("at").and_then(Value::as_i64).unwrap_or(0);
    list.sort_by_key(|v| std::cmp::Reverse(at(v)));
    if list.is_empty() {
        return None;
    }
    let rows = list.iter().enumerate().map(|(i, a)| {
        let n = |k: &str| a.get(k).and_then(Value::as_i64).unwrap_or(0);
        let lost: Vec<&str> = a.get("lost").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
        let (mark, says) = match s(a, "status") {
            "done" if lost.is_empty() => (ic(&icons::CHECK, 14.0, l.t.fin), "It remembered everything".to_owned()),
            "done" => (ic(&icons::X, 14.0, l.t.ask), format!("It remembered {} of {}", n("kept"), n("total"))),
            "running" if now_ms() - at(a) < CUT => (super::at_work(12.0, l), "Asking what it still remembers".to_owned()),
            _ => (
                ic(&icons::X, 14.0, l.t.mut_),
                if s(a, "why").is_empty() { "Not checked".to_owned() } else { format!("Not checked. {}", s(a, "why")) },
            ),
        };
        let mut c = col().key(format!("kept-{i}")).w_full().gap(4.0).child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(mark)
                .child(text(says).font(theme::row()).color(l.t.ink).grow(1.0).min_w(0.0).wrap())
                .child(text(crate::ui::ago(at(a))).font(theme::small()).color(l.t.mut_)),
        );
        if !lost.is_empty() {
            let told = a.get("told") == Some(&Value::Bool(true));
            c = c.child(
                words(
                    "lost",
                    if told { "It forgot these, and was told again:" } else { "It forgot these, and hears them with your next message:" },
                    theme::small(),
                    l.t.mut_,
                )
                .pl(24.0),
            );
            c = c.children(
                lost.iter().map(|x| text((*x).to_owned()).font(theme::row()).color(l.t.ink).wrap().w_full().pl(24.0)).collect::<Vec<_>>(),
            );
        }
        c
    });
    Some(
        col()
            .key("kept")
            .w_full()
            .gap(8.0)
            .child(text("When it was shortened").font(theme::row_b()).color(l.t.ink))
            .children(rows.collect::<Vec<_>>()),
    )
}

impl App {
    pub fn write_note(&mut self, id: &str, p: &'static (&'static str, &'static str, &'static str), now: &str, tx: &mut Tx) {
        let of = id.to_owned();
        let sheet = Sheet::new(p.1, "Save", move |a, v| {
            let args = json!({ "id": of, "section": p.0, "text": s(&v, "text"), "by": "you" });
            a.on(&of).cmd("threads.notesUpdate", args, For::Said(String::new()));
            a.sheet = None;
        });
        self.open_sheet(sheet.with(field("text", "", Kind::Area).hint(p.2).is(now)), tx);
    }

    /// The versions a section had before, to read or bring back.
    fn note_versions(&mut self, id: &str, p: &'static (&'static str, &'static str, &'static str), tx: &mut Tx) {
        let Some(o) = self.open_of(id) else { return };
        let rev = |r: &Value| r.get("rev").and_then(Value::as_i64).unwrap_or(0);
        let now = o.of("threads_notes").find(|r| s(r, "section") == p.0).map_or(0, rev);
        let mut list: Vec<Value> = o.of("threads_revisions").filter(|r| s(r, "section") == p.0 && rev(r) != now).cloned().collect();
        list.sort_by_key(|r| std::cmp::Reverse(rev(r)));
        let mut m = PopupMenu::new();
        if list.is_empty() {
            m = m.item(PopupItem::new("none", "None kept").enabled(false));
        }
        for r in list.iter().take(20) {
            let who = if s(r, "by") == "you" { "You" } else { "Its agent" };
            let when = crate::ui::ago(r.get("at").and_then(Value::as_i64).unwrap_or(0));
            let first: String = super::home::first_line(s(r, "text")).chars().take(48).collect();
            let first = if first.is_empty() { "Empty".to_owned() } else { first };
            m = m.item(PopupItem::new(rev(r).to_string(), format!("{first}   {who}, {when}")));
        }
        let id = id.to_owned();
        tx.popup_menu(m, format!("before-{}", p.0).as_str(), move |a: &mut Self, picked, tx| {
            if let Some(r) = picked.and_then(|x| list.iter().find(|r| rev(r).to_string() == x)) {
                a.write_note(&id, p, s(r, "text"), tx);
            }
        });
    }

    /// Reads the brief a new conversation would start from, to look over before it does.
    pub fn brief(&mut self, id: &str) {
        let of = id.to_owned();
        let then = Then::new(move |a: &mut Self, r| match r {
            Err(e) => a.say(e),
            Ok(b) => {
                let me = of.clone();
                let sheet = Sheet::new("Start it fresh", "Start", move |a, v| {
                    a.on(&me).cmd(
                        "threads.fresh",
                        json!({ "id": me, "brief": s(&v, "brief") }),
                        For::Said("It goes on in a new conversation".to_owned()),
                    );
                    a.sheet = None;
                });
                a.sheet = Some(
                    sheet
                        .note("The same task, files and history. Only the agent's memory starts over, from this. Fix what's wrong or missing.")
                        .with(field("brief", "", Kind::Area).is(s(&b, "text")).must()),
                );
            }
        });
        self.on(id).cmd("threads.freshBrief", json!({ "id": id }), For::Then(then));
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{listed, worn};

    #[test]
    fn one_a_line_reads_as_a_list() {
        assert_eq!(listed("failed", "a\nb"), "- a\n- b");
        assert_eq!(listed("failed", "a"), "a");
        assert_eq!(listed("goal", "a\nb"), "a\nb");
        assert_eq!(listed("open", "- a\n- b"), "- a\n- b");
    }

    #[test]
    fn a_worn_conversation_says_why() {
        assert_eq!(worn(&json!({ "level": "ok", "turns": 90 })), None);
        let (bad, why) = worn(&json!({ "level": "worn", "share": 0.85, "compactions": 3, "repeat": { "sig": "x", "n": 4 } })).unwrap();
        assert!(bad);
        assert_eq!(why, "its memory is 85% full, it was shortened 3 times, the same error came 4 times");
    }
}

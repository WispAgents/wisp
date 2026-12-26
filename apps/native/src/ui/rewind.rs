//! Edit from here (ADR-0256): what goes, whether the files go too, and the line that brings the messages back.

use rune::{El, col, el, row, text};
use serde_json::Value;
use wisp_view::model::s;

use super::{Look, words};
use crate::rewind::{Rewind, loses};
use crate::state::App;
use crate::theme;

/// The files named before the rest are counted.
const NAMED: usize = 5;

fn many(n: u64, one: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") }
}

/// What leaves, and what the agent knows after.
fn leaves(look: &Value) -> String {
    let n = look["messages"].as_u64().unwrap_or(1);
    let agent = s(look, "agent");
    let (what, them) = match n {
        0 | 1 => ("This message leaves the conversation and goes back to the box.".to_owned(), "it"),
        2 => ("This message and the one after it leave the conversation, and this one goes back to the box.".to_owned(), "both"),
        n => (format!("This message and the {} after it leave the conversation, and this one goes back to the box.", n - 1), "them"),
    };
    match s(look, "how") {
        "told" => format!("{what} {agent} starts a new conversation, told the messages that stay."),
        _ => format!("{what} {agent} forgets {them}."),
    }
}

/// What else it does to work under way.
fn besides(look: &Value) -> Vec<String> {
    let mut out = Vec::new();
    if look["running"] == Value::Bool(true) {
        out.push("It’s working now: it stops first.".to_owned());
    }
    let helpers: Vec<&str> = look["helpers"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    if !helpers.is_empty() {
        out.push(format!("Its helpers stop too: {}.", helpers.join(", ")));
    }
    if look["queued"].as_u64().unwrap_or(0) > 0 {
        out.push("What waits to be sent stays, and goes after your next message.".to_owned());
    }
    out
}

fn lost(files: &[String], commits: u64) -> String {
    let n = files.len() as u64;
    let f = if n == 1 {
        "1 file’s changes since then, yours included".to_owned()
    } else {
        format!("{n} files’ changes since then, yours included")
    };
    match (n, commits) {
        (0, c) => format!("Lost: {} made since then", many(c, "commit")),
        (_, 0) => format!("Lost: {f}"),
        (_, c) => format!("Lost: {f}, and {}", many(c, "commit")),
    }
}

fn pick(key: &'static str, files: bool, on: bool, name: &str, says: &str, l: &Look) -> El {
    let ring =
        el().size(16.0, 16.0).radius(8.0).border(if on { 5.0 } else { 1.5 }, if on { l.t.ink } else { l.t.mut_ }).shrink_by(0.0).mt(2.0);
    row()
        .key(key)
        .role("radio")
        .checked(on)
        .label(name.to_owned())
        .focusable(true)
        .w_full()
        .min_h(l.tall(0.0))
        .py(8.0)
        .gap(12.0)
        .items_start()
        .child(ring)
        .child(col().grow(1.0).min_w(0.0).child(text(name.to_owned()).font(theme::row_b()).color(l.t.ink).wrap().w_full()).child(words(
            "says",
            says,
            theme::small(),
            l.t.mut_,
        )))
        .on_press(move |s: &mut App| s.rewind_files(files))
}

pub(super) fn ask(c: El, w: &Rewind, l: &Look) -> El {
    let Some(look) = &w.look else {
        return c.child(words("why", "Looking at what would go", theme::row(), l.t.mut_)).child(super::ask::answers(
            "Edit from here",
            false,
            l,
        ));
    };
    let mut c = c.child(words("why", leaves(look), theme::row(), l.t.mut_));
    if let Some(more) = Some(besides(look)).filter(|x| !x.is_empty()) {
        c = c.child(words("besides", more.join(" "), theme::row(), l.t.ink));
    }
    match loses(look) {
        None => c = c.child(words("stay", format!("The files stay as they are. {}", s(look, "noFiles")), theme::row(), l.t.mut_)),
        Some((files, 0)) if files.is_empty() => {
            c = c.child(words("stay", "No file has changed since.", theme::row(), l.t.mut_));
        }
        Some((files, commits)) => {
            let mut rows = col()
                .key("files")
                .role("radiogroup")
                .label("The files")
                .w_full()
                .child(pick("keep", false, !w.files, "Keep the files as they are", "Only the conversation goes back.", l))
                .child(el().w_full().h(1.0).fill(l.t.line))
                .child(pick(
                    "back",
                    true,
                    w.files,
                    "Put the files back too",
                    "The worktree goes back to how it was before this message.",
                    l,
                ));
            if w.files {
                let named =
                    files.iter().take(NAMED).map(|f| text(f.clone()).key(f.clone()).font(theme::CODE).color(l.t.ink).truncate().w_full());
                let named = col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(4.0)
                    .child(words("lost-what", lost(&files, commits), theme::small_b(), l.t.bad))
                    .children(named)
                    .children(
                        (files.len() > NAMED)
                            .then(|| words("lost-more", format!("and {} more", files.len() - NAMED), theme::small(), l.t.mut_)),
                    );
                // under the choice's words, past its ring
                rows = rows.child(row().key("lost").w_full().gap(12.0).child(el().size(16.0, 16.0).shrink_by(0.0)).child(named));
            }
            c = c.child(rows);
        }
    }
    let yes = match (w.going, w.files) {
        (true, _) => "Going back",
        (_, true) => "Edit and put files back",
        _ => "Edit from here",
    };
    c.child(super::ask::answers(yes, w.files, l))
}

/// Where messages were taken out, until the next one is sent.
pub(super) fn gone(app: &App, id: &str, l: &Look) -> Option<El> {
    let n = app.task(id)?["rewound"].as_u64().filter(|n| *n > 0)?;
    let me = id.to_owned();
    let line = || el().h(1.0).grow(1.0).min_w(8.0).fill(l.t.line);
    Some(
        row()
            .key("taken-out")
            .w_full()
            .mt(20.0)
            .gap(8.0)
            .center_y()
            .child(line())
            .child(text(format!("{} taken out", many(n, "message"))).font(theme::small()).color(l.t.mut_).nowrap())
            .child(
                super::desk::act("bring-back", if n == 1 { "Bring it back" } else { "Bring them back" }, l)
                    .color(l.t.ink)
                    .on_press(move |s: &mut App| s.bring_messages_back(&me)),
            )
            .child(line()),
    )
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{besides, leaves, lost};

    #[test]
    fn it_says_what_leaves_and_what_the_agent_knows_after() {
        let says = |n: u64, how: &str| leaves(&json!({ "messages": n, "agent": "Claude Code", "how": how }));
        assert_eq!(says(1, "native"), "This message leaves the conversation and goes back to the box. Claude Code forgets it.");
        assert!(says(2, "native").ends_with("Claude Code forgets both."));
        assert!(says(4, "native").starts_with("This message and the 3 after it leave"));
        assert!(says(2, "told").ends_with("Claude Code starts a new conversation, told the messages that stay."));
        assert!(says(1, "fresh").ends_with("forgets it."));
    }

    #[test]
    fn it_says_what_is_lost() {
        let f = |n: usize| vec!["a.rs".to_owned(); n];
        assert_eq!(lost(&f(4), 0), "Lost: 4 files’ changes since then, yours included");
        assert_eq!(lost(&f(1), 2), "Lost: 1 file’s changes since then, yours included, and 2 commits");
        assert_eq!(lost(&[], 1), "Lost: 1 commit made since then");
        let more = besides(&json!({ "running": true, "helpers": ["Scout", "Judge"], "queued": 1 }));
        assert_eq!(more[1], "Its helpers stop too: Scout, Judge.");
        assert_eq!(more.len(), 3);
    }
}

//! Settings, Worktrees: each task's own copy of a project, what it holds, and what can go.

use rune::{El, PopupItem, PopupMenu, el, row};
use serde_json::{Value, json};
use wisp_view::model::s;

use super::desk::{act, few, line, part, quiet};
use super::parts::note;
use super::{Look, button, icon_button};
use crate::compose::lower;
use crate::icons;
use crate::state::{App, now_ms};

const AGAIN: [&str; 1] = ["trees"];
/// A folder idle a day or more goes with Clean up, as it does in the browser.
const IDLE: i64 = 86_400_000;

/// 243650560 as "244 MB".
#[must_use]
pub fn size(b: f64) -> String {
    for (at, name) in [(1e9, "GB"), (1e6, "MB"), (1e3, "KB")] {
        if b >= at {
            let x = b / at;
            return if x >= 10.0 { format!("{x:.0} {name}") } else { format!("{x:.1} {name}") };
        }
    }
    format!("{b:.0} B")
}

pub fn bytes(v: &Value, k: &str) -> Option<f64> {
    v.get(k).and_then(Value::as_f64)
}

#[must_use]
pub fn many(n: usize, one: &str, more: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {more}") }
}

fn list<'a>(v: &'a Value, k: &str) -> Vec<&'a Value> {
    v.get(k).and_then(Value::as_array).into_iter().flatten().collect()
}

pub fn view(app: &App, l: &Look) -> Vec<El> {
    if let Some(say) = app.unread("trees") {
        return vec![super::desk::unread(app, "trees", &say, l)];
    }
    let v = app.got("trees");
    let (mut items, mut left) = (list(v, "items"), list(v, "leftovers"));
    items.sort_by_key(|x| std::cmp::Reverse(x.get("usedAt").and_then(Value::as_i64)));
    let by = app.past.views.get("trees").map_or("new", String::as_str);
    if by == "big" {
        items.sort_by(|a, b| bytes(b, "size").unwrap_or(0.0).total_cmp(&bytes(a, "size").unwrap_or(0.0)));
    }
    let every = items.len();
    if by == "own" {
        // work that's nowhere else: not pushed, not merged, not committed
        items.retain(|x| x.get("only").and_then(Value::as_i64).unwrap_or(0) > 0 || s(x, "status") == "dirty");
    }
    left.sort_by(|a, b| bytes(b, "size").unwrap_or(0.0).total_cmp(&bytes(a, "size").unwrap_or(0.0)));
    let mut says = Vec::new();
    if let Some(x) = bytes(v, "size").filter(|x| *x > 0.0) {
        says.push(format!("{} in use", size(x)));
    }
    if let Some(d) = v.get("disk").and_then(|d| bytes(d, "free")) {
        says.push(format!("{} free on this disk", size(d)));
    }
    if v.get("looking") == Some(&Value::Bool(true)) {
        says.push("Still looking".to_owned());
    }
    let mut out = Vec::new();
    let head = v.get("cleaning").filter(|c| c.is_object()).map_or_else(
        || {
            let old = now_ms() - IDLE;
            let ids: Vec<String> = items
                .iter()
                .filter(|x| s(x, "status") == "idle" && x.get("usedAt").and_then(Value::as_i64).is_some_and(|t| t < old))
                .map(|x| s(x, "id").to_owned())
                .collect();
            if ids.is_empty() {
                return el();
            }
            button("clean", &format!("Clean up {}", ids.len()), false, l).on_press(move |s: &mut App| {
                let ids = ids.clone();
                s.sure(
                    &format!("Remove {}?", many(ids.len(), "worktree", "worktrees")),
                    "They hold nothing of their own. Branches stay, and replying to a task brings its folder back.",
                    "Remove",
                    move |s| s.act("worktrees.clean", json!({ "ids": ids }), "Cleaning up", &AGAIN),
                );
            })
        },
        |c| {
            let n = |k: &str| c.get(k).and_then(Value::as_i64).unwrap_or(0);
            row().gap(8.0).center_y().child(note(&format!("Removing {} of {}", n("done") + 1, n("total")), l))
        },
    );
    out.push(row().key("sum").w_full().mt(12.0).min_h(32.0).center_y().child(note(&says.join(", "), l).grow(1.0)).child(head));
    let offers: Vec<El> = app.rows_of("worktrees.offer").map(|(id, o)| offer(id, o, l)).collect();
    if !offers.is_empty() {
        out.push(part("Left by another tool", Vec::new(), offers, l));
    }
    out.extend(["New tasks", "Cleaning up"].iter().filter_map(|g| super::settings::group_of(app, g, l)));
    let none = if every == 0 { "No task has one now." } else { "None holds work that's only here." };
    let ways = [("new", "Newest"), ("big", "Biggest"), ("own", "With work only here")].map(|(a, b)| (a.to_owned(), b.to_owned()));
    let ways = (every > 1).then(|| {
        super::settings::segments("trees-by", &ways, by, l, |s: &mut App, v| {
            s.past.views.insert("trees", v.to_owned());
        })
    });
    let rows = if items.is_empty() { vec![quiet(none, l)] } else { items.into_iter().map(|x| item(x, l)).collect() };
    out.push(part("On disk", ways.into_iter().collect(), few(app, "trees", rows, 8, l), l));
    if !left.is_empty() {
        let n = left.len();
        let rows = left.into_iter().map(|x| leftover(x, l)).collect();
        out.push(part(&format!("No task uses these, {n}"), Vec::new(), few(app, "left", rows, 6, l), l));
    }
    out
}

fn offer(id: &str, o: &Value, l: &Look) -> El {
    let items = list(o, "items");
    let paths: Vec<String> = items.iter().map(|x| s(x, "path").to_owned()).collect();
    let chats = items.iter().filter(|x| x.get("chat") == Some(&Value::Bool(true))).count();
    let mut says = vec![format!("{} from {}", many(items.len(), "worktree", "worktrees"), s(o, "from"))];
    if chats > 0 {
        says.push(many(chats, "chat to go on with", "chats to go on with"));
    }
    let (a, b) = (id.to_owned(), id.to_owned());
    line(
        id,
        None,
        s(o, "name"),
        &says.join(", "),
        vec![
            act("no", "Not now", l).on_press(move |s: &mut App| s.act("worktrees.dismiss", json!({ "project": a }), "", &AGAIN)),
            button("yes", "Make them tasks", false, l).on_press(move |s: &mut App| {
                s.act("worktrees.bringIn", json!({ "project": b, "paths": paths }), "Each is a task now", &AGAIN);
            }),
        ],
        l,
    )
}

fn item(x: &Value, l: &Look) -> El {
    let (id, status) = (s(x, "id").to_owned(), s(x, "status"));
    let only = x.get("only").and_then(Value::as_i64).unwrap_or(0);
    let kept = status == "kept";
    let stands = match status {
        "busy" => "In use".to_owned(),
        "kept" => "Kept".to_owned(),
        "parked" => "Saved for later".to_owned(),
        "pr" => "Its pull request is open".to_owned(),
        "dirty" => many(usize::try_from(only).unwrap_or(0), "uncommitted file", "uncommitted files"),
        "unreadable" => "Can't be read".to_owned(),
        "checking" => "Looking".to_owned(),
        _ => match x.get("cleanAt").and_then(Value::as_i64).map(|t| (t - now_ms()) / IDLE) {
            Some(d) if d < 1 => "Goes at the next cleanup".to_owned(),
            Some(d) => format!("Goes in {}", many(usize::try_from(d).unwrap_or(0), "day", "days")),
            None => "Idle".to_owned(),
        },
    };
    let big = bytes(x, "size").map_or_default(size);
    let title = if s(x, "title").is_empty() { s(x, "project") } else { s(x, "title") };
    let at = format!("tree-{id}");
    let (at2, name) = (at.clone(), title.to_owned());
    let c = if status == "dirty" { l.t.ask } else { l.t.mut_ };
    let to = id.clone();
    let more = icon_button(&at, &icons::MORE, &format!("More for {title}"), l).on_press(move |_: &mut App, tx: &mut rune::Tx| {
        let mut m = PopupMenu::new()
            .item(PopupItem::new("open", "Open the task"))
            .item(PopupItem::new("keep", if kept { "Stop keeping it" } else { "Keep it" }))
            .separator();
        m = m.item(PopupItem::new("rm", "Remove\u{2026}").destructive(true));
        let (id, name) = (id.clone(), name.clone());
        tx.popup_menu(m, at2.as_str(), move |s: &mut App, picked, _| match picked {
            Some("open") => s.go(crate::state::Page::Task(id.clone())),
            Some("keep") => {
                s.act("worktrees.keep", json!({ "id": id, "keep": !kept }), if kept { "It can go again" } else { "It stays" }, &AGAIN);
            }
            Some("rm") => {
                let note = if only > 0 {
                    format!(
                        "Its {} can't be brought back.",
                        many(usize::try_from(only).unwrap_or(0), "uncommitted file", "uncommitted files")
                    )
                } else {
                    "Its branch stays, and replying to the task brings the folder back.".to_owned()
                };
                let id = id.clone();
                s.sure(&format!("Remove the worktree of {name}?"), &note, "Remove", move |s| {
                    s.act("worktrees.clean", json!({ "ids": [id], "force": only > 0 }), "Removing it", &AGAIN);
                });
            }
            _ => {}
        });
    });
    if l.phone {
        return line(&to, None, title, &stands, vec![note(&big, l), more], l);
    }
    line(&to, None, title, s(x, "branch"), vec![note(&stands, l).color(c), row().w(64.0).justify_end().child(note(&big, l)), more], l)
}

/// A folder's name without the number wisp gave it: "web-01a29b88..." was a copy of web.
fn copy_of(name: &str) -> String {
    match name.rsplit_once('-') {
        Some((of, n)) if n.len() >= 16 && n.chars().all(|c| c.is_ascii_hexdigit()) => format!("A copy of {of}"),
        _ => name.to_owned(),
    }
}

fn leftover(x: &Value, l: &Look) -> El {
    let name = s(x, "name").to_owned();
    let title = copy_of(&name);
    let only = x.get("only").and_then(Value::as_u64);
    let says = match only {
        None => "Can't tell what it holds".to_owned(),
        Some(0) => "Holds nothing of its own".to_owned(),
        Some(n) => many(usize::try_from(n).unwrap_or(0), "uncommitted file", "uncommitted files"),
    };
    // several copies of one project: the end of its folder's name tells them apart
    let says = match name.rsplit_once('-') {
        Some((_, n)) if title != name => format!("{}, {}", &n[n.len() - 6..], lower(&says)),
        _ => says,
    };
    let used = super::ago(x.get("usedAt").and_then(Value::as_i64).unwrap_or(0));
    let ask = name.clone();
    let shown = title.clone();
    let off = icon_button("off", &icons::X, &format!("Remove {title}"), l).on_press(move |s: &mut App| {
        let lost = match only {
            Some(0) => String::new(),
            Some(n) => format!(" Its {} go with it.", many(usize::try_from(n).unwrap_or(0), "uncommitted file", "uncommitted files")),
            None => " wisp can't read what's in it.".to_owned(),
        };
        let name = ask.clone();
        s.sure(&format!("Remove {}?", lower(&shown)), &format!("No task uses it, so nothing brings it back.{lost}"), "Remove", move |s| {
            s.act("worktrees.clean", json!({ "leftovers": [name], "force": only != Some(0) }), "Removing it", &AGAIN);
        });
    });
    let big = bytes(x, "size").map_or_default(size);
    line(
        &name,
        None,
        &title,
        &format!("{says}, last used {}", if used == "now" { used } else { format!("{used} ago") }),
        vec![note(&big, l), off],
        l,
    )
}

#[cfg(test)]
mod tests {
    use super::{copy_of, many, size};

    #[test]
    fn sizes_and_counts_read_as_people_say_them() {
        assert_eq!([size(243_650_560.0), size(9_400_000_000.0), size(512.0), size(1500.0)], ["244 MB", "9.4 GB", "512 B", "1.5 KB"]);
        assert_eq!(copy_of("web-01a29b8898557254b0624f309817744e"), "A copy of web");
        assert_eq!(copy_of("web-scout-check-in"), "web-scout-check-in");
        assert_eq!([many(1, "day", "days"), many(3, "day", "days")], ["1 day", "3 days"]);
    }
}

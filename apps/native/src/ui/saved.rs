//! What agents did in a project, kept in its repo: the list, one read whole, and the line that offers to save one.

use rune::{El, col, el, row, text, text_input};
use serde_json::Value;
use wisp_view::model::s;

use super::desk::{act, quiet};
use super::{Look, ago, button, column, header, ic, words};
use crate::icons;
use crate::saved::{Kept, kept};
use crate::state::{App, Page};
use crate::theme;

/// Under a task's last answer: save it in the repo, push what was saved, and where that went.
#[must_use]
pub fn offer(app: &App, id: &str, l: &Look) -> Option<El> {
    let t = app.task(id)?;
    if matches!(s(t, "state"), "running" | "waiting") {
        return None;
    }
    let (a, b) = (id.to_owned(), id.to_owned());
    let (says, does) = match kept(t)? {
        Kept::Offered => {
            ("Save this task in the repo?".to_owned(), act("save-repo", "Save it", l).on_press(move |s: &mut App| s.save_in_repo(&a)))
        }
        Kept::Saved(n) => (
            format!("Saved in .wisp, {}", crate::member::count(n, "file")),
            act("push-repo", "Commit and push it", l).on_press(move |s: &mut App| s.push_saved(&b)),
        ),
        Kept::Pushed(branch, pr, compare) => {
            let says = if branch.is_empty() { "Saved in the repo".to_owned() } else { format!("Saved, and pushed to {branch}") };
            let (name, url) = match (pr, compare) {
                (Some(u), _) => ("Open its pull request", u),
                (_, Some(u)) => ("Open a pull request", u),
                _ => ("", String::new()),
            };
            let go = if name.is_empty() {
                el()
            } else {
                act("saved-pr", name, l).on_press(move |_: &mut App, tx: &mut rune::Tx| {
                    let _ = tx.open_url(&url);
                })
            };
            (says, go)
        }
    };
    Some(
        row()
            .key("saved")
            .w_full()
            .mt(12.0)
            .gap(8.0)
            .center_y()
            .flex_wrap()
            .child(ic(&icons::BRANCH, 14.0, l.t.mut_))
            .child(text(says).font(theme::small()).color(l.t.mut_).nowrap())
            .child(does),
    )
}

/// A project's saved tasks.
#[must_use]
pub fn repo(app: &App, project: &str, l: &Look) -> El {
    let me = project.to_owned();
    let find = row()
        .key("repo-find")
        .w_full()
        .h(32.0)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .radius(theme::round(8.0))
        .fill(l.t.up)
        .mb(12.0)
        .child(ic(&icons::SEARCH, 14.0, l.t.mut_))
        .child(
            text_input(&app.repo_q, theme::row())
                .single_line()
                .key("repo-q")
                .label("Find a saved task")
                .placeholder("Words, or a folder like src/auth/", l.t.mut_)
                .color(l.t.ink)
                .grow(1.0)
                .min_w(0.0)
                .on_edit(|s: &mut App| &mut s.repo_q)
                .on_input_change(move |s: &mut App, _: &mut rune::Tx| s.read_repo(&me)),
        );
    let mut rows = vec![find];
    let list = app.got("repo").as_array().map_or(&[][..], Vec::as_slice);
    if let Some(say) = app.unread("repo") {
        rows.push(super::desk::unread(app, "repo", &say, l));
    } else if list.is_empty() {
        let none = if app.repo_q.text.trim().is_empty() {
            "None saved yet. Save a task from its menu, and everyone who has the repo can read what was asked and what happened."
        } else {
            "None by those words"
        };
        rows.push(quiet(none, l));
    }
    rows.extend(list.iter().take(300).map(|t| one(app, project, t, l)));
    let sub = "What agents did here, from everyone who worked on it. It's kept in the repo, in .wisp.";
    super::lists::page("repo", &format!("{project}, over time"), sub, rows, l)
}

fn one(app: &App, project: &str, t: &Value, l: &Look) -> El {
    let (p, id) = (project.to_owned(), s(t, "id").to_owned());
    let n = |k: &str| t.get(k).and_then(Value::as_u64).and_then(|x| usize::try_from(x).ok()).unwrap_or(0);
    let mut says = vec![app.named(s(t, "agent"), "").0, s(t, "by").to_owned()];
    if n("files") > 0 {
        says.push(crate::member::count(n("files"), "file"));
    }
    if n("commits") > 0 {
        says.push(crate::member::count(n("commits"), "commit"));
    }
    says.extend(s(t, "pr").rsplit_once("/pull/").map(|x| format!("pull request #{}", x.1)));
    let says: Vec<String> = says.into_iter().filter(|x| !x.is_empty()).collect();
    row()
        .key(format!("saved-{id}"))
        .role("button")
        .label(s(t, "title").to_owned())
        .focusable(true)
        .px(12.0)
        .py(8.0)
        .mx(-12.0)
        .gap(12.0)
        .center_y()
        .radius(theme::round(8.0))
        .my(1.0)
        .hover_fill(l.t.up)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(text(s(t, "title").to_owned()).font(theme::row_b()).color(l.t.ink).truncate())
                .child(text(says.join(", ")).font(theme::row()).color(l.t.mut_).truncate()),
        )
        .child(text(ago(t.get("createdAt").and_then(Value::as_i64).unwrap_or(0))).font(theme::small()).color(l.t.mut_).nowrap())
        .on_press(move |s: &mut App| s.open_saved(&p, &id))
}

/// One saved task: what was asked and what happened, and going on from there.
#[must_use]
pub fn report(app: &App, project: &str, id: &str, l: &Look) -> El {
    let (a, b, me) = (project.to_owned(), project.to_owned(), id.to_owned());
    let back = act("repo-back", "All of them", l).ml(-8.0).on_press(move |s: &mut App| s.go(Page::Repo(a.clone())));
    let mut c = col().w_full().pt(6.0).child(back.self_start());
    if let Some(say) = app.unread("report") {
        c = c.child(super::desk::unread(app, "report", &say, l).mt(16.0));
    } else {
        let v = app.got("report");
        let t = v.get("task").unwrap_or(&Value::Null);
        let by =
            [app.named(s(t, "agent"), "").0, s(t, "by").to_owned()].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ");
        c = c
            .child(words("line", s(t, "title").to_owned(), theme::title(), l.t.ink).mt(8.0))
            .child(words("by", by, theme::body(), l.t.mut_).mt(4.0));
        if !s(v, "prompt").is_empty() {
            c = c.child(text("What was asked").font(theme::small_b()).color(l.t.mut_).mt(24.0).mb(6.0));
            c = c.child(words("asked", s(v, "prompt").to_owned(), theme::body(), l.t.ink).selectable(true));
        }
        c = c.child(text("What happened").font(theme::small_b()).color(l.t.mut_).mt(24.0).mb(2.0));
        c = c.child(if s(v, "report").trim().is_empty() {
            quiet("No report was saved with it.", l)
        } else {
            super::task::prose("report", s(v, "report"), false, l)
        });
        let mut foot =
            row().mt(24.0).gap(8.0).child(button("resume", "Go on from here", true, l).on_press(move |s: &mut App| s.go_on_from(&b)));
        if app.task(&me).is_some() {
            foot = foot.child(button("own", "Open the task", false, l).on_press(move |s: &mut App| s.go(Page::Task(me.clone()))));
        }
        c = c.child(foot);
    }
    col().w_full().h_full().child(header(None, None, Vec::new(), l)).child(column("report", c, l))
}

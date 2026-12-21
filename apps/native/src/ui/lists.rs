//! The places you go looking for something: Crew, For later, Settled.

use rune::{El, col, el, row, text};
use serde_json::Value;
use wisp_view::model::s;
use wisp_view::sections::Section;

use super::home::{first_line, line};
use super::{Look, column, header, words};
use crate::state::App;
use crate::theme;

/// How many settled tasks one page holds.
const SETTLED: usize = 200;

fn page(key: &str, title: &str, sub: String, rows: Vec<El>, l: &Look) -> El {
    let c = col()
        .w_full()
        .child(words("line", title, theme::TITLE, l.t.ink))
        .child(words("sub", sub, theme::BODY, l.t.mut_).mt(4.0).mb(18.0))
        .children(rows);
    col().w_full().h_full().child(header(None, None, Vec::new(), l)).child(column(key, c, l))
}

fn tasks(app: &App, sec: Section, max: usize, l: &Look) -> Vec<El> {
    app.list(sec)
        .iter()
        .take(max)
        .filter_map(|id| app.task(id).map(|t| line(id, t, s(t, "title"), &first_line(s(t, "preview")), l)))
        .collect()
}

pub fn later(app: &App, l: &Look) -> El {
    let rows = tasks(app, Section::Later, usize::MAX, l);
    let sub = if rows.is_empty() { "Nothing saved for later." } else { "Out of the way until you want them." };
    page("later", "For later", sub.to_owned(), rows, l)
}

pub fn settled(app: &App, l: &Look) -> El {
    let n = app.list(Section::Done).len();
    let sub = match n {
        0 => "Nothing settled yet.".to_owned(),
        n if n > SETTLED => format!("The latest {SETTLED} of {n}."),
        n => format!("{n} in all."),
    };
    page("settled", "Settled", sub, tasks(app, Section::Done, SETTLED, l), l)
}

pub fn crew(app: &App, l: &Look) -> El {
    let rows: Vec<El> = app.crew.iter().map(|m| member(m, l)).collect();
    let sub = if rows.is_empty() { "No one yet." } else { "Agents with a name, a job and a memory." };
    page("crew", "Crew", sub.to_owned(), rows, l)
}

fn member(m: &Value, l: &Look) -> El {
    let name = if s(m, "name").is_empty() { s(m, "handle") } else { s(m, "name") };
    let first = name.chars().next().unwrap_or('?').to_uppercase().to_string();
    row()
        .key(format!("m-{}", s(m, "id")))
        .w_full()
        .py(11.0)
        .gap(13.0)
        .center_y()
        .child(el().size(34.0, 34.0).radius(17.0).center().fill(l.t.up).child(text(first).font(theme::ROW_B).color(l.t.ink)))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(text(name.to_owned()).font(theme::ROW_B).color(l.t.ink).truncate())
                .child(text(first_line(s(m, "brief"))).font(theme::ROW).color(l.t.mut_).truncate()),
        )
}

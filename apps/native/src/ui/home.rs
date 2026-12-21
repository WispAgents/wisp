//! Home says in a sentence what needs you, lets you answer there, then what is working and what finished.

use rune::{El, col, el, row, text};
use serde_json::Value;
use wisp_view::model::s;
use wisp_view::sections::Section;

use super::{Look, column, dot, header, plus_minus, prompt, when, words};
use crate::state::{App, Page};
use crate::theme;

/// How many finished tasks Home lists: the newest. The sidebar has them all.
const FINISHED: usize = 12;

fn number(n: usize) -> String {
    const W: [&str; 10] = ["No", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine"];
    W.get(n).map_or_else(|| n.to_string(), |w| (*w).to_owned())
}

/// The sentence at the top.
pub fn sentence(asking: usize, working: usize) -> String {
    match (asking, working) {
        (1, _) => "One task needs you".to_owned(),
        (n, _) if n > 1 => format!("{} tasks need you", number(n)),
        (_, w) if w > 0 => "Nothing needs you".to_owned(),
        _ => "All quiet".to_owned(),
    }
}

pub fn view(app: &App, l: &Look) -> El {
    let of = |sec: Section| app.list(sec).iter().filter_map(|id| Some((id, app.task(id)?))).collect::<Vec<_>>();
    let (done, ask): (Vec<_>, Vec<_>) = of(Section::NeedsYou).into_iter().partition(|(_, t)| s(t, "state") == "review");
    let work = of(Section::Working);
    let mut c = col().w_full();
    if app.loaded {
        c = c.child(words("line", sentence(ask.len(), work.len()), theme::TITLE, l.t.ink));
        let sub: Vec<String> =
            [(work.len(), "working"), (done.len(), "finished")].iter().filter(|x| x.0 > 0).map(|(n, w)| format!("{n} {w}")).collect();
        if !sub.is_empty() {
            c = c.child(words("sub", sub.join(", "), theme::BODY, l.t.mut_).mt(4.0));
        }
    } else {
        c = c.child(words("line", "Connecting to wisp", theme::TITLE, l.t.ink));
        c = c.child(words("sub", crate::state::url(), theme::BODY, l.t.mut_).mt(4.0));
    }
    if !ask.is_empty() {
        let mut list = col().key("asks").w_full().mt(26.0);
        for (id, t) in ask {
            list = list.child(question(app, id, t, l));
        }
        c = c.child(list);
    }
    if !work.is_empty() {
        c = c.child(section("Working", work.iter().map(|(id, t)| line(id, t, s(t, "title"), &doing(t), l)).collect(), l));
    }
    if !done.is_empty() {
        let rows = done.iter().take(FINISHED).map(|(id, t)| line(id, t, s(t, "title"), &first_line(s(t, "preview")), l)).collect();
        c = c.child(section("Finished", rows, l));
    }
    col().w_full().h_full().child(header(None, None, Vec::new(), l)).child(column("home", c, l)).child(prompt::view(app, None, Vec::new(), l))
}

fn section(title: &str, rows: Vec<El>, l: &Look) -> El {
    col().key(title.to_owned()).w_full().mt(30.0).child(text(title.to_owned()).font(theme::SMALL_B).color(l.t.mut_).mb(4.0)).children(rows)
}

/// What a working task is doing now, or how it was started.
fn doing(t: &Value) -> String {
    let live = first_line(s(t, "live"));
    if live.is_empty() { "Starting".to_owned() } else { live }
}

pub fn first_line(x: &str) -> String {
    x.lines()
        .map(|l| l.trim_start_matches(['#', '>', '*', '-', ' ']).trim())
        .find(|l| !l.is_empty())
        .unwrap_or_default()
        .replace("**", "")
        .replace('`', "")
}

/// One task as a line: what it is, and one line under it.
pub fn line(id: &str, t: &Value, title: &str, under: &str, l: &Look) -> El {
    let go = id.to_owned();
    let mut words = col().grow(1.0).min_w(0.0).child(text(title.to_owned()).font(theme::ROW_B).color(l.t.ink).truncate());
    if !under.is_empty() {
        words = words.child(text(under.to_owned()).font(theme::ROW).color(l.t.mut_).truncate());
    }
    let mut r = row()
        .key(format!("line-{id}"))
        .role("button")
        .label(title.to_owned())
        .focusable(true)
        .px(12.0)
        .py(9.0)
        .mx(-12.0)
        .gap(13.0)
        .center_y()
        .radius(10.0)
        .hover_fill(l.t.up)
        .child(dot(t, l))
        .child(words);
    if let Some(p) = plus_minus(t, l).filter(|_| !l.phone) {
        r = r.child(p);
    }
    r.child(when(t, l)).on_press(move |s: &mut App| s.go(Page::Task(go.clone())))
}

/// A task that stopped to ask: its question first, big enough to read, and its answers right there.
fn question(app: &App, id: &str, t: &Value, l: &Look) -> El {
    let ask = t.pointer("/ext/wisp.runtime/ask").filter(|a| !a.is_null());
    let q = ask.map_or_else(|| s(t, "question"), |a| s(a, "question"));
    let said = if !q.is_empty() {
        q.to_owned()
    } else if s(t, "state") == "error" {
        let why = first_line(s(t, "preview"));
        if why.is_empty() { "It stopped with an error.".to_owned() } else { why }
    } else {
        first_line(s(t, "preview"))
    };
    let go = id.to_owned();
    let head = col()
        .key("open")
        .role("button")
        .label(said.clone())
        .focusable(true)
        .w_full()
        .gap(5.0)
        .child(text(said).font(theme::STRONG).color(l.t.ink).wrap().max_lines(4).w_full())
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(dot(t, l))
                .child(text(s(t, "title").to_owned()).font(theme::SMALL).color(l.t.mut_).truncate())
                .child(when(t, l)),
        )
        .on_press(move |s: &mut App| s.go(Page::Task(go.clone())));
    let mut card = col().key(format!("ask-{id}")).w_full().py(16.0).gap(12.0).child(head);
    if let Some(a) = ask {
        let options: Vec<String> = super::task::options_of(a);
        if !options.is_empty() {
            card = card.child(super::task::answers(app, id, Some(s(a, "id")), &options, l));
        }
    }
    col().key(format!("asked-{id}")).w_full().child(el().w_full().h(1.0).fill(l.t.line)).child(card)
}

pub fn new_task(app: &App, l: &Look) -> El {
    let c = col()
        .w_full()
        .child(words("line", "What should get done?", theme::TITLE, l.t.ink))
        .child(words("sub", "Say it in your own words. You can leave; it carries on.", theme::BODY, l.t.mut_).mt(4.0));
    col().w_full().h_full().child(header(None, None, Vec::new(), l)).child(column("new", c, l)).child(prompt::view(app, None, Vec::new(), l))
}

#[cfg(test)]
mod tests {
    use super::{first_line, sentence};

    #[test]
    fn home_says_it_in_a_sentence() {
        assert_eq!(sentence(3, 2), "Three tasks need you");
        assert_eq!(sentence(1, 0), "One task needs you");
        assert_eq!(sentence(0, 2), "Nothing needs you");
        assert_eq!(sentence(0, 0), "All quiet");
        assert_eq!(sentence(14, 0), "14 tasks need you");
    }

    #[test]
    fn a_preview_line_is_words_not_markdown() {
        assert_eq!(first_line("\n## **Fixed** the `retry`\nmore"), "Fixed the retry");
    }
}

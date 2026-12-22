//! The blocks of an answer that hold more than words: a small app or a video in a card, what was refused and may be
//! allowed, places, and the branches of a repo.

use std::collections::BTreeMap;

use rune::{El, col, el, row, text};
use serde_json::{Value, json};
use wisp_view::model::s;

use super::{Look, button, ic, icon_button, reads as words};
use crate::icons;
use crate::link::For;
use crate::state::{App, Turn};
use crate::theme;

fn all<'a>(b: &'a Value, k: &str) -> impl Iterator<Item = &'a Value> {
    b.get(k).and_then(Value::as_array).into_iter().flatten()
}

/// The card an answer's app or video runs in.
pub fn mini(app: &App, l: &Look) -> El {
    let Some(m) = &app.mini else { return el() };
    let mut head = row().w_full().h(52.0).pl(20.0).pr(10.0).gap(4.0).center_y().shrink_by(0.0);
    head = head.child(text(m.title.clone()).font(theme::HEAD).color(l.t.ink).truncate().grow(1.0).min_w(0.0));
    if !m.key.is_empty() {
        head = head.child(icon_button("mini-again", &icons::AGAIN, "Start over", l).help("Start over").on_press(App::restart_mini));
    }
    head = head.child(icon_button("mini-close", &icons::X, "Close", l).on_press(App::end_mini));
    let page = if let Some(w) = &m.web {
        el().key("mini-page").grow(1.0).min_h(0.0).w_full().mb(14.0).native_view(&w.slot).on_layout(|s: &mut App, _: [f32; 4]| {
            if let Some(w) = &s.waker {
                w();
            }
        })
    } else {
        let say = if m.wrong.is_empty() { "This can't run inside the window on this computer." } else { &m.wrong };
        col().grow(1.0).w_full().center().px(30.0).child(text(say.to_owned()).font(theme::BODY).color(l.t.mut_).wrap())
    };
    let mut c = col()
        .key("mini")
        .role("dialog")
        .label(m.title.clone())
        .w((l.width - 32.0).min(860.0))
        .h((l.height - 80.0).min(660.0))
        .radius(14.0)
        .clip_rounded(14.0)
        .fill(l.t.bg)
        .border(1.0, l.t.line)
        .shadow(16.0, 60.0, l.t.shade)
        .hit()
        .child(head)
        .child(el().w_full().h(1.0).fill(l.t.line))
        .child(page);
    if !m.offer.is_empty() {
        c = c.child(el().w_full().h(1.0).fill(l.t.line)).child(
            col()
                .w_full()
                .px(20.0)
                .py(14.0)
                .gap(12.0)
                .shrink_by(0.0)
                .child(text("It offers to send").font(theme::SMALL_B).color(l.t.mut_))
                .child(text(m.offer.clone()).font(theme::ROW).color(l.t.ink).wrap().w_full().max_lines(5))
                .child(
                    row()
                        .gap(8.0)
                        .child(button("offer-send", "Send it", true, l).on_press(|s: &mut App, tx: &mut rune::Tx| s.take_offer(true, tx)))
                        .child(
                            button("offer-edit", "Change it first", false, l)
                                .on_press(|s: &mut App, tx: &mut rune::Tx| s.take_offer(false, tx)),
                        )
                        .child(super::desk::act("offer-no", "No thanks", l).on_press(|s: &mut App| {
                            if let Some(m) = &mut s.mini {
                                m.offer.clear();
                            }
                        })),
                ),
        );
    }
    el().key("mini-over")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .center()
        .child(
            el().key("mini-veil")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .fill(rune::Color::BLACK.alpha(0.3))
                .cursor(rune::Cursor::Default)
                .on_press(App::end_mini),
        )
        .child(c)
}

/// What the agent wasn't let do. Allowed, those run and the task goes on; it was in Full auto already, or you ruled on
/// it: only said.
pub fn refused(id: &str, turn: &Turn, list: &[Value], last: bool, l: &Look) -> El {
    let mut c = col().key("refused").w_full().mt(18.0).gap(8.0).child(words("title", "It wasn't allowed to", theme::ROW_B, l.t.ink));
    for (n, x) in list.iter().enumerate() {
        let why = s(x, "why");
        let mut one = col().key(format!("no{n}")).w_full().gap(2.0).child(
            text(if s(x, "detail").is_empty() { s(x, "tool") } else { s(x, "detail") }.to_owned())
                .font(theme::CODE)
                .color(l.t.ink)
                .wrap_anywhere()
                .w_full()
                .selectable(true),
        );
        if !why.is_empty() {
            one = one.child(text(why.to_owned()).font(theme::SMALL).color(l.t.mut_).wrap().w_full());
        }
        c = c.child(one);
    }
    if !last || turn.ends.blocked.is_empty() {
        return c;
    }
    let rule = |allow: bool| {
        let (task, turn) = (id.to_owned(), turn.id.clone());
        move |s: &mut App| {
            let a = json!({ "id": task, "turnId": turn, "allow": allow });
            let say = if allow { "It carries on, with those allowed" } else { "" };
            s.on(&task).cmd("runtime.approveBlocked", a, For::Said(say.to_owned()));
        }
    };
    c.child(
        row()
            .gap(8.0)
            .mt(4.0)
            .center_y()
            .child(button("allow-them", "Allow and carry on", true, l).on_press(rule(true)))
            .child(button("refuse-them", "Don't", false, l).on_press(rule(false))),
    )
}

/// An address as a search takes it.
fn encoded(t: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    for b in t.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~,".contains(&b) {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// A place as a map finds it: where it is, else its address, else its name.
fn asked(p: &Value) -> String {
    let n = |k: &str| p.get(k).and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|t| t.trim().parse().ok())));
    if let (Some(a), Some(b)) = (n("lat"), n("lng").or_else(|| n("lon"))) {
        return format!("{a},{b}");
    }
    [s(p, "address"), s(p, "query"), s(p, "name")].into_iter().find(|t| !t.is_empty()).unwrap_or_default().to_owned()
}

/// The way through them in order; none under two places.
fn way(places: &[String]) -> Option<String> {
    let l = &places[..places.len().min(11)];
    let (first, last) = (l.first()?, l.last().filter(|_| l.len() > 1)?);
    let mid = l[1..l.len() - 1].join("|");
    let mid = if mid.is_empty() { mid } else { format!("&waypoints={}", encoded(&mid)) };
    Some(format!("https://www.google.com/maps/dir/?api=1&origin={}&destination={}{mid}", encoded(first), encoded(last)))
}

/// Places, each a press away from the map.
pub fn places(b: &Value, c: El, l: &Look) -> El {
    let one = std::slice::from_ref(b);
    let list: Vec<&Value> = if b.get("places").is_some() { all(b, "places").collect() } else { one.iter().collect() };
    let at: Vec<String> = list.iter().map(|p| asked(p)).filter(|q| !q.is_empty()).collect();
    let mut c = c;
    for (n, p) in list.iter().enumerate() {
        let q = asked(p);
        if q.is_empty() {
            continue;
        }
        let name = [s(p, "name"), s(p, "address")].into_iter().find(|t| !t.is_empty()).unwrap_or(&q).to_owned();
        let under: Vec<&str> = [s(p, "address"), s(p, "note")].into_iter().filter(|t| !t.is_empty() && *t != name).collect();
        let url = format!("https://www.google.com/maps/search/?api=1&query={}", encoded(&q));
        let mut names = col().grow(1.0).min_w(0.0).child(text(name.clone()).font(theme::ROW_B).color(l.t.ink).truncate());
        if !under.is_empty() {
            names = names.child(text(under.join(", ")).font(theme::SMALL).color(l.t.mut_).truncate());
        }
        c = c.child(
            row()
                .key(format!("place{n}"))
                .role("link")
                .label(format!("{name} on the map"))
                .focusable(true)
                .w_full()
                .min_h(44.0)
                .px(12.0)
                .mx(-12.0)
                .py(5.0)
                .gap(12.0)
                .center_y()
                .radius(10.0)
                .hover_fill(l.t.up)
                .child(ic(&icons::PLACE, 16.0, l.t.mut_))
                .child(names)
                .child(ic(&icons::OPEN, 14.0, l.t.mut_))
                .on_press(move |s: &mut App| s.visit = Some(url.clone())),
        );
    }
    if let Some(url) = way(&at).filter(|_| b.get("route") == Some(&Value::Bool(true))) {
        c = c.child(
            row().mt(4.0).child(button("route", "The way through them", false, l).on_press(move |s: &mut App| s.visit = Some(url.clone()))),
        );
    }
    c
}

/// Where each commit sits: its lane, and the rows its branch runs through. The first lane is what's merged into.
#[derive(Debug, PartialEq, Eq)]
struct Lanes {
    names: Vec<String>,
    lane: Vec<usize>,
    /// first and last row of each lane
    runs: BTreeMap<usize, (usize, usize)>,
}

fn lanes(b: &Value) -> Lanes {
    let into = [s(b, "into"), s(b, "base")].into_iter().find(|x| !x.is_empty()).unwrap_or_default();
    let commits: Vec<&str> = all(b, "commits").map(|c| s(c, "branch")).collect();
    let mut names: Vec<String> = if into.is_empty() { Vec::new() } else { vec![into.to_owned()] };
    let (mut lane, mut runs) = (Vec::new(), BTreeMap::new());
    for (i, c) in commits.iter().enumerate() {
        let c = if c.is_empty() { names.first().cloned().unwrap_or_default() } else { (*c).to_owned() };
        let at = names.iter().position(|n| *n == c).unwrap_or_else(|| {
            names.push(c);
            names.len() - 1
        });
        lane.push(at);
        runs.entry(at).and_modify(|r: &mut (usize, usize)| r.1 = i).or_insert((i, i));
    }
    Lanes { names, lane, runs }
}

/// The branches side by side, newest first: a dot a commit, and where each branch left the first.
pub fn graph(b: &Value, c: El, l: &Look) -> El {
    const H: f32 = 34.0;
    const X: f32 = 18.0;
    let g = lanes(b);
    let commits: Vec<&Value> = all(b, "commits").collect();
    if commits.is_empty() {
        return c;
    }
    let tones = [l.t.mut_, l.t.run, l.t.fin, l.t.ask, l.t.bad];
    #[allow(clippy::cast_precision_loss)] // a few lanes and rows
    let n = |i: usize| i as f32;
    let wide = X * n(g.names.len());
    let line = |x: f32, y: f32, w: f32, h: f32, tone: rune::Color| el().absolute(x, y).w(w).h(h).fill(tone);
    let rows = commits.iter().enumerate().map(|(i, x)| {
        let me = g.lane[i];
        let mut art = el().w(wide).h(H).shrink_by(0.0);
        for (lane, (from, to)) in &g.runs {
            let tone = tones[lane % tones.len()].alpha(0.55);
            let x = X * n(*lane) + 7.2;
            // the first branch goes on past the last commit shown; another ends where it left it
            let below = i < *to || (*lane == 0 && i >= *from) || (*lane > 0 && i == *to && i + 1 < commits.len());
            if i > *from && (i <= *to || *lane == 0) {
                art = art.child(line(x, 0.0, 1.6, H / 2.0, tone));
            }
            if i >= *from && below {
                art = art.child(line(x, H / 2.0, 1.6, H / 2.0, tone));
            }
            if *lane > 0 && i == *to && i + 1 < commits.len() {
                art = art.child(line(7.2, H - 1.6, x - 7.2 + 1.6, 1.6, tone));
            }
        }
        let bad = x.get("conflict") == Some(&Value::Bool(true));
        let dot = if bad { l.t.bad } else { tones[me % tones.len()] };
        art = art.child(el().absolute(X * n(me) + 3.5, H / 2.0 - 4.5).size(9.0, 9.0).radius(4.5).fill(dot));
        let first = g.runs.get(&me).is_some_and(|r| r.0 == i);
        let mut r = row().key(format!("g{i}")).w_full().h(H).gap(10.0).center_y().child(art);
        if first && !g.names[me].is_empty() {
            r = r.child(text(g.names[me].clone()).font(theme::SMALL_B).color(l.t.ink).nowrap().shrink_by(0.0));
        }
        r = r
            .child(text(s(x, "hash").chars().take(7).collect::<String>()).font(theme::CODE).color(l.t.mut_).nowrap().shrink_by(0.0))
            .child(text(s(x, "message").to_owned()).font(theme::ROW).color(l.t.ink).truncate().grow(1.0).min_w(0.0));
        if bad {
            r = r.child(text("Conflict").font(theme::SMALL).color(l.t.bad).nowrap());
        }
        let end = if s(x, "note").is_empty() { s(x, "when") } else { s(x, "note") };
        if end.is_empty() || l.phone { r } else { r.child(text(end.to_owned()).font(theme::SMALL).color(l.t.mut_).nowrap()) }
    });
    let head = g.names.get(1).cloned().unwrap_or_default();
    let into = g.names.first().cloned().unwrap_or_default();
    let state = match s(b, "merge") {
        "conflict" => format!("{head} conflicts with {into}"),
        "ready" => format!("{head} merges into {into} cleanly"),
        "merged" => format!("{head} is in {into}"),
        "blocked" => format!("{head} can't go into {into} yet"),
        "pending" => format!("{head} is waiting to go into {into}"),
        _ => String::new(),
    };
    let tone = if s(b, "merge") == "conflict" { l.t.bad } else { l.t.mut_ };
    let say = (!state.is_empty() && !head.is_empty()).then(|| words("merge", state, theme::ROW, tone));
    let sum = Some(s(b, "summary")).filter(|x| !x.is_empty()).map(|x| words("sum", x, theme::ROW, l.t.mut_));
    let c = c.children(say).children(sum).child(col().key("graph").w_full().children(rows));
    c.children(all(b, "conflicts").enumerate().map(|(i, x)| clash(i, x, l)))
}

/// A file two branches changed: what each says, and how it was settled.
fn clash(i: usize, x: &Value, l: &Look) -> El {
    let open = s(x, "file").to_owned();
    let file = text(open.clone()).key("where").role("link").focusable(true).font(theme::CODE).color(l.t.ink).truncate();
    let mut c = col().key(format!("clash{i}")).w_full().mt(8.0).gap(6.0).child(file.on_press(move |s: &mut App| s.show_file(&open)));
    if !s(x, "detail").is_empty() {
        c = c.child(words("d", s(x, "detail"), theme::SMALL, l.t.mut_));
    }
    for (k, name, other) in [("ours", "oursLabel", "Theirs"), ("theirs", "theirsLabel", "Yours")] {
        if s(x, k).is_empty() {
            continue;
        }
        let label = if s(x, name).is_empty() { if other == "Theirs" { "Yours" } else { "Theirs" } } else { s(x, name) };
        let code = text(s(x, k).to_owned()).font(theme::CODE).color(l.t.ink).wrap_anywhere().w_full().selectable(true);
        let side = col().key(k).w_full().px(12.0).py(9.0).gap(4.0).radius(10.0).fill(l.t.up);
        c = c.child(side.child(text(label.to_owned()).font(theme::SMALL_B).color(l.t.mut_)).child(code));
    }
    if !s(x, "resolution").is_empty() {
        c = c.child(words("r", s(x, "resolution"), theme::ROW, l.t.ink));
    }
    c
}

/// A test run: how it went, and each failure with where it is.
pub fn tests(b: &Value, c: El, l: &Look) -> El {
    let n = |k: &str| b.get(k).and_then(Value::as_i64).unwrap_or(0);
    let (fail, skip) = (n("failed"), n("skipped"));
    let mut said = format!("{} passed", n("passed"));
    if fail > 0 {
        said = format!("{said}, {fail} failed");
    }
    if skip > 0 {
        said = format!("{said}, {skip} skipped");
    }
    let top = row()
        .w_full()
        .gap(10.0)
        .center_y()
        .child(ic(if fail > 0 { &icons::X } else { &icons::CHECK }, 15.0, if fail > 0 { l.t.bad } else { l.t.fin }))
        .child(text(said).font(theme::ROW).color(l.t.ink).nowrap().shrink_by(0.0))
        .child(text(s(b, "command").to_owned()).font(theme::CODE).color(l.t.mut_).truncate().shrink().min_w(0.0));
    let failures = all(b, "failures").enumerate().map(|(i, x)| {
        let file = s(x, "file").to_owned();
        let mut one = col().key(format!("fail{i}")).w_full().pl(25.0).py(4.0).gap(2.0);
        one = one.child(text(s(x, "name").to_owned()).font(theme::ROW_B).color(l.t.ink).wrap().w_full());
        if !s(x, "message").is_empty() {
            one = one.child(text(s(x, "message").to_owned()).font(theme::CODE).color(l.t.mut_).wrap_anywhere().w_full().selectable(true));
        }
        if !file.is_empty() {
            let open = file.split(':').next().unwrap_or(&file).to_owned();
            one = one.child(
                text(file.clone())
                    .key("where")
                    .role("link")
                    .focusable(true)
                    .font(theme::CODE)
                    .color(l.t.run)
                    .truncate()
                    .on_press(move |s: &mut App| s.show_file(&open)),
            );
        }
        one
    });
    c.child(top).children(failures)
}

#[cfg(test)]
mod tests_of {
    use super::{asked, lanes, way};
    use serde_json::json;

    #[test]
    fn a_place_is_found_by_the_best_it_says() {
        assert_eq!(asked(&json!({ "name": "Cafe", "address": "66 Mint St" })), "66 Mint St");
        assert_eq!(asked(&json!({ "name": "Cafe", "lat": 1.5, "lng": "2" })), "1.5,2");
        assert_eq!(way(&["a b".to_owned()]), None);
        let w = way(&["a b".to_owned(), "c".to_owned(), "d&e".to_owned()]).unwrap_or_default();
        assert!(w.ends_with("origin=a%20b&destination=d%26e&waypoints=c"), "{w}");
    }

    #[test]
    fn the_branch_merged_into_comes_first() {
        let b = json!({ "into": "main", "commits": [{ "branch": "feat" }, { "branch": "feat" }, { "branch": "main" }, {}] });
        let g = lanes(&b);
        assert_eq!((g.names.as_slice(), g.lane.as_slice()), (["main".to_owned(), "feat".to_owned()].as_slice(), [1, 1, 0, 0].as_slice()));
        assert_eq!(g.runs[&1], (0, 1));
    }
}

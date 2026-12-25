//! A member beside their page: who they are, what they know, what starts them; their face to make over, what they
//! propose to learn, and how everyone did.

use rune::{El, Tx, col, el, row, text};
use serde_json::Value;
use wisp_view::model::s;

use super::crew::face;
use super::desk::{act, card, quiet};
use super::{Look, button, ic, icon_button, words};
use crate::crew::starts;
use crate::icons;
use crate::member::{count, wake_said, wakes};
use crate::spirit;
use crate::state::App;
use crate::theme;

type Press = fn(&mut App, &str, &mut Tx);

fn all<'a>(m: &'a Value, k: &str) -> &'a [Value] {
    m.get(k).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// A part of the panel: its name, what adds to it, and what's in it.
fn part(id: &str, title: &str, add: Option<(&'static str, &str, Press)>, rows: Vec<El>, l: &Look) -> El {
    let mut top = row().w_full().h(28.0).center_y().child(text(title.to_owned()).font(theme::small_b()).color(l.t.mut_).grow(1.0));
    if let Some((key, name, does)) = add {
        let of = id.to_owned();
        top = top.child(act(key, name, l).mr(-8.0).on_press(move |s: &mut App, tx: &mut Tx| does(s, &of, tx)));
    }
    col().key(title.to_owned()).w_full().mt(16.0).child(top).children(rows)
}

fn say(x: &str, none: &str, l: &Look) -> El {
    let (say, c) = if x.trim().is_empty() { (none, l.t.mut_) } else { (x.trim(), l.t.ink) };
    text(say.to_owned()).key("say").font(theme::row()).color(c).wrap().w_full().selectable(true)
}

/// One of a list of theirs, with the cross that takes it away while the pointer is on it.
fn held(id: &str, what: &'static str, i: usize, title: String, under: &str, l: &Look) -> El {
    let of = id.to_owned();
    let label = format!("Take {title} away");
    row()
        .key(format!("{what}-{i}"))
        .hover_group()
        .w_full()
        .min_h(32.0)
        .gap(8.0)
        .center_y()
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(text(title).font(theme::row()).color(l.t.ink).truncate())
                .children((!under.is_empty()).then(|| text(under.to_owned()).font(theme::small()).color(l.t.mut_).truncate())),
        )
        .child(
            el().group_opacity(if l.finger { 1.0 } else { 0.0 }, 1.0).child(
                icon_button(&format!("{what}-x-{i}"), &icons::X, &label, l)
                    .help("Take away")
                    .on_press(move |s: &mut App| s.drop_from(&of, what, i)),
            ),
        )
}

pub fn about(app: &App, m: &Value, w: f32, l: &Look) -> El {
    let id = s(m, "id").to_owned();
    let (of, share) = (id.clone(), id.clone());
    let bar = row()
        .w_full()
        .h(52.0)
        .pl(20.0)
        .pr(12.0)
        .pt(8.0)
        .center_y()
        .child(text(format!("About {}", s(m, "name"))).font(theme::head()).color(l.t.ink).grow(1.0).truncate())
        .child(act("member-share", "Share", l).on_press(move |s: &mut App, tx: &mut Tx| s.give_away(std::slice::from_ref(&share), tx)))
        .child(act("member-edit", "Edit", l).on_press(move |s: &mut App, tx: &mut Tx| s.edit_member(&of, tx)))
        .child(icon_button("about-close", &icons::X, "Close", l).on_press(|s: &mut App| s.about = false));
    let c = col().w_full().px(20.0).pb(24.0).child(facts(app, m, l)).children(lists(app, m, &id, l));
    row().key("about-panel").w(w).h_full().shrink_by(0.0).child(el().w(1.0).h_full().fill(l.t.line)).child(
        col()
            .grow(1.0)
            .min_w(0.0)
            .h_full()
            .child(bar)
            .child(col().key("about-in").grow(1.0).min_h(0.0).w_full().scroll(rune::ScrollSpec::default()).child(c)),
    )
}

fn facts(app: &App, m: &Value, l: &Look) -> El {
    let (agent, model) = app.named(s(m, "agent"), s(m, "model"));
    let mut on = if model.is_empty() { agent } else { format!("{agent}, {model}") };
    if !s(m, "effort").is_empty() {
        on = format!("{on}, {}", super::prompt::effort_name(s(m, "effort")).to_lowercase());
    }
    let place = if s(m, "machine").is_empty() { "this computer".to_owned() } else { app.place_name(s(m, "machine")) };
    let dir = if s(m, "cwd").is_empty() { "No project".to_owned() } else { app.project(&serde_json::json!({ "cwd": s(m, "cwd") })) };
    // a copy's folder is named with an id no line has room for
    let dir = if dir.chars().count() > 26 { format!("{}…", dir.chars().take(25).collect::<String>()) } else { dir };
    let copy = match s(m, "sandbox") {
        "job" => ", a copy for each job",
        "own" => ", a copy of their own",
        _ => "",
    };
    let fact = |k: &str, v: String| {
        row()
            .w_full()
            .gap(12.0)
            .py(4.0)
            .items_start()
            .child(text(k.to_owned()).font(theme::row()).color(l.t.mut_).w(108.0).shrink_by(0.0))
            .child(text(v).font(theme::row()).color(l.t.ink).wrap().grow(1.0).min_w(0.0))
    };
    let n = m.get("parallel").and_then(Value::as_u64).unwrap_or(2);
    let jobs = m.get("jobs").and_then(Value::as_u64).and_then(|n| usize::try_from(n).ok()).unwrap_or(0);
    col()
        .w_full()
        .child(fact("Runs on", on))
        .child(fact("Works in", format!("{dir}, {place}{copy}")))
        .child(fact("May", super::prompt::mode_name(s(m, "mode")).to_owned()))
        .children(app.calls().then(|| fact("Speaks as", crate::member::voice_said(s(m, "voice")))))
        .child(fact("At once", count(usize::try_from(n).unwrap_or(2), "job")))
        .child(fact("Jobs so far", jobs.to_string()))
}

fn lists(app: &App, m: &Value, id: &str, l: &Look) -> Vec<El> {
    let brief = part(
        id,
        "Brief",
        Some(("brief-edit", "Edit", |s, id, tx| s.edit_member(id, tx))),
        vec![if s(m, "brief").trim().is_empty() {
            say("", "None: they do what each job asks.", l)
        } else {
            super::task::prose("brief", s(m, "brief").trim(), false, l)
        }],
        l,
    );
    let mut starts_ = Vec::new();
    if !s(m, "cron").is_empty() {
        starts_.push(row().w_full().min_h(32.0).center_y().child(text(starts(m)).font(theme::row()).color(l.t.ink)));
    }
    starts_.extend(wakes(m).iter().enumerate().map(|(i, w)| held(id, "wakes", i, wake_said(w), "", l)));
    if starts_.is_empty() {
        starts_.push(say("", "Only when asked.", l));
    }
    let kit: Vec<El> = all(m, "kit").iter().enumerate().map(|(i, k)| known(id, i, k, l)).collect();
    let kit = if kit.is_empty() {
        vec![say("", "None yet. Instructions they follow in every job, or skills they read when a job needs one.", l)]
    } else {
        kit
    };
    let team: Vec<El> = all(m, "team")
        .iter()
        .enumerate()
        .map(|(i, t)| {
            if let Some(x) = app.member(s(t, "crew")) {
                return held(id, "team", i, s(x, "name").to_owned(), s(x, "role"), l);
            }
            let (a, model) = app.named(s(t, "agent"), s(t, "model"));
            let name = if a.is_empty() {
                s(t, "name").to_owned()
            } else if model.is_empty() {
                a
            } else {
                format!("{a}, {model}")
            };
            held(id, "team", i, name, s(t, "use"), l)
        })
        .collect();
    let team = if team.is_empty() { vec![say("", "Nobody.", l)] } else { team };
    let falls: Vec<El> = all(m, "fallbacks")
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let (a, model) = app.named(s(f, "agent"), s(f, "model"));
            held(id, "fallbacks", i, if model.is_empty() { a } else { format!("{a}, {model}") }, "", l)
        })
        .collect();
    let falls = if falls.is_empty() { vec![say("", "The job waits.", l)] } else { falls };
    let dirs: Vec<El> = all(m, "dirs")
        .iter()
        .enumerate()
        .filter_map(|(i, d)| Some(held(id, "dirs", i, crate::compose::tilde(d.as_str()?), "", l)))
        .collect();
    let dirs = if dirs.is_empty() { vec![say("", "None.", l)] } else { dirs };
    vec![
        brief,
        part(id, "They start", Some(("wake-add", "Add", |s, id, tx| s.add_wake(id, tx))), starts_, l),
        part(id, "Skills and instructions", Some(("kit-add", "Add", |s, id, tx| s.add_kit(id, tx))), kit, l),
        part(
            id,
            "Notebook",
            Some(("notebook-edit", "Edit", |s, id, tx| s.edit_notebook(id, tx))),
            vec![say(s(m, "notebook"), "Empty so far. They add to it as they work.", l)],
            l,
        ),
        part(id, "Hand work to", Some(("hand-add", "Add", |s, id, tx| s.add_hand(id, tx))), team, l),
        part(id, "At a usage limit, carry on with", Some(("fall-add", "Add", |s, id, tx| s.add_fallback(id, tx))), falls, l),
        part(id, "More folders they may work in", Some(("dir-add", "Add", |s, id, tx| s.add_folder(id, tx))), dirs, l),
    ]
}

/// A file they know: its name, when it's read, and whether it's in use.
fn known(id: &str, i: usize, k: &Value, l: &Look) -> El {
    let of = id.to_owned();
    let off = k.get("on") == Some(&Value::Bool(false));
    let under = match (off, s(k, "kind")) {
        (true, _) => "Not in use".to_owned(),
        (_, "skill") => s(k, "description").to_owned(),
        _ => "In every job".to_owned(),
    };
    row()
        .key(format!("kit-{i}"))
        .role("button")
        .label(s(k, "name").to_owned())
        .focusable(true)
        .w_full()
        .min_h(40.0)
        .px(12.0)
        .mx(-12.0)
        .center_y()
        .radius(theme::round(8.0))
        .my(1.0)
        .hover_fill(l.t.hov)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(text(s(k, "name").to_owned()).font(theme::row()).color(if off { l.t.mut_ } else { l.t.ink }).truncate())
                .child(text(under).font(theme::small()).color(l.t.mut_).truncate()),
        )
        .on_press(move |s: &mut App, tx: &mut Tx| s.write_kit(&of, Some(i), false, tx))
}

/// What their jobs proposed they learn, each file ticked until you say no.
pub fn offers(app: &App, m: &Value, l: &Look) -> Vec<El> {
    let id = s(m, "id");
    all(m, "offers").iter().filter(|o| s(o, "state") == "open").map(|o| offer(app, id, s(m, "name"), o, l)).collect()
}

fn offer(app: &App, id: &str, name: &str, o: &Value, l: &Look) -> El {
    let me = s(o, "id").to_owned();
    let files = all(o, "files");
    let rows = files.iter().enumerate().map(|(i, f)| {
        let key = (me.clone(), i);
        let on = !app.untick.contains(&key);
        let own = f.clone();
        row()
            .key(format!("offer-{i}"))
            .w_full()
            .min_h(40.0)
            .gap(8.0)
            .center_y()
            .child(super::settings::switch(&format!("offer-on-{i}"), s(f, "name"), on, l).on_press(move |s: &mut App| {
                if !s.untick.remove(&key) {
                    s.untick.insert(key.clone());
                }
            }))
            .child(
                col().grow(1.0).min_w(0.0).child(text(s(f, "name").to_owned()).font(theme::row()).color(l.t.ink).truncate()).child(
                    text(if s(f, "kind") == "skill" { s(f, "description").to_owned() } else { "In every job".to_owned() })
                        .font(theme::small())
                        .color(l.t.mut_)
                        .truncate(),
                ),
            )
            .child(act(&format!("offer-read-{i}"), "Read", l).on_press(move |s: &mut App| s.read_offer(&own)))
    });
    let n = files.iter().enumerate().filter(|(i, _)| !app.untick.contains(&(me.clone(), *i))).count();
    let (a, b, c, d) = (id.to_owned(), me.clone(), id.to_owned(), me.clone());
    col()
        .key(format!("offer-{me}"))
        .w_full()
        .mt(24.0)
        .px(16.0)
        .py(12.0)
        .gap(6.0)
        .radius(theme::round(12.0))
        .fill(l.t.up)
        .child(text(format!("{name} proposes {} to work by", count(files.len(), "file"))).font(theme::strong()).color(l.t.ink))
        .children(rows.collect::<Vec<_>>())
        .child(
            row()
                .gap(8.0)
                .mt(6.0)
                .child(
                    button("offer-yes", if n == files.len() { "Keep them" } else { "Keep the ticked" }, true, l)
                        .on_press(move |s: &mut App| s.settle_offer(&a, &b, true)),
                )
                .child(button("offer-no", "Not now", false, l).on_press(move |s: &mut App| s.settle_offer(&c, &d, false))),
        )
}

/// Their face, a part at a time.
pub fn make_over(app: &App, l: &Look) -> El {
    let Some((id, code)) = &app.making else { return el() };
    let name = app.member(id).map_or("", |m| s(m, "name")).to_owned();
    let now: Vec<&str> = code.split('.').collect();
    let mut c = col().w_full().gap(16.0).child(row().w_full().justify_center().child(rune::icon(spirit::face(code, ""), 96.0)));
    for (i, (what, list)) in spirit::parts().into_iter().enumerate() {
        let on = now.get(i).copied().unwrap_or_default();
        let each = list.into_iter().map(|v| {
            let mut tile = el()
                .key(format!("face-{i}-{v}"))
                .role("radio")
                .checked(v == on)
                .label(v)
                .focusable(true)
                .size(42.0, 42.0)
                .center()
                .radius(theme::round(8.0))
                .hover_fill(l.t.hov);
            if v == on {
                tile = tile.fill(l.t.up).border(1.0, l.t.mut_);
            }
            let inner = if i == 1 {
                el().size(18.0, 18.0).radius(9.0).fill(spirit::color(v))
            } else {
                rune::icon(spirit::face(&spirit::with(code, i, v), ""), 32.0)
            };
            tile.child(inner).on_press(move |s: &mut App| s.set_face(i, v))
        });
        c = c.child(
            col()
                .w_full()
                .gap(6.0)
                .child(text(what).font(theme::small_b()).color(l.t.mut_))
                .child(row().w_full().gap(4.0).flex_wrap().children(each.collect::<Vec<_>>())),
        );
    }
    let foot = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(act("face-any", "Surprise me", l).ml(-8.0).on_press(|s: &mut App| {
            if let Some((_, code)) = &mut s.making {
                *code = spirit::roll(&format!("{code}{}", crate::state::now_ms()));
            }
        }))
        .child(el().grow(1.0))
        .child(button("face-keep", "Keep it", true, l).on_press(App::keep_face));
    card(&format!("{name}'s face"), 520.0, c.child(foot), |s: &mut App| (s.card, s.making) = (None, None), l)
}

/// How everyone did: what they finished, and what it took.
pub fn record(app: &App, l: &Look) -> El {
    let days = app.record_days;
    let ranges = [("7", "7 days"), ("30", "30 days"), ("90", "90 days")].map(|x| (x.0.to_owned(), x.1.to_owned()));
    let pick = super::settings::segments("record-days", &ranges, &days.to_string(), l, |s: &mut App, v: &str| {
        s.record_days = v.parse().unwrap_or(30);
        s.read_record();
    });
    let mut c = col().key("record").w_full().gap(4.0).child(row().mb(8.0).child(pick));
    if let Some(say) = app.unread("record") {
        return c.child(super::desk::unread(app, "record", &say, l));
    }
    let mut list: Vec<&Value> = app.got("record").as_array().into_iter().flatten().filter(|x| num(x, "jobs") > 0).collect();
    list.sort_by_key(|x| std::cmp::Reverse(num(x, "tokens")));
    if list.is_empty() {
        return c.child(quiet("Nobody had a job in that time.", l));
    }
    let whole: i64 = list.iter().map(|x| num(x, "tokens")).sum();
    for x in list {
        c = c.child(did(app, x, whole, l));
    }
    c
}

fn num(x: &Value, k: &str) -> i64 {
    x.get(k).and_then(Value::as_i64).unwrap_or(0)
}

fn kind_of_job(k: &str) -> &'static str {
    match k {
        "checkin" => "Looking around",
        "trigger" => "Started by a trigger",
        "mention" => "Named in a task",
        "delegated" => "Handed over",
        "event" => "Checking on tasks",
        _ => "Jobs you gave",
    }
}

/// What it used, and how much of all of it that is: beside the name, or only the bar on a phone.
fn share(spent: String, part: f32, l: &Look) -> El {
    col().items_end().shrink_by(0.0).gap(4.0).children((!l.phone).then(|| text(spent).font(theme::row()).color(l.t.mut_).nowrap())).child(
        el().w(if l.width < 360.0 {
            0.0
        } else if l.phone {
            56.0
        } else {
            120.0
        })
        .h(4.0)
        .radius(2.0)
        .fill(l.t.line)
        .child(el().w_frac(part.clamp(0.02, 1.0)).h(4.0).radius(2.0).fill(l.t.mut_)),
    )
}

fn did(app: &App, x: &Value, whole: i64, l: &Look) -> El {
    let id = s(x, "id").to_owned();
    let Some(m) = app.member(&id) else { return el() };
    let open = app.record_open.as_deref() == Some(id.as_str());
    let (jobs, failed, idle) = (num(x, "jobs"), num(x, "failed"), num(x, "quiet"));
    let many = |n: i64, w: &str| count(usize::try_from(n).unwrap_or(0), w);
    let mut say = vec![many(jobs, "job")];
    if failed > 0 {
        say.push(format!("{failed} failed"));
    }
    if idle > 0 {
        say.push(format!("{idle} found nothing to do"));
    }
    let before = num(x, "before");
    if before > 0 {
        say.push(format!("{before} the {} days before", app.record_days));
    }
    let cost = x.get("cost").and_then(Value::as_f64).filter(|c| *c >= 0.005).map(|c| super::spend::money(c, true));
    let took = super::task::tokens(num(x, "tokens"));
    #[allow(clippy::cast_precision_loss)]
    let part = if whole > 0 { num(x, "tokens") as f32 / whole as f32 } else { 0.0 };
    let key = id.clone();
    let spent = cost.map_or_else(|| took.clone(), |c| format!("{took}, {c}"));
    let heard = format!("{}. {}. {spent}", s(m, "name"), say.join(", "));
    let head = row()
        .key(format!("record-{id}"))
        .role("button")
        .label(heard)
        .expanded(open)
        .focusable(true)
        .w_full()
        .px(12.0)
        .mx(-12.0)
        .py(8.0)
        .gap(12.0)
        .center_y()
        .radius(theme::round(8.0))
        .my(1.0)
        .hover_fill(l.t.up)
        .child(face(m, 30.0))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(text(s(m, "name").to_owned()).font(theme::row_b()).color(l.t.ink).truncate())
                .child(text(say.join(", ")).font(theme::row()).color(l.t.mut_).truncate())
                // a phone has no room for it beside them
                .children(l.phone.then(|| text(spent.clone()).font(theme::row()).color(l.t.mut_).truncate())),
        )
        .child(share(spent, part, l))
        .child(ic(&icons::CHEV, 12.0, l.t.mut_).rotate(if open { std::f32::consts::FRAC_PI_2 } else { 0.0 }))
        .on_press(move |s: &mut App| s.record_open = if s.record_open.as_deref() == Some(key.as_str()) { None } else { Some(key.clone()) });
    let mut c = col().key(format!("did-{id}")).w_full().child(head);
    if !open {
        return c;
    }
    let mut inside = col().w_full().pl(44.0).pb(12.0).gap(2.0);
    for (k, v) in x.get("byKind").and_then(Value::as_object).into_iter().flatten() {
        let name = kind_of_job(k);
        inside = inside.child(row().w_full().h(28.0).center_y().child(text(name).font(theme::row()).color(l.t.ink).grow(1.0)).child(
            text(format!("{}, {}", many(num(v, "runs"), "run"), super::task::tokens(num(v, "tokens")))).font(theme::row()).color(l.t.mut_),
        ));
    }
    let top = all(x, "top");
    if !top.is_empty() {
        inside = inside.child(words("big", "Biggest jobs", theme::small_b(), l.t.mut_).mt(8.0));
    }
    for t in top {
        let go = s(t, "id").to_owned();
        inside = inside.child(
            row()
                .key(format!("big-{go}"))
                .role("button")
                .label(s(t, "title").to_owned())
                .focusable(true)
                .w_full()
                .h(l.tall(32.0))
                .px(12.0)
                .mx(-12.0)
                .gap(8.0)
                .center_y()
                .radius(theme::round(8.0))
                .my(1.0)
                .hover_fill(l.t.up)
                .child(text(s(t, "title").to_owned()).font(theme::row()).color(l.t.ink).truncate().grow(1.0).min_w(0.0))
                .child(text(super::task::tokens(num(t, "tokens"))).font(theme::row()).color(l.t.mut_))
                .on_press(move |s: &mut App| s.go(crate::state::Page::Task(go.clone()))),
        );
    }
    c = c.child(inside);
    c
}

//! One job, several runs: their numbers over what each one says, and the one you keep.

use rune::{El, col, el, row, text};
use serde_json::Value;
use wisp_view::model::s;

use super::{Look, header, ic, words};
use crate::icons;
use crate::state::{App, Page};
use crate::theme;
use crate::versus::{Run, differs, letter, run, verdict};

/// The narrowest a run's column may be before they go one under the other.
const NARROW: f32 = 300.0;

pub fn view(app: &App, group: &str, l: &Look) -> El {
    let runs = app.runs_of(group);
    let pad = if l.phone { 16.0 } else { 32.0 };
    let first = runs.first().map(|t| s(t, "id").to_owned());
    let page = |inner: El| {
        let head = header(None, None, Vec::new(), &if first.is_some() { l.led() } else { *l });
        let head = match first.clone().filter(|_| !l.phone) {
            Some(id) => row()
                .w_full()
                .pl(12.0 + l.inset())
                .center_y()
                .child(
                    super::icon_button("back", &icons::BACK, "Back to the task", l)
                        .on_press(move |s: &mut App| s.go(Page::Task(id.clone()))),
                )
                .child(head.shrink()),
            None => head,
        };
        col().w_full().h_full().child(head).child(
            col()
                .key("versus")
                .grow(1.0)
                .min_h(0.0)
                .w_full()
                .scroll(rune::ScrollSpec::default())
                .child(row().w_full().justify_center().child(inner.w_full().max_w(1240.0).px(pad).pt(12.0).pb(40.0))),
        )
    };
    if runs.len() < 2 {
        return page(col().child(words(
            "gone",
            "You kept one of these runs, so there's nothing left to compare.",
            theme::body(),
            l.t.mut_,
        )));
    }
    let turns: Vec<&[Value]> =
        runs.iter().map(|t| app.got(&format!("run:{}", s(t, "id"))).as_array().map_or(&[][..], Vec::as_slice)).collect();
    let nums: Vec<Run> = runs.iter().zip(&turns).map(|(t, x)| run(t, x)).collect();
    let asked = turns.iter().find_map(|t| t.first()).map_or_default(|t| crate::suggest::decoded(s(t, "prompt")));
    let title = if asked.is_empty() { s(runs[0], "title").to_owned() } else { super::home::first_line(&asked) };
    let mut c = col()
        .child(words("title", title, theme::title(), l.t.ink))
        .child(words("sub", format!("{} runs of the same job. Keep the one you like best.", runs.len()), theme::body(), l.t.mut_).mt(4.0));
    if let Some(d) = runs.iter().find_map(|t| differs(t)) {
        c = c.child(words("differs", d, theme::row(), l.t.mut_).mt(6.0));
    }
    let say = verdict(&nums);
    if !say.is_empty() {
        c = c.child(words("verdict", say, theme::body(), l.t.ink).mt(12.0));
    }
    #[allow(clippy::cast_precision_loss)]
    let w = (l.width - l.side - pad * 2.0).min(1240.0) / runs.len() as f32;
    let stacked = w < NARROW;
    let mut all = if stacked { col().gap(32.0) } else { row().gap(32.0).items_start() };
    for (i, t) in runs.iter().enumerate() {
        let one = column(app, t, turns[i], &nums[i], i, l);
        all = all.child(if stacked { one.w_full() } else { one.flex_basis(0.0).grow(1.0).min_w(0.0) });
    }
    page(c.child(all.w_full().mt(24.0)).children(super::sides::view(app, &runs, stacked, l)))
}

fn column(app: &App, t: &Value, turns: &[Value], r: &Run, i: usize, l: &Look) -> El {
    let id = s(t, "id").to_owned();
    let (agent, model) = app.named(s(t, "agent"), s(t, "model"));
    let logo = crate::logos::of(s(t, "agent"), &l.t).unwrap_or((&icons::CREW, l.t.mut_));
    let name = if model.is_empty() || model == "Default" { agent } else { format!("{agent}, {model}") };
    let state = if r.live {
        (l.t.run, if s(t, "state") == "waiting" { "Asks you something" } else { "Working on it" })
    } else if r.unfinished {
        (l.t.bad, "Didn't finish")
    } else {
        (l.t.fin, "Finished")
    };
    let head = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(ic(logo.0, 20.0, logo.1))
        .child(text(name).font(theme::head()).color(l.t.ink).shrink().min_w(0.0).truncate())
        .child(text(letter(i).to_string()).font(theme::row_b()).color(l.t.mut_));
    let under = row()
        .gap(8.0)
        .center_y()
        .mt(4.0)
        .child(if r.live || r.unfinished { el().size(7.0, 7.0).radius(3.5).fill(state.0) } else { ic(&crate::icons::CHECK, 14.0, state.0) })
        .child(text(state.1).font(theme::row()).color(l.t.mut_));
    let (keep, open) = (id.clone(), id.clone());
    let acts = row()
        .gap(8.0)
        .mt(12.0)
        .child(super::button("keep", "Keep this one", !r.live, l).on_press(move |s: &mut App| s.keep_run(&keep)))
        .child(super::button("open", "Open it", false, l).on_press(move |s: &mut App| s.go(Page::Task(open.clone()))));
    col()
        .key(format!("run-{id}"))
        .child(head)
        .child(under)
        .child(numbers(&left(app, &id, r), l))
        .child(acts)
        .child(says(app, &id, turns, r, l))
}

/// Its files as its folder has them, once they're read; until then what its answer said.
fn left(app: &App, id: &str, r: &Run) -> Run {
    let mut r = r.clone();
    if let Some(Ok(files)) = app.past.changed.get(id) {
        let sum = |f: fn(&crate::panel::File) -> u32| files.iter().map(|x| f(x) as usize).sum();
        (r.files, r.add, r.del) = (files.len(), sum(|x| x.d.add), sum(|x| x.d.del));
    }
    r
}

fn numbers(r: &Run, l: &Look) -> El {
    let line = |name: &str, v: El| {
        row().w_full().h(28.0).center_y().justify_between().child(text(name.to_owned()).font(theme::row()).color(l.t.mut_)).child(v)
    };
    let plain = |v: String| text(v).font(theme::row_b()).color(l.t.ink);
    let some = |v: Option<String>| v.map_or_else(|| text("Not said").font(theme::row()).color(l.t.mut_), plain);
    let files = row()
        .gap(8.0)
        .child(plain(r.files.to_string()))
        .children((r.add > 0).then(|| text(format!("+{}", r.add)).font(theme::row_b()).color(l.t.fin)))
        .children((r.del > 0).then(|| text(format!("-{}", r.del)).font(theme::row_b()).color(l.t.bad)));
    let tests = match r.tests {
        None => some(None),
        Some((p, 0)) => plain(format!("{p} passed")),
        Some((p, f)) => text(format!("{f} failed, {p} passed")).font(theme::row_b()).color(l.t.bad),
    };
    col()
        .w_full()
        .mt(12.0)
        .child(line("Time", some((r.ms > 0).then(|| crate::review::took(r.ms.max(1000))))))
        .child(line("Cost", some(r.cost.map(|c| format!("${c:.2}")))))
        .child(line("Tokens", some((r.tokens > 0).then(|| super::task::tokens(i64::try_from(r.tokens).unwrap_or(i64::MAX))))))
        .child(line("Steps", plain(r.steps.to_string())))
        .child(line("Files changed", files))
        .child(line("Tests", tests))
}

/// What the run said last.
fn says(app: &App, id: &str, turns: &[Value], r: &Run, l: &Look) -> El {
    let c = col().w_full().mt(16.0);
    if r.live {
        let live = app.task(id).map_or("", |t| s(t, "live"));
        let live = if live.is_empty() { "Its answer comes here once it's done." } else { live };
        return c.child(words("live", live, theme::row(), l.t.mut_));
    }
    let Some(last) = turns.last() else {
        let key = format!("run:{id}");
        let say = app.unread(&key).unwrap_or_else(|| "It said nothing.".to_owned());
        return c.child(super::desk::unread(app, &key, &say, l));
    };
    let blocks = last.pointer("/presentation/blocks").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    c.children(blocks.iter().enumerate().map(|(i, b)| {
        let b = super::blocks::view(app, id, b, i, false, l);
        // the first one starts where its column does
        if i == 0 { b.mt(0.0) } else { b }
    }))
}

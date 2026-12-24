//! What your tasks cost this computer: its memory, processor and disk, the last day of it, who's using it now, what
//! was left running, and the space it can give back.

use rune::{El, PopupItem, PopupMenu, col, el, row, text};
use serde_json::{Value, json};
use wisp_view::model::s;

use super::desk::{act, line, meter, part};
use super::parts::note;
use super::trees::{bytes, many, size};
use super::{Look, button};
use crate::link::For;
use crate::state::{App, now_ms};
use crate::theme;

const LOAD: [&str; 1] = ["load"];
const DAY: i64 = 86_400_000;

fn head(name: &str, l: &Look) -> El {
    text(name.to_owned()).key(name.to_owned()).font(theme::small_b()).color(l.t.mut_).mt(20.0).mb(2.0)
}

/// What the day's history comes to: memory in use per slice (0 to 1, none where nothing was read) and whether
/// automations waited in it, then the words for it.
#[derive(Debug, PartialEq)]
pub struct Day {
    pub slices: Vec<Option<(f32, bool)>>,
    pub from: i64,
    pub says: String,
}

#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // hundredths of a slice at most
pub fn day_of(v: &Value, now: i64, n: usize) -> Option<Day> {
    let all: Vec<&Value> = v.get("history")?.as_array()?.iter().collect();
    let at = |p: &Value| p.get("at").and_then(Value::as_i64).unwrap_or(0);
    let all: Vec<&Value> = all.into_iter().filter(|p| at(p) > now - DAY && at(p) <= now).collect();
    let first = at(all.first()?);
    // a new install has an hour of it, not a day squeezed into the end
    let from = first.min(now - 3_600_000);
    let num = |p: &Value, k: &str| p.get(k).and_then(Value::as_f64);
    let mut slices: Vec<Option<(f32, bool)>> = vec![None; n];
    let (mut waited, mut last) = (0_i64, None::<(i64, bool)>);
    for p in &all {
        let held = p.get("held").and_then(Value::as_bool) == Some(true);
        if let Some((was, true)) = last {
            waited += (at(p) - was).min(600_000);
        }
        last = Some((at(p), held));
        let far = i128::from(at(p) - from) * n as i128 / i128::from((now - from).max(1));
        let i = usize::try_from(far).unwrap_or(0);
        if let (Some(free), Some(x)) = (num(p, "freePct"), slices.get_mut(i.min(n - 1))) {
            let used = (1.0 - free / 100.0) as f32;
            *x = Some(x.map_or((used, held), |(u, h)| (u.max(used), h || held)));
        }
    }
    // read once a minute: a slice shorter than that is what the one before it was
    let mut near = 0;
    for i in 1..n {
        near = if slices[i].is_some() { 0 } else { near + 1 };
        if slices[i].is_none() && i64::from(near) * (now - from) / i64::try_from(n).unwrap_or(1) < 150_000 {
            slices[i] = slices[i - 1];
        }
    }
    let low = all.iter().filter_map(|p| num(p, "freePct")).fold(f64::INFINITY, f64::min);
    let cpu = all.iter().filter_map(|p| num(p, "cpu")).fold(0.0, f64::max);
    let runs = all.iter().filter_map(|p| p.get("runs").and_then(Value::as_u64)).max().unwrap_or(0);
    let mut says = Vec::new();
    if low.is_finite() {
        says.push(format!("At least {low:.0}% of the memory stayed free"));
    }
    says.push(if cpu >= 100.0 { "the processor was full at times".to_owned() } else { format!("the processor's busiest was {cpu:.0}%") });
    says.push(match usize::try_from(runs).unwrap_or(0) {
        0 => "no task ran".to_owned(),
        n => format!("up to {} ran at once", many(n, "task", "tasks")),
    });
    says.push(match waited / 60_000 {
        0 => "automations never waited".to_owned(),
        m @ 1..60 => format!("automations waited {m} min"),
        m => format!("automations waited {} h", (m + 30) / 60),
    });
    Some(Day { slices, from, says: format!("{}.", says.join(", ")) })
}

/// The last day: how much memory was in use, amber where automations had to wait.
fn day(v: &Value, l: &Look) -> Vec<El> {
    const TALL: f32 = 48.0;
    let Some(d) = day_of(v, now_ms(), 96) else { return Vec::new() };
    let bars = d.slices.iter().enumerate().map(|(i, x)| {
        let (h, c) = x.map_or((1.0, l.t.line), |(u, held)| ((u * TALL).max(2.0), if held { l.t.ask } else { l.t.mut_.alpha(0.55) }));
        el().key(format!("s{i}")).grow(1.0).flex_basis(0.0).h(h).radius(1.0).fill(c)
    });
    let hours = (now_ms() - d.from + 1_800_000) / 3_600_000;
    let name = if hours >= 23 {
        "The last 24 hours".to_owned()
    } else if hours <= 1 {
        "The last hour".to_owned()
    } else {
        format!("The last {}", many(usize::try_from(hours).unwrap_or(1), "hour", "hours"))
    };
    vec![
        head(&name, l),
        col()
            .key("day")
            .w_full()
            .gap(8.0)
            .pt(6.0)
            .child(row().key("bars").role("img").label(d.says.clone()).w_full().h(TALL).gap(1.0).items_end().children(bars))
            .child(super::words("says", d.says, theme::small(), l.t.mut_)),
    ]
}

/// Why automations wait, when they do and it isn't you who paused them.
fn waits(v: &Value, l: &Look) -> Option<El> {
    let held = v.pointer("/guard/held").and_then(Value::as_str).filter(|h| *h != "paused")?;
    let why = match held {
        "battery" => "the battery is low",
        "memory" => "memory is short",
        "cpu" => "the processor is busy",
        _ => "enough tasks are running",
    };
    Some(super::words("waits", format!("Automations wait while {why}. What you start always runs."), theme::row(), l.t.ask).pt(4.0))
}

fn cost(x: &Value, l: &Look) -> [El; 2] {
    [
        note(&format!("{} memory", size(bytes(x, "rss").unwrap_or(0.0))), l),
        note(&format!("{:.0}% processor", bytes(x, "cpu").unwrap_or(0.0)), l),
    ]
}

/// The tasks, the crew and wisp itself, each with what it takes now.
fn using(app: &App, v: &Value, l: &Look) -> Vec<El> {
    let all = |k: &str| v.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
    let mut out = Vec::new();
    for c in all("crew") {
        let id = s(&c, "id").to_owned();
        let jobs =
            c.get("jobs").map_or(0, |j| j.as_array().map_or_else(|| usize::try_from(j.as_u64().unwrap_or(0)).unwrap_or(0), Vec::len));
        let [a, b] = cost(&c, l);
        let says = format!("{} running", many(jobs, "job", "jobs"));
        out.push(
            line(&format!("crew-{id}"), app.member(&id).map(|m| super::crew::face(m, 24.0)), s(&c, "name"), &says, vec![a, b], l)
                .role("button")
                .focusable(true)
                .on_press(move |s: &mut App| s.go(crate::state::Page::Member(id.clone()))),
        );
    }
    for t in all("tasks") {
        let (id, stop, later) = (s(&t, "id").to_owned(), s(&t, "id").to_owned(), s(&t, "id").to_owned());
        let procs = t.get("procs").and_then(Value::as_u64).unwrap_or(0);
        let [a, b] = cost(&t, l);
        let anchor = format!("rest-{id}");
        let more = act(&anchor, "Later", l).help("Stop it, and carry on by itself at a better time").on_press({
            let anchor = anchor.clone();
            move |_: &mut App, tx: &mut rune::Tx| {
                let m = PopupMenu::new()
                    .item(PopupItem::new("hour", "Carry on in an hour"))
                    .item(PopupItem::new("tonight", "Carry on tonight"))
                    .item(PopupItem::new("morning", "Carry on tomorrow at 8"));
                let id = later.clone();
                tx.popup_menu(m, anchor.as_str(), move |s: &mut App, picked, _| {
                    let at = match picked {
                        Some("hour") => now_ms() + 3_600_000,
                        Some("tonight") => {
                            crate::clock::back_at(crate::clock::Back::Tonight, now_ms()).unwrap_or_else(|| now_ms() + 3_600_000)
                        }
                        Some("morning") => crate::clock::morning(now_ms()),
                        _ => return,
                    };
                    s.rest(&id, at);
                });
            }
        });
        let right = vec![a, b, more, button("stop", "Stop", false, l).on_press(move |s: &mut App| s.ask_stop(&stop))];
        out.push(
            line(&id.clone(), None, s(&t, "title"), &many(usize::try_from(procs).unwrap_or(0), "process", "processes"), right, l)
                .role("button")
                .focusable(true)
                .on_press(move |s: &mut App| s.go(crate::state::Page::Task(id.clone()))),
        );
    }
    if let Some(w) = v.get("wisp") {
        let [a, b] = cost(w, l);
        out.push(line("itself", None, "wisp itself", "", vec![a, b], l));
    }
    if !out.is_empty() {
        out.insert(0, head("What's using it", l));
    }
    out
}

/// The caches your tools keep, one by one, once you want them looked at.
fn caches(v: &Value, l: &Look) -> Vec<El> {
    let Some(g) = v.get("reclaim").and_then(Value::as_array).into_iter().flatten().find(|r| s(r, "kind") == "cache") else {
        return Vec::new();
    };
    if g.get("on").and_then(Value::as_bool) != Some(true) {
        let b = button("caches-on", "Look for them", false, l).on_press(|s: &mut App| s.set("caches.enabled", &json!(true)));
        return vec![line("caches", None, "Tool caches", "What cargo, npm, Gradle and the like keep, and can make again", vec![b], l)];
    }
    let items = g.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
    if items.is_empty() {
        let say = if g.get("measuring").and_then(Value::as_bool) == Some(true) { "Measuring them" } else { "None worth freeing" };
        return vec![line("caches", None, "Tool caches", say, Vec::new(), l)];
    }
    items
        .iter()
        .map(|x| {
            let id = s(x, "id").to_owned();
            let big = size(bytes(x, "bytes").unwrap_or(0.0));
            let busy = s(x, "busy");
            let under = [busy, s(x, "cost"), s(x, "detail")].into_iter().find(|w| !w.is_empty()).unwrap_or_default().to_owned();
            let right = if busy.is_empty() {
                button("free", &format!("Free {big}"), false, l)
                    .on_press(move |s: &mut App| s.act("caches.clean", json!({ "ids": [id] }), "Freeing it", &LOAD))
            } else {
                note(&big, l)
            };
            line(&format!("cache-{}", s(x, "id")), None, s(x, "label"), &under, vec![right], l)
        })
        .collect()
}

impl App {
    /// Stops a task now, to carry on by itself then.
    fn rest(&mut self, id: &str, at: i64) {
        self.stop(id);
        let args = json!({ "sessionId": id, "text": "Carry on where you stopped.", "at": at });
        self.on(id).cmd(
            "later.add",
            args,
            For::Said(format!("Stopped. It carries on {}", crate::compose::lower(&crate::clock::said(at, now_ms())))),
        );
    }
}

/// A number with its name, over a bar of it.
fn gauge(name: &str, says: &str, used: f32, l: &Look) -> El {
    col()
        .key(name.to_owned())
        .grow(1.0)
        .flex_basis(0.0)
        .min_w(150.0)
        .gap(8.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(text(name.to_owned()).font(theme::row_b()).color(l.t.ink).nowrap().grow(1.0))
                .child(note(says, l)),
        )
        .child(meter(used, l))
}

#[expect(clippy::cast_possible_truncation, reason = "a part of one")]
fn part_of(x: f64) -> f32 {
    x as f32
}

#[must_use]
pub fn view(app: &App, l: &Look) -> El {
    let v = app.got("load");
    let name = "This computer".to_owned();
    if app.unread("load").is_some() {
        return part(&name, Vec::new(), super::desk::instead(app, "load", "", l), l).mt(12.0);
    }
    let at = |p: &str| v.pointer(p).and_then(Value::as_f64).unwrap_or(0.0);
    let (free, total) = (at("/disk/free"), at("/disk/total").max(1.0));
    let mem = 100.0 - at("/mem/freePct");
    let paused = v.pointer("/guard/pausedUntil").and_then(Value::as_i64).unwrap_or(0);
    let held = paused > now_ms();
    let pause = if held {
        act("pause", &format!("Automations paused until {}. Resume", crate::clock::clock(paused)), l).on_press(|s: &mut App| {
            s.act("machine.automations.pause", json!({ "until": 0 }), "Automations go on", &LOAD);
        })
    } else {
        act("pause", "Pause automations", l).on_press(|_: &mut App, tx: &mut rune::Tx| {
            let m = PopupMenu::new().item(PopupItem::new("hour", "For an hour")).item(PopupItem::new("morning", "Until tomorrow at 8"));
            tx.popup_menu(m, "pause", |s: &mut App, picked, _| {
                let until = match picked {
                    Some("hour") => now_ms() + 3_600_000,
                    Some("morning") => crate::clock::morning(now_ms()),
                    _ => return,
                };
                s.act("machine.automations.pause", json!({ "until": until }), "Automations wait", &LOAD);
            });
        })
    };
    let mut rows = vec![
        row()
            .key("gauges")
            .w_full()
            .flex_wrap()
            .gap(24.0)
            .py(8.0)
            .child(gauge("Memory", &format!("{mem:.0}% of {}", size(at("/mem/total"))), part_of(mem / 100.0), l))
            .child(gauge("Processor", &format!("{:.0}%", at("/cpu/pct").min(100.0)), part_of(at("/cpu/pct") / 100.0), l))
            .child(gauge("Disk", &format!("{} free", size(free)), part_of(1.0 - free / total), l)),
    ];
    rows.extend(waits(v, l));
    rows.extend(day(v, l));
    rows.extend(using(app, v, l));
    let left: Vec<&Value> = v.get("leftoverGroups").and_then(Value::as_array).into_iter().flatten().collect();
    if !left.is_empty() {
        let all: Vec<Value> = left.iter().flat_map(|g| g.get("pids").and_then(Value::as_array).cloned().unwrap_or_default()).collect();
        rows.push(
            row()
                .key("left-head")
                .w_full()
                .mt(16.0)
                .center_y()
                .child(text("Still running after their task ended").font(theme::small_b()).color(l.t.mut_).grow(1.0))
                .child(act("stop-all", "Stop all", l).mr(-8.0).on_press(move |s: &mut App| {
                    let pids = all.clone();
                    s.sure(
                        &format!("Stop {}?", many(pids.len(), "process", "processes")),
                        "Their tasks already ended. Unsaved work in them is lost.",
                        "Stop",
                        move |s| s.act("machine.stop", json!({ "pids": pids }), "Stopped", &LOAD),
                    );
                })),
        );
    }
    rows.extend(left.into_iter().map(|g| group(app, g, l)));
    let mut give: Vec<El> = v
        .get("reclaim")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|r| s(r, "kind") != "cache")
        .filter_map(|r| reclaim(r, l))
        .collect();
    give.extend(caches(v, l));
    if !give.is_empty() {
        rows.push(head("Space it can give back", l));
        rows.extend(give);
    }
    part(&name, vec![pause.mr(-8.0)], rows, l).mt(12.0)
}

fn group(app: &App, g: &Value, l: &Look) -> El {
    let count = g.get("count").and_then(Value::as_u64).unwrap_or(1);
    let cmd = s(g, "command");
    // the program's own name: its path and arguments are the line under it
    let name = cmd.split(' ').next().unwrap_or(cmd).rsplit('/').next().unwrap_or(cmd);
    let from = app.task(s(g, "task")).map_or("", |t| s(t, "title"));
    let says = if from.is_empty() { cmd.to_owned() } else { format!("From {from}") };
    let pids = g.get("pids").cloned().unwrap_or_default();
    let whole = g.clone();
    let title = if count > 1 { format!("{count} of {name}") } else { name.to_owned() };
    line(
        s(g, "id"),
        None,
        &title,
        &says,
        vec![
            note(&super::ago(g.get("since").and_then(Value::as_i64).unwrap_or(0)), l),
            note(&size(bytes(g, "rss").unwrap_or(0.0)), l),
            act("fix", "Have it fixed", l).help("An agent finds why its task left it running").on_press(move |s: &mut App| {
                s.act("machine.fix", json!({ "group": whole }), "An agent looks into it", &LOAD);
            }),
            button("stop", "Stop", false, l).on_press(move |s: &mut App| s.act("machine.stop", json!({ "pids": pids }), "Stopped", &LOAD)),
        ],
        l,
    )
}

fn reclaim(r: &Value, l: &Look) -> Option<El> {
    let n = usize::try_from(r.get("count").and_then(Value::as_u64).unwrap_or(0)).unwrap_or(0);
    let big = bytes(r, "bytes").unwrap_or(0.0);
    if n == 0 || big < 1.0 {
        return None;
    }
    let ids = |k: &str| r.get(k).cloned().unwrap_or_else(|| json!([]));
    let (cmd, args, name, under) = match s(r, "kind") {
        "build" => (
            "worktrees.clean",
            json!({ "ids": ids("ids"), "leftovers": ids("leftovers"), "build": true }),
            "What builds left in worktrees",
            "Made again by the next build. Your files stay",
        ),
        "leftover" => {
            ("worktrees.clean", json!({ "leftovers": ids("ids"), "force": true }), "Folders no task uses", "Nothing brings these back")
        }
        "harness" => (
            "machine.harness.clean",
            json!({ "ids": ids("ids") }),
            "Crash dumps and old files of your agents",
            "They don't read them again",
        ),
        "merged" => (
            "worktrees.clean",
            json!({ "ids": ids("ids") }),
            "Worktrees of merged pull requests",
            "Branches stay, and a reply brings a folder back",
        ),
        _ => (
            "worktrees.clean",
            json!({ "ids": ids("ids") }),
            "Worktrees of settled tasks",
            "Branches stay, and a reply brings a folder back",
        ),
    };
    let lost = s(r, "kind") == "leftover";
    Some(line(
        s(r, "kind"),
        None,
        name,
        under,
        vec![button("free", &format!("Free {}", size(big)), false, l).on_press(move |s: &mut App| {
            let args = args.clone();
            if lost {
                s.sure(
                    &format!("Remove {}?", many(n, "folder", "folders")),
                    "No task uses them, so nothing brings them back, uncommitted work included.",
                    "Remove",
                    move |s| {
                        s.act(cmd, args.clone(), "Removing them", &LOAD);
                    },
                );
            } else {
                s.act(cmd, args, "Freeing it", &LOAD);
            }
        })],
        l,
    ))
}

#[cfg(test)]
mod tests {
    use super::{DAY, day_of};
    use serde_json::json;

    #[test]
    fn a_day_is_its_worst_moments_and_what_waited() {
        let now = 10 * DAY;
        let p = |ago: i64, free: i64, held: bool| json!({ "at": now - ago, "freePct": free, "cpu": 40.0, "runs": 2, "held": held });
        let v = json!({ "history": [p(2 * DAY, 1, true), p(DAY / 2, 60, true), p(DAY / 2 - 300_000, 30, false), p(1000, 80, false)] });
        let d = day_of(&v, now, 24).unwrap();
        assert!(d.says.starts_with("At least 30% of the memory stayed free, the processor's busiest was 40%"), "{}", d.says);
        assert!(d.says.ends_with("up to 2 tasks ran at once, automations waited 5 min."), "{}", d.says);
        let (used, held) = d.slices[0].unwrap();
        assert!((used - 0.7).abs() < 0.001 && held);
        assert!(d.slices[12].is_none() && d.slices[23].is_some());
        assert_eq!(day_of(&json!({ "history": [] }), now, 24), None);
    }
}

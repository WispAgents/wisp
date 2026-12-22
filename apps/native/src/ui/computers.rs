//! Settings, Computers: how this one is doing, the others your tasks can run on, and your phone.

use rune::{El, PopupItem, PopupMenu, col, el, row, text};
use serde_json::{Value, json};
use wisp_view::model::s;

use super::desk::{act, line, meter, part, quiet};
use super::parts::note;
use super::trees::{bytes, many, size};
use super::{Look, button, ic, icon_button, words};
use crate::desk::{Kind, Sheet, field};
use crate::icons;
use crate::state::{App, now_ms};
use crate::theme;

const LIST: [&str; 1] = ["machines"];
const LOAD: [&str; 1] = ["load"];

impl App {
    pub fn ask_computers(&mut self) {
        self.follow("machines", "machines");
        self.read("machines", "machines.list", json!({}));
        self.read("found", "machines.discover", json!({}));
        self.follow("plugin:wisp.machine:snapshot", "load");
        self.read("load", "machine.read", json!({}));
        self.read("boxes", "sandbox.info", json!({}));
        self.read("dests", "sandbox.dest.list", json!({}));
        self.follow("plugin:wisp.sandbox:launches", "boxes");
    }

    /// A computer you reach over SSH.
    pub fn add_computer(&mut self, target: &str, name: &str, tx: &mut rune::Tx) {
        let sheet = Sheet::new("Add a computer", "Add and connect", |s, v| {
            s.act("machines.add", v, "Added. Connecting", &["machines", "found"]);
        })
        .note("wisp reaches it over SSH, installs itself there, and your tasks can run on it.")
        .with(field("address", "Address", Kind::Line).hint("you@host, or a name from your SSH config").must().is(target))
        .with(field("name", "Name", Kind::Line).hint("What you call it").is(name))
        .with(field("port", "Port", Kind::Number).hint("22"))
        .with(field("command", "Its wisp command", Kind::Line).hint("Empty: wisp installs its own"))
        .with(field("autoConnect", "Connect when wisp starts", Kind::Switch).on(true));
        self.open_sheet(sheet, tx);
    }

    fn edit_computer(&mut self, m: &Value, tx: &mut rune::Tx) {
        let id = s(m, "id").to_owned();
        let port = m.get("port").and_then(Value::as_i64).unwrap_or(22).to_string();
        let mut sheet = Sheet::new(&format!("Edit {}", s(m, "name")), "Save", move |s, v| {
            s.act("machines.update", json!({ "id": id, "set": v }), "Saved", &LIST);
        })
        .with(field("name", "Name", Kind::Line).is(s(m, "name")).must());
        if s(m, "transport") == "ssh" {
            sheet = sheet
                .with(field("address", "Address", Kind::Line).is(s(m, "target")).must())
                .with(field("port", "Port", Kind::Number).is(&port))
                .with(field("command", "Its wisp command", Kind::Line).is(s(m, "command")).hint(s(m, "defaultCommand")));
        }
        sheet =
            sheet.with(field("autoConnect", "Connect when wisp starts", Kind::Switch).on(m.get("autoConnect") == Some(&Value::Bool(true))));
        self.open_sheet(sheet, tx);
    }

    /// The password once: this computer's key is let in and the password goes nowhere.
    fn let_in(&mut self, id: &str, name: &str, tx: &mut rune::Tx) {
        let id = id.to_owned();
        let sheet = Sheet::new(&format!("Let this computer into {name}"), "Let it in", move |s, v| {
            s.act("machines.letIn", json!({ "id": id, "password": v["password"] }), "It's in. Connecting", &LIST);
        })
        .note("Your password there, once. It adds this computer's key and isn't kept.")
        .with(field("password", "Password", Kind::Secret).must());
        self.open_sheet(sheet, tx);
    }

    pub fn show_phone(&mut self) {
        self.card = Some(super::Card::Phone);
        self.read("phone", "machines.phoneCode", json!({}));
        self.read("phone-grid", "grid-client.phonePair", json!({}));
    }
}

pub fn view(app: &App, l: &Look) -> Vec<El> {
    let mut out = vec![this_one(app, l)];
    let mut rows: Vec<El> = match app.unread("machines") {
        Some(say) => vec![quiet(&say, l)],
        None => {
            app.got("machines").as_array().into_iter().flatten().filter(|m| !crate::boxes::is_box(m)).map(|m| computer(app, m, l)).collect()
        }
    };
    if rows.is_empty() {
        rows.push(quiet("None yet. A task can run on any computer you reach over SSH, or on your grid.", l));
    }
    let add = button("add-computer", "Add a computer", false, l).on_press(|s: &mut App, tx: &mut rune::Tx| s.add_computer("", "", tx));
    out.extend(super::settings::group_of(app, "When this computer is busy", l));
    out.push(part("Your other computers", vec![add], rows, l));
    let found: Vec<El> = app.got("found").as_array().into_iter().flatten().map(|h| host(h, l)).collect();
    if !found.is_empty() {
        out.push(part("This one already knows how to reach", Vec::new(), found, l));
    }
    out.push(part(
        "Your phone",
        Vec::new(),
        vec![line(
            "phone",
            Some(ic(&icons::PHONE, 20.0, l.t.mut_)),
            "wisp on your phone",
            "Your tasks, their questions and the answers",
            vec![button("phone-code", "Show the code", false, l).on_press(App::show_phone)],
            l,
        )],
        l,
    ));
    out.push(sandboxes(app, l));
    out.extend(super::boxes::gets(app, l));
    out.extend(super::settings::group_of(app, "How sandboxes run", l));
    out
}

/// A number with its name, over a bar of it.
fn gauge(name: &str, says: &str, used: f32, l: &Look) -> El {
    col()
        .key(name.to_owned())
        .grow(1.0)
        .flex_basis(0.0)
        .min_w(150.0)
        .gap(7.0)
        .child(
            row().w_full().gap(8.0).child(text(name.to_owned()).font(theme::ROW_B).color(l.t.ink).nowrap().grow(1.0)).child(note(says, l)),
        )
        .child(meter(used, l))
}

#[expect(clippy::cast_possible_truncation, reason = "a part of one")]
fn part_of(x: f64) -> f32 {
    x as f32
}

fn this_one(app: &App, l: &Look) -> El {
    let v = app.got("load");
    let name = "This computer".to_owned();
    if let Some(say) = app.unread("load") {
        return part(&name, Vec::new(), vec![quiet(&say, l)], l).mt(14.0);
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
            .gap(26.0)
            .py(10.0)
            .child(gauge("Memory", &format!("{mem:.0}% of {}", size(at("/mem/total"))), part_of(mem / 100.0), l))
            .child(gauge("Processor", &format!("{:.0}%", at("/cpu/pct").min(100.0)), part_of(at("/cpu/pct") / 100.0), l))
            .child(gauge("Disk", &format!("{} free", size(free)), part_of(1.0 - free / total), l)),
    ];
    for t in v.get("tasks").and_then(Value::as_array).into_iter().flatten() {
        let id = s(t, "id").to_owned();
        let procs = t.get("procs").and_then(Value::as_u64).unwrap_or(0);
        rows.push(
            line(
                &id.clone(),
                None,
                s(t, "title"),
                &many(usize::try_from(procs).unwrap_or(0), "process", "processes"),
                vec![
                    note(&format!("{} memory", size(bytes(t, "rss").unwrap_or(0.0))), l),
                    note(&format!("{:.0}% processor", bytes(t, "cpu").unwrap_or(0.0)), l),
                ],
                l,
            )
            .role("button")
            .focusable(true)
            .on_press(move |s: &mut App| s.go(crate::state::Page::Task(id.clone()))),
        );
    }
    let left: Vec<&Value> = v.get("leftoverGroups").and_then(Value::as_array).into_iter().flatten().collect();
    if !left.is_empty() {
        let all: Vec<Value> = left.iter().flat_map(|g| g.get("pids").and_then(Value::as_array).cloned().unwrap_or_default()).collect();
        rows.push(
            row()
                .key("left-head")
                .w_full()
                .mt(18.0)
                .center_y()
                .child(text("Still running after their task ended").font(theme::SMALL_B).color(l.t.mut_).grow(1.0))
                .child(act("stop-all", "Stop all", l).mr(-9.0).on_press(move |s: &mut App| {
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
    let give: Vec<El> = v.get("reclaim").and_then(Value::as_array).into_iter().flatten().filter_map(|r| reclaim(r, l)).collect();
    if !give.is_empty() {
        rows.push(text("Space it can give back").font(theme::SMALL_B).color(l.t.mut_).mt(22.0).mb(2.0));
        rows.extend(give);
    }
    part(&name, vec![pause.mr(-9.0)], rows, l).mt(14.0)
}

fn group(app: &App, g: &Value, l: &Look) -> El {
    let count = g.get("count").and_then(Value::as_u64).unwrap_or(1);
    let cmd = s(g, "command");
    // the program's own name: its path and arguments are the line under it
    let name = cmd.split(' ').next().unwrap_or(cmd).rsplit('/').next().unwrap_or(cmd);
    let from = app.task(s(g, "task")).map_or("", |t| s(t, "title"));
    let says = if from.is_empty() { cmd.to_owned() } else { format!("From {from}") };
    let pids = g.get("pids").cloned().unwrap_or_default();
    let title = if count > 1 { format!("{count} of {name}") } else { name.to_owned() };
    line(
        s(g, "id"),
        None,
        &title,
        &says,
        vec![
            note(&super::ago(g.get("since").and_then(Value::as_i64).unwrap_or(0)), l),
            note(&size(bytes(g, "rss").unwrap_or(0.0)), l),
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
        "cache" => ("caches.clean", json!({ "ids": ids("ids") }), "Tool caches", "Your tools make them again"),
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

fn stand(m: &Value, l: &Look) -> (String, rune::Color) {
    match s(m, "state") {
        "online" => ("On".to_owned(), l.t.fin),
        "asleep" => ("Asleep".to_owned(), l.t.mut_),
        "connecting" | "reconnecting" => {
            let now = m.get("steps").and_then(Value::as_array).into_iter().flatten().find(|x| s(x, "status") == "run");
            (now.map_or_else(|| "Connecting".to_owned(), |x| s(x, "label").to_owned()), l.t.run)
        }
        "error" => ("Can't connect".to_owned(), l.t.bad),
        "incompatible" => ("Needs an update".to_owned(), l.t.ask),
        _ => ("Off".to_owned(), l.t.mut_),
    }
}

fn computer(app: &App, m: &Value, l: &Look) -> El {
    let (id, name) = (s(m, "id").to_owned(), s(m, "name").to_owned());
    let state = s(m, "state").to_owned();
    let (word, c) = stand(m, l);
    let version = m.pointer("/remote/version").and_then(Value::as_str).unwrap_or_default();
    let n = m.get("working").and_then(Value::as_u64).unwrap_or(0);
    let agents: Vec<&str> = m
        .pointer("/remote/agents")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|a| s(a, "name"))
        .filter(|a| !a.is_empty())
        .collect();
    let mut says = vec![s(m, "target").to_owned()];
    if !version.is_empty() {
        says.push(format!("version {version}"));
    }
    if n > 0 {
        says.push(format!("{} working", many(usize::try_from(n).unwrap_or(0), "task", "tasks")));
    }
    if !agents.is_empty() {
        says.push(agents.join(", "));
    }
    let word = row().gap(7.0).center_y().child(el().size(7.0, 7.0).radius(3.5).fill(c)).child(note(&word, l));
    let mut right = vec![word];
    let up = matches!(state.as_str(), "online" | "connecting" | "reconnecting");
    if !up {
        let me = id.clone();
        right.push(button("on", if state == "error" { "Try again" } else { "Connect" }, false, l).on_press(move |s: &mut App| {
            s.act("machines.connect", json!({ "id": me }), "", &LIST);
        }));
    }
    let (at, m2) = (format!("computer-{id}"), m.clone());
    let key = at.clone();
    right.push(icon_button(&key, &icons::MORE, &format!("More for {name}"), l).on_press(move |_: &mut App, tx: &mut rune::Tx| {
        computer_menu(&m2, &at, tx);
    }));
    let mark = if s(m, "transport") == "ssh" { &icons::PC } else { &icons::CLOUD };
    let mut c = col().key(format!("of-{id}")).w_full().child(line(&id, Some(ic(mark, 20.0, l.t.mut_)), &name, &says.join(", "), right, l));
    let bad = s(m, "error");
    let hint = m.get("hint").filter(|h| h.is_object());
    if !bad.is_empty() || hint.is_some() {
        c = c.child(trouble(&id, &name, bad, hint, l));
    }
    if let Some(v) = m.get("outdated").and_then(Value::as_str).filter(|v| !v.is_empty()) {
        let me = id.clone();
        c = c.child(row().key("old").pl(33.0).gap(8.0).center_y().child(note(&format!("Its wisp is older than this one, {v}"), l)).child(
            act("up", "Update it", l).on_press(move |s: &mut App| {
                s.act("machines.stop", json!({ "id": me, "restart": true }), "It starts again with the new version", &LIST);
            }),
        ));
    }
    let _ = app;
    c
}

/// Why it can't be reached, and what gets you there.
fn trouble(id: &str, name: &str, bad: &str, hint: Option<&Value>, l: &Look) -> El {
    let mut c = col().key("trouble").w_full().pl(33.0).pb(8.0).gap(6.0);
    if !bad.is_empty() {
        c = c.child(words("bad", bad.to_owned(), theme::ROW, l.t.bad).selectable(true));
    }
    let Some(h) = hint else { return c };
    if !s(h, "text").is_empty() {
        c = c.child(words("hint", s(h, "text").to_owned(), theme::ROW, l.t.mut_).selectable(true));
    }
    let mut r = row().key("ways").gap(8.0).center_y();
    if h.get("letIn") == Some(&Value::Bool(true)) || h.get("let_in") == Some(&Value::Bool(true)) {
        let (id, name) = (id.to_owned(), name.to_owned());
        r = r.child(
            button("let-in", "Type its password once", true, l).on_press(move |s: &mut App, tx: &mut rune::Tx| s.let_in(&id, &name, tx)),
        );
    }
    if !s(h, "command").is_empty() {
        let cmd = s(h, "command").to_owned();
        r = r.child(button("cmd", "Copy command", false, l).on_press(move |s: &mut App, tx: &mut rune::Tx| {
            s.copied(cmd.clone(), "the command", tx);
        }));
    }
    if !s(h, "url").is_empty() {
        let url = s(h, "url").to_owned();
        r = r.child(act("url", "Open the page", l).on_press(move |_: &mut App, tx: &mut rune::Tx| {
            let _ = tx.open_url(&url);
        }));
    }
    c.child(r)
}

impl App {}

fn host(h: &Value, l: &Look) -> El {
    let (target, name) = (s(h, "target").to_owned(), s(h, "name").to_owned());
    let from = match s(h, "source") {
        "tailscale" => "Tailscale",
        "ssh-config" => "Your SSH config",
        "known-hosts" => "You signed in to it before",
        x => x,
    };
    let says = [target.as_str(), s(h, "detail"), from].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ");
    line(
        &target.clone(),
        Some(ic(&icons::PC, 20.0, l.t.mut_)),
        &name.clone(),
        &says,
        vec![button("add", "Add", false, l).on_press(move |s: &mut App, tx: &mut rune::Tx| s.add_computer(&target, &name, tx))],
        l,
    )
}

/// A QR code from its rows of 0 and 1, on white whatever the theme: phones read it dark on light.
pub fn qr(rows: &[&str], w: f32) -> El {
    let n = rows.len().max(1);
    #[expect(clippy::cast_precision_loss, reason = "a code has under 200 rows")]
    let cell = w / n as f32;
    let mut c = el().key("qr").role("img").label("The code to scan").size(w, w);
    for (y, r) in rows.iter().enumerate() {
        let mut x = 0;
        let b = r.as_bytes();
        while x < b.len() {
            let from = x;
            while x < b.len() && b[x] == b'1' {
                x += 1;
            }
            if x == from {
                x += 1;
                continue;
            }
            #[expect(clippy::cast_precision_loss, reason = "a code has under 200 rows")]
            let (left, top, wide) = (from as f32 * cell, y as f32 * cell, (x - from) as f32 * cell);
            c = c.child(el().absolute(left, top).size(wide + 0.3, cell + 0.3).fill(rune::Color::BLACK));
        }
    }
    el().padding(18.0).radius(12.0).fill(rune::Color::WHITE).child(c)
}

/// The code the phone app scans to reach this computer.
pub fn phone(app: &App, l: &Look) -> El {
    let grid = app.got("phone-grid");
    let own = app.got("phone").pointer("/codes/0");
    let code = if grid.get("qr").and_then(Value::as_array).is_some_and(|q| !q.is_empty()) { Some(grid) } else { own };
    let mut c = col().w_full().gap(16.0).items_center();
    if let Some(x) = code {
        let rows: Vec<&str> = x.get("qr").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
        let how = if x.get("via").is_none() {
            "Open wisp on your phone, tap Add computer, then scan this. It signs the phone in to your grid, once."
        } else if s(x, "via") == "tailscale" {
            "Open wisp on your phone, tap Add computer, then scan this. It works anywhere, through Tailscale."
        } else {
            "Open wisp on your phone, tap Add computer, then scan this. Both have to be on the same Wi-Fi."
        };
        c = c.child(qr(&rows, 220.0)).child(words("how", how, theme::ROW, l.t.mut_));
        let copy = s(x, "code").to_owned();
        c = c.child(
            act("copy", "Copy the code instead", l).on_press(move |s: &mut App, tx: &mut rune::Tx| s.copied(copy.clone(), "the code", tx)),
        );
    } else if let Some(say) = app.unread("phone") {
        c = c.child(quiet(&say, l));
    } else {
        let off = app.got("phone").pointer("/ssh/running") == Some(&Value::Bool(false));
        c = c.child(words(
            "off",
            if off {
                "Your phone reaches this computer over SSH, and that's off here. On macOS: System Settings, General, Sharing, Remote Login."
            } else {
                "This computer's key can't be read. On the phone, choose Add computer and type its address."
            },
            theme::ROW,
            l.t.mut_,
        ));
        c = c.child(button("again", "Look again", false, l).on_press(App::show_phone));
    }
    let foot = row().w_full().justify_end().child(button("phone-end", "Done", false, l).on_press(|s: &mut App| s.card = None));
    super::desk::card("Add this computer to your phone", 420.0, c.child(foot), |s| s.card = None, l)
}

fn sandboxes(app: &App, l: &Look) -> El {
    let (v, d) = (app.got("boxes"), app.got("dests"));
    let mut rows = Vec::new();
    for x in v.get("sandboxes").and_then(Value::as_array).into_iter().flatten() {
        rows.push(sandbox(app, x, l));
    }
    let now = d.get("default").and_then(Value::as_str).unwrap_or_default().to_owned();
    for x in d.get("destinations").and_then(Value::as_array).into_iter().flatten() {
        rows.push(destination(x, &now, l));
    }
    let mut right = Vec::new();
    if d.get("on") == Some(&Value::Bool(true)) {
        right.push(button("add-dest", "Add a place", false, l).on_press(|s: &mut App| {
            s.card = Some(super::Card::Dest);
            s.read("providers", "sandbox.providers", json!({}));
        }));
    }
    if rows.is_empty() {
        let why = v.get("why").and_then(Value::as_str).unwrap_or_default();
        rows.push(quiet(
            if why.is_empty() {
                "None running. Pick Sandbox under a prompt to start a task in one."
            } else {
                "A task can run in a sandbox of its own: sign in to wisp Grid, or use your own accounts below."
            },
            l,
        ));
    }
    part("Sandboxes", right, rows, l)
}

/// Whose a sandbox is, in words, and its task when it has one.
fn owner(app: &App, o: &Value) -> (String, String) {
    let task = s(o, "task").rsplit(':').next().unwrap_or_default().to_owned();
    let who = || app.member(s(o, "crew")).map_or_else(|| s(o, "crew").to_owned(), |m| s(m, "name").to_owned());
    let words = if !task.is_empty() {
        app.task(&task).map_or_else(|| "A task's".to_owned(), |t| s(t, "title").to_owned())
    } else if o.get("pending").is_some() {
        "Starting".to_owned()
    } else if !s(o, "lead").is_empty() {
        format!("{}, a helper's", s(o, "member"))
    } else if !s(o, "job").is_empty() {
        format!("A job of {}'s", who())
    } else if !s(o, "crew").is_empty() {
        format!("{}'s own", who())
    } else if !s(o, "judges").is_empty() {
        "The judges of a goal".to_owned()
    } else {
        "Yours. It stays until you delete it".to_owned()
    };
    (words, task)
}

fn sandbox(app: &App, x: &Value, l: &Look) -> El {
    let (id, name) = (s(x, "machine").to_owned(), s(x, "name").to_owned());
    let elsewhere = x.get("elsewhere") == Some(&Value::Bool(true));
    let (whose, task) = owner(app, x.get("owner").unwrap_or(&Value::Null));
    let mut says = vec![if elsewhere { "Made on another computer".to_owned() } else { whose }];
    if !s(x, "destination").is_empty() {
        says.push(format!("on {}", s(x, "destination")));
    }
    let (c, state) = match s(x, "state") {
        "online" | "connected" | "running" => (l.t.fin, "On"),
        "waking" | "connecting" | "starting" => (l.t.run, "Waking"),
        "error" | "failed" | "unreachable" => (l.t.bad, "Can't connect"),
        _ => (l.t.mut_, "Asleep"),
    };
    let at = format!("box-{}", if elsewhere { s(x, "sandbox") } else { &id });
    let (at2, which) = (at.clone(), if elsewhere { json!({ "sandbox": x["sandbox"] }) } else { json!({ "machine": id }) });
    let has_task = app.task(&task).is_some();
    let more = icon_button(&at, &icons::MORE, &format!("More for {name}"), l).on_press(move |_: &mut App, tx: &mut rune::Tx| {
        let mut m = PopupMenu::new();
        if has_task {
            m = m.item(PopupItem::new("open", "Open its task"));
        }
        if !elsewhere {
            m = m.item(PopupItem::new("codex", "Sign in to Codex there"));
        }
        let m = m.separator().item(PopupItem::new("rm", "Delete\u{2026}").destructive(true));
        let (id, task, name, which) = (id.clone(), task.clone(), name.clone(), which.clone());
        tx.popup_menu(m, at2.as_str(), move |s: &mut App, picked, _| match picked {
            Some("open") => s.go(crate::state::Page::Task(task)),
            Some("codex") if s.far.contains_key(&id) => s.sign_in_on(&id, "codex"),
            Some("codex") => s.say("It isn't connected yet".to_owned()),
            Some("rm") => s.sure(
                &format!("Delete {name}?"),
                "Anything in it not yet brought back is lost, and this can't be undone.",
                "Delete",
                move |s| s.act("sandbox.drop", which.clone(), "Deleted", &["boxes", "machines"]),
            ),
            _ => {}
        });
    });
    let stands = row().gap(7.0).center_y().child(el().size(7.0, 7.0).radius(3.5).fill(c)).child(note(state, l));
    line(&at, Some(ic(&icons::CLOUD, 20.0, l.t.mut_)), s(x, "name"), &says.join(", "), vec![stands, more], l)
}

fn destination(x: &Value, now: &str, l: &Look) -> El {
    let name = s(x, "name").to_owned();
    let n = usize::try_from(x.get("active").and_then(Value::as_u64).unwrap_or(0)).unwrap_or(0);
    let ready = x.get("bootstrappedAt").and_then(Value::as_i64).is_some();
    let mut says = vec![s(x, "label").to_owned()];
    if name == now {
        says.push("new sandboxes go here".to_owned());
    }
    if n > 0 {
        says.push(many(n, "sandbox", "sandboxes"));
    }
    let mut right = Vec::new();
    if !ready {
        let me = name.clone();
        right.push(button("setup", "Set up", true, l).on_press(move |s: &mut App| {
            s.say("Setting it up".to_owned());
            s.act("sandbox.dest.setup", json!({ "name": me }), "It's ready", &["dests"]);
        }));
    }
    let (at, me, on) = (format!("dest-{name}"), name.clone(), name == now);
    let key = at.clone();
    right.push(icon_button(&key, &icons::MORE, &format!("More for {name}"), l).on_press(move |_: &mut App, tx: &mut rune::Tx| {
        let mut m = PopupMenu::new();
        if !on {
            m = m.item(PopupItem::new("use", "Send new sandboxes here"));
        }
        m = m
            .item(PopupItem::new("test", "Test it"))
            .item(PopupItem::new("fresh", "Bring its image up to date"))
            .separator()
            .item(PopupItem::new("rm", "Remove\u{2026}").destructive(true));
        let me = me.clone();
        tx.popup_menu(m, at.as_str(), move |s: &mut App, picked, _| {
            let of = json!({ "name": me });
            match picked {
                Some("use") => s.act("sandbox.default", of, "New sandboxes go there", &["dests"]),
                Some("test") => s.act("sandbox.dest.test", of, "It can make sandboxes", &["dests"]),
                Some("fresh") => s.act("sandbox.dest.refresh", of, "Up to date", &["dests"]),
                Some("rm") => {
                    let me = me.clone();
                    s.sure(
                        &format!("Remove {me}?"),
                        "wisp forgets it and its keys. Sandboxes still running there are deleted.",
                        "Remove",
                        move |s| {
                            s.act("sandbox.dest.remove", json!({ "name": me, "force": true }), "Removed", &["dests"]);
                        },
                    );
                }
                _ => {}
            }
        });
    }));
    line(&name, Some(ic(&icons::SHIELD, 20.0, l.t.mut_)), &name, &says.join(", "), right, l)
}

/// The kinds of place a sandbox can be made: picked first, then its own fields.
pub fn providers(app: &App, l: &Look) -> El {
    let mut c = col().w_full().gap(2.0);
    if let Some(say) = app.unread("providers") {
        c = c.child(quiet(&say, l));
    }
    for p in app.got("providers").get("providers").and_then(Value::as_array).into_iter().flatten() {
        let (m, id) = (p["meta"].clone(), s(&p["meta"], "id").to_owned());
        let found = p.get("detected").filter(|d| d.is_object()).cloned();
        let says = if m.get("local") == Some(&Value::Bool(true)) { "On this computer" } else { "Your own account" };
        let says = if found.is_some() { format!("{says}, found here") } else { says.to_owned() };
        c = c.child(
            line(&id, Some(ic(&icons::SHIELD, 20.0, l.t.mut_)), s(&m, "label"), &says, vec![ic(&icons::CHEV, 14.0, l.t.mut_)], l)
                .role("button")
                .focusable(true)
                .on_press(move |s: &mut App, tx: &mut rune::Tx| s.add_dest(&m, found.as_ref(), tx)),
        );
    }
    let foot = row().w_full().justify_end().mt(12.0).child(button("dest-no", "Cancel", false, l).on_press(|s: &mut App| s.card = None));
    super::desk::card("Where should sandboxes run?", 480.0, c.child(foot), |s| s.card = None, l)
}

impl App {
    fn add_dest(&mut self, m: &Value, found: Option<&Value>, tx: &mut rune::Tx) {
        self.card = None;
        let id = s(m, "id").to_owned();
        let kind = id.clone();
        let mut sheet = Sheet::new(&format!("Sandboxes on {}", s(m, "label")), "Add", move |s, v| {
            let mut a = v;
            a["provider"] = json!(kind);
            for k in ["config", "secrets"] {
                if a.get(k).is_none() {
                    a[k] = json!({});
                }
            }
            s.act("sandbox.dest.add", a, "Added. Set it up to use it", &["dests"]);
        })
        .with(field("name", "Name", Kind::Line).is(&id).must());
        for f in m.get("fields").and_then(Value::as_array).into_iter().flatten() {
            let secret = f.get("secret") == Some(&Value::Bool(true));
            let key = s(f, "key");
            let had = found
                .and_then(|d| d.pointer(&format!("/config/{key}")))
                .and_then(Value::as_str)
                .or_else(|| f.get("default").and_then(Value::as_str));
            let mut x = field(
                &format!("{}.{key}", if secret { "secrets" } else { "config" }),
                s(f, "label"),
                if secret { Kind::Secret } else { Kind::Line },
            )
            .hint(f.get("help").and_then(Value::as_str).unwrap_or_default());
            if let Some(v) = had {
                x = x.is(v);
            }
            if f.get("optional") != Some(&Value::Bool(true)) {
                x = x.must();
            }
            sheet = sheet.with(x);
        }
        self.open_sheet(sheet, tx);
    }
}

fn computer_menu(m: &Value, at: &str, tx: &mut rune::Tx) {
    let up = s(m, "state") == "online";
    let ssh = s(m, "transport") == "ssh";
    let mut p = PopupMenu::new().item(PopupItem::new("edit", "Edit\u{2026}"));
    if up {
        p = p
            .item(PopupItem::new("off", "Disconnect"))
            .item(PopupItem::new("agents", "Look for its agents again"))
            .separator()
            .item(PopupItem::new("restart", "Restart wisp there"))
            .item(PopupItem::new("stop", "Stop wisp there\u{2026}").destructive(true));
    } else {
        p = p.item(PopupItem::new("on", "Connect"));
    }
    p = p.separator().item(PopupItem::new("rm", if ssh { "Remove\u{2026}" } else { "Take it off your grid\u{2026}" }).destructive(true));
    let (m, id, name) = (m.clone(), s(m, "id").to_owned(), s(m, "name").to_owned());
    tx.popup_menu(p, at, move |s: &mut App, picked, tx| {
        let me = json!({ "id": id });
        match picked {
            Some("edit") => s.edit_computer(&m, tx),
            Some("on") => s.act("machines.connect", me, "", &LIST),
            Some("off") => s.act("machines.disconnect", me, "Disconnected", &LIST),
            Some("agents") => s.act("machines.recheckAgents", me, "Looked again", &LIST),
            Some("restart") => s.act("machines.stop", json!({ "id": id, "restart": true }), "It starts again", &LIST),
            Some("stop") => {
                s.sure(&format!("Stop wisp on {name}?"), "Tasks working there stop. Connecting starts it again.", "Stop", move |s| {
                    s.act("machines.stop", me.clone(), "Stopped", &LIST);
                });
            }
            Some("rm") => {
                let note = if ssh {
                    "Its tasks leave this list. Nothing on it is touched, and wisp keeps running there."
                } else {
                    "Your phone and other computers stop reaching it. wisp there keeps running."
                };
                s.sure(&format!("Remove {name}?"), note, "Remove", move |s| s.act("machines.remove", me.clone(), "Removed", &LIST));
            }
            _ => {}
        }
    });
}

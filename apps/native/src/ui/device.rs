//! A phone in the Preview tab: which one, its buttons, and its live screen or why there's none.

use rune::{El, PopupItem, PopupMenu, Tx, col, el, row, text};
use wisp_view::model::s;

use crate::member::all as list;

use super::{Look, button, ic, icon_button};
use crate::devices::Phase;
use crate::icons;
use crate::state::App;
use crate::theme;

/// The task's app, or a phone: what the tab shows, and a list of the rest.
pub fn target(app: &App, l: &Look) -> El {
    let now = app.device_of(&app.preview.task);
    let name = now.map_or("App", |id| app.device_named(id).map_or("Phone", |d| s(d, "name"))).to_owned();
    row()
        .key("target")
        .role("button")
        .label(format!("Showing: {name}"))
        .focusable(true)
        .h(l.tall(32.0))
        .pl(12.0)
        .pr(8.0)
        .gap(8.0)
        .center_y()
        .radius(theme::round(8.0))
        .fill(l.t.up)
        .hover_fill(l.t.hov)
        .shrink_by(0.0)
        .max_w(220.0)
        .child(ic(if now.is_some() { &icons::PHONE } else { &icons::APP }, 16.0, l.t.ink))
        .child(text(name).font(theme::row_b()).color(l.t.ink).truncate().shrink().min_w(0.0))
        .child(ic(&icons::CHEV, 12.0, l.t.mut_).rotate(std::f32::consts::FRAC_PI_2))
        .help("The app, or a phone or simulator")
        .on_press(pick)
}

fn pick(app: &mut App, tx: &mut Tx) {
    let now = app.device_of(&app.preview.task).unwrap_or_default().to_owned();
    // what's here is shown at once; the list is read again for the next time it opens
    app.read_devices();
    let mut m = PopupMenu::new().item(PopupItem::new("app", "The task's app").checked(now.is_empty())).separator();
    let note = |t: &str| PopupItem::new("none", t.to_owned()).enabled(false);
    match &app.devices.list {
        None if app.devices.bad.is_empty() => m = m.item(note("Looking for phones…")),
        None => m = m.item(note(&crate::plain::plain(&app.devices.bad))),
        Some(v) => {
            let (on, off): (Vec<_>, Vec<_>) = list(v, "devices").iter().partition(|d| s(d, "power") != "shutdown");
            let one = |d: &serde_json::Value, off: bool| {
                let name = if off { format!("{}, {}, off", s(d, "name"), s(d, "os")) } else { format!("{}, {}", s(d, "name"), s(d, "os")) };
                PopupItem::new(format!("d-{}", s(d, "id")), name).checked(s(d, "id") == now)
            };
            let gap = !on.is_empty() && !off.is_empty();
            m = on.iter().fold(m, |m, d| m.item(one(d, false)));
            if gap {
                m = m.separator();
            }
            m = off.iter().fold(m, |m, d| m.item(one(d, true)));
            if on.is_empty() && off.is_empty() {
                let hint = list(v, "hints").first().and_then(serde_json::Value::as_str).unwrap_or("No phone, simulator or emulator found");
                m = m.item(note(hint));
            }
        }
    }
    tx.popup_menu(m, "target", |s: &mut App, picked, _| match picked {
        Some("app") => s.pick_device(""),
        Some(p) => {
            if let Some(id) = p.strip_prefix("d-") {
                s.pick_device(id);
            }
        }
        None => {}
    });
}

pub fn bar(app: &App, l: &Look) -> El {
    let r = row().key("device-bar").w_full().h(32.0).gap(4.0).center_y().child(target(app, l)).child(el().grow(1.0));
    let Some(x) = app.devices.live.as_ref().filter(|x| x.phase == Phase::Live) else { return r };
    let mut r = r;
    if x.android {
        r = r.child(icon_button("dev-back", &icons::BACK, "Back", l).help("Back").on_press(|s: &mut App| s.device_control("back", "")));
    }
    r.child(icon_button("dev-home", &icons::HOME, "Home", l).help("Its Home button").on_press(|s: &mut App| s.device_control("home", "")))
        .child(icon_button("dev-turn", &icons::TURN, "Turn it", l).help("Turn it").on_press(|s: &mut App| s.turn_device()))
        .child(icon_button("dev-more", &icons::MORE, "More", l).help("Light or dark, a place, a push").on_press(
            |s: &mut App, tx: &mut Tx| {
                let done = s.notes_done(&s.preview.task);
                let mut m = PopupMenu::new()
                    .item(PopupItem::new("light", "Light"))
                    .item(PopupItem::new("dark", "Dark"))
                    .separator()
                    .item(PopupItem::new("location", "Set the location…"))
                    .item(PopupItem::new("push", "Send a test push…"))
                    .item(PopupItem::new("permission", "Permissions…"))
                    .item(PopupItem::new("url", "Open a link…"));
                if done > 0 {
                    m = m.separator().item(PopupItem::new("clear", "Clear answered notes"));
                }
                tx.popup_menu(m, "dev-more", |s: &mut App, picked, tx| match picked {
                    Some(v @ ("light" | "dark")) => s.device_control("appearance", v),
                    Some("clear") => s.clear_done(),
                    Some(v) => s.device_ask(v, tx),
                    None => {}
                });
            },
        ))
        .child(super::preview::tools(app, l))
}

pub fn screen(app: &App, l: &Look) -> El {
    let Some(x) = &app.devices.live else { return el() };
    if let (Phase::Live, Some(w)) = (x.phase, &x.web) {
        return el().key("device").grow(1.0).min_h(0.0).w_full().native_view(&w.slot).on_layout(|s: &mut App, _: [f32; 4]| {
            if let Some(w) = &s.waker {
                w();
            }
        });
    }
    let name = app.device_named(&x.id).map_or("the phone", |d| s(d, "name")).to_owned();
    let c = col().key("device-wait").w_full().pt(4.0).gap(12.0);
    if x.phase == Phase::Failed {
        let id = x.id.clone();
        return c
            .child(super::words("dev-bad", format!("{} can't be shown.", crate::settings::capital(&name)), theme::row_b(), l.t.ink))
            .child(super::words("dev-why", crate::plain::plain(&x.why), theme::row(), l.t.mut_).selectable(true))
            .child(row().child(button("dev-again", "Try again", false, l).on_press(move |s: &mut App| s.open_device(&id))));
    }
    let says = if x.phase == Phase::Booting { format!("Starting {name}. It takes up to a minute") } else { format!("Opening {name}") };
    c.child(row().h(32.0).gap(8.0).center_y().child(super::ring(12.0, l)).child(text(says).font(theme::row()).color(l.t.mut_)))
}

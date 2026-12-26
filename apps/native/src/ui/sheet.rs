//! A menu under a finger: a sheet at the bottom, near the thumb, with rows as tall as one and no keys beside them. What
//! has more in it opens in place of the rest, with the way back on top.

use rune::{El, PopupEntry, PopupMenu, Tx, col, el, row, text};

use super::{Look, ic};
use crate::icons;
use crate::state::App;
use crate::theme;

const ROW: f32 = 48.0;

/// How far its rows stretch past their top before it goes: about twice that for the finger.
const PULLED: f32 = 56.0;

/// The menu asked for, if there's one.
pub fn view(app: &App, l: &Look) -> Option<Vec<El>> {
    let req = app.menu.as_ref()?;
    let (menu, name) = inside(req.menu(), &app.menu_in);
    let mut rows =
        col().key("sheet-rows").w_full().px(8.0).pb(8.0).shrink().min_h(0.0).scroll(rune::ScrollSpec::default()).on_scroll_offset_state(
            |s: &mut App, at, tx| {
                // pulled on past their top, they take the sheet with them
                if at.source == rune::ScrollSource::Direct && at.offset[1] < -PULLED && s.menu.is_some() {
                    s.menu_does(None, tx);
                }
            },
        );
    if let Some(name) = name {
        rows = rows.child(
            line("sheet-back", l)
                .label(format!("Back from {name}"))
                .child(ic(&icons::BACK, 16.0, l.t.mut_))
                .child(text(name.to_owned()).font(theme::row_b()).color(l.t.ink).truncate())
                .on_press(|s: &mut App| drop(s.menu_in.pop())),
        );
    }
    let mut after = false;
    for (i, e) in menu.entries().iter().enumerate() {
        // a line parts two groups: never the first thing, nor two in a row
        let parts = matches!(e, PopupEntry::Separator);
        if parts && !after {
            continue;
        }
        after = !parts;
        rows = rows.child(match e {
            PopupEntry::Item(x) => {
                let id = x.id().to_owned();
                let c = if !x.is_enabled() {
                    l.t.mut_
                } else if x.is_destructive() {
                    l.t.bad
                } else {
                    l.t.ink
                };
                let on = x.is_checked() || menu.selected_id() == Some(x.id());
                let r = line(&format!("sheet-{}", x.id()), l)
                    .child(text(x.title().to_owned()).font(theme::row()).color(c).grow(1.0).min_w(0.0).truncate())
                    .children(on.then(|| ic(&icons::CHECK, 16.0, l.t.ink)));
                if x.is_enabled() { r.on_press(move |s: &mut App, tx: &mut Tx| s.menu_does(Some(&id), tx)) } else { r }
            }
            PopupEntry::Submenu { title, enabled, .. } => {
                let into = title.clone();
                let r = line(&format!("sheet-in-{i}"), l)
                    .child(
                        text(title.clone())
                            .font(theme::row())
                            .color(if *enabled { l.t.ink } else { l.t.mut_ })
                            .grow(1.0)
                            .min_w(0.0)
                            .truncate(),
                    )
                    .child(ic(&icons::CHEV, 14.0, l.t.mut_));
                if *enabled { r.on_press(move |s: &mut App| s.menu_in.push(into.clone())) } else { r }
            }
            _ => el().w_full().h(1.0).my(8.0).shrink_by(0.0).fill(l.t.line),
        });
    }
    Some(around(app, &format!("sheet-{}", app.menu_in.len()), rows, |s, tx| s.menu_does(None, tx), l))
}

/// The sheet itself, and what's dimmed behind it: a press there closes it.
pub fn around(app: &App, key: &str, rows: El, close: impl Fn(&mut App, &mut Tx) + 'static, l: &Look) -> Vec<El> {
    let w = (l.width - 16.0).min(480.0);
    let close: super::slide::Close = std::rc::Rc::new(close);
    let sheet = col()
        .key(key.to_owned())
        .role("menu")
        .w(w)
        .max_h((l.height - l.top - l.bottom) * 0.72)
        .radius(theme::round(16.0))
        .fill(l.t.bg)
        .shadow(8.0, 32.0, l.t.shade);
    let sheet = super::slide::down(app, sheet, std::rc::Rc::clone(&close), l).child(rows);
    let at = col()
        .key("sheet-at")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .items_center()
        .px(8.0)
        .pb(l.bottom + 8.0)
        .child(el().grow(1.0))
        .child(sheet);
    let veil = el()
        .key("sheet-veil")
        .label("Close")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .fill(rune::Color::BLACK.alpha(0.45))
        .on_press(move |s: &mut App, tx: &mut Tx| close(s, tx));
    // the page behind is out of reach while it's open, for who listens to it too
    let over = super::holds(el().key("sheet-over")).role("dialog").label("Menu").absolute(0.0, 0.0).w_full().h_full();
    vec![over.child(app.slide.sheet.dims(veil)).child(at)]
}

/// The menu you're in: the one asked for, or one it holds.
fn inside<'a>(mut m: &'a PopupMenu, way: &'a [String]) -> (&'a PopupMenu, Option<&'a str>) {
    let mut name = None;
    for step in way {
        let next = m.entries().iter().find_map(|e| match e {
            PopupEntry::Submenu { title, menu, .. } if title == step => Some(menu),
            _ => None,
        });
        let Some(next) = next else { break };
        (m, name) = (next, Some(step.as_str()));
    }
    (m, name)
}

pub fn line(key: &str, l: &Look) -> El {
    row()
        .key(key)
        .role("menuitem")
        .focusable(true)
        .w_full()
        .min_h(ROW)
        .px(12.0)
        .gap(12.0)
        .center_y()
        .radius(theme::round(8.0))
        .my(1.0)
        .hover_fill(l.t.hov)
        .shrink_by(0.0)
}

impl App {
    /// The menu is answered: what was picked, or nothing.
    pub fn menu_does(&mut self, picked: Option<&str>, tx: &mut Tx) {
        self.menu = None;
        self.menu_in.clear();
        tx.resolve_popup_menu(picked);
    }
}

#[cfg(test)]
mod tests {
    use rune::{PopupItem, PopupMenu};

    #[test]
    fn a_menu_in_a_menu_opens_in_its_place() {
        let m = PopupMenu::new().item(PopupItem::new("a", "A")).submenu("Copy", PopupMenu::new().item(PopupItem::new("b", "Title")));
        let at = |way: &[&str]| {
            let way: Vec<String> = way.iter().map(|w| (*w).to_owned()).collect();
            let (m, name) = super::inside(&m, &way);
            (m.entries().len(), m.find("a").is_some(), name.map(str::to_owned))
        };
        assert_eq!(at(&[]), (2, true, None));
        assert_eq!(at(&["Copy"]), (1, false, Some("Copy".to_owned())));
        // a way that isn't there any more: as far as it goes
        assert_eq!(at(&["Gone", "Copy"]), (2, true, None));
    }
}

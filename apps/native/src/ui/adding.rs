//! Adding a project: one box for a folder or a repo, and what it could be under it.

use rune::{El, col, el, row, text, text_input};

use super::desk::card;
use super::{Look, button, ic, words};
use crate::icons;
use crate::state::App;
use crate::theme;

pub fn view(app: &App, l: &Look) -> El {
    let a = &app.find_dir;
    let busy = a.busy.is_some();
    let input = row()
        .w_full()
        .h(40.0)
        .px(12.0)
        .gap(12.0)
        .center_y()
        .radius(theme::round(8.0))
        .fill(l.t.up)
        .child(ic(&icons::FOLDER, 16.0, l.t.mut_))
        .child(
            text_input(&a.q, theme::body())
                .key("adding")
                .label("Folder or repo")
                .placeholder("~/code/shop, or github.com/acme/shop", l.t.mut_)
                .color(l.t.ink)
                .grow(1.0)
                .on_edit_opt(|s: &mut App| Some(&mut s.find_dir.q))
                .on_input_change(|s: &mut App, _: &mut rune::Tx| s.adding_typed()),
        );
    let mut c = col().w_full().gap(12.0).child(input);
    if !a.bad.is_empty() {
        c = c.child(words("bad", a.bad.clone(), theme::row(), l.t.bad));
    }
    let offers = app.adding_offers();
    if !offers.is_empty() && !busy {
        let mut list = col().key("offers").w_full().max_h(300.0).scroll(rune::ScrollSpec::default());
        let mut repos = false;
        for (i, o) in offers.iter().enumerate() {
            if o.repo && !repos {
                repos = true;
                list = list
                    .child(text("On GitHub").font(theme::small_b()).color(l.t.mut_).px(12.0).pt(if i > 0 { 12.0 } else { 0.0 }).pb(4.0));
            }
            let what = o.what.clone();
            let mut r = row()
                .key(format!("add-{i}"))
                .role("button")
                .label(o.name.clone())
                .w_full()
                .h(l.tall(32.0))
                .shrink_by(0.0)
                .px(12.0)
                .gap(12.0)
                .center_y()
                .radius(theme::round(8.0))
                .my(1.0)
                .hover_fill(l.t.hov)
                .child(ic(if o.repo { &icons::BRANCH } else { &icons::FOLDER }, 16.0, l.t.mut_))
                .child(text(o.name.clone()).font(theme::row()).color(l.t.ink).max_w(260.0).truncate())
                .child(text(o.under.clone()).font(theme::small()).color(l.t.mut_).grow(1.0).min_w(0.0).truncate());
            if i == a.at {
                r = r.fill(l.t.hov);
            }
            list = list.child(r.on_press(move |s: &mut App| s.add_project(&what)));
        }
        c = c.child(list);
    }
    let mut foot = row().w_full().gap(8.0).center_y();
    if app.is_here_now() {
        foot = foot.child(
            super::desk::act("choose", "Choose a folder", l).ml(-8.0).on_press(|_: &mut App, tx: &mut rune::Tx| App::choose_folder(tx)),
        );
    }
    foot = foot.child(el().grow(1.0));
    if let Some(what) = &a.busy {
        let say = if crate::projects::is_repo(what) { "Cloning it" } else { "Adding it" };
        foot = foot.child(super::ring(13.0, l)).child(text(say).font(theme::row()).color(l.t.mut_));
    }
    foot = foot.child(button("add-no", "Cancel", false, l).on_press(|s: &mut App| s.card = None));
    let go = button("add-go", "Add", true, l);
    foot = foot.child(if busy || a.q.text.trim().is_empty() { go.opacity(0.5) } else { go.on_press(|s: &mut App| s.enter_adding(false)) });
    card("Add a project", 560.0, c.child(foot), |s: &mut App| s.card = None, l)
}

//! The form over a page, and the lines every settings-like page is made of.

use rune::{El, col, el, row, text, text_input};

use super::{Look, button, words};
use crate::desk::{Field, Kind, Sheet};
use crate::goes::Goes;
use crate::icons;
use crate::state::{App, Pop};
use crate::theme;

/// A thing with a name, what's known about it, and what you can do with it at its end.
#[must_use]
pub fn line(key: &str, mark: Option<El>, title: &str, under: &str, right: Vec<El>, l: &Look) -> El {
    let mut names = col().grow(1.0).min_w(0.0).child(text(title.to_owned()).font(theme::row_b()).color(l.t.ink).truncate());
    if !under.is_empty() {
        names = names.child(text(under.to_owned()).font(theme::row()).color(l.t.mut_).wrap().max_lines(8).w_full());
    }
    // a phone has no room for both: what you can press goes under what it says
    let mut right: Vec<El> = right.into_iter().map(|x| x.shrink_by(0.0)).collect();
    let stacked = stacks(right.len(), under, l);
    if stacked {
        names = names.child(row().w_full().gap(8.0).mt(4.0).center_y().justify_end().children(std::mem::take(&mut right)));
    }
    let r = row();
    let r = if stacked { r.items_start() } else { r.center_y() };
    r.key(format!("line-{key}"))
        .px(12.0)
        .mx(-12.0)
        .py(8.0)
        .gap(12.0)
        .radius(theme::round(8.0))
        .my(1.0)
        .hover_fill(l.t.up)
        .children(mark)
        .child(names)
        .children(right)
}

/// Whether what you can press goes under the words, not beside them.
#[must_use]
pub fn stacks(n: usize, under: &str, l: &Look) -> bool {
    // what's left for the words beside two of them, by their letters
    #[allow(clippy::cast_precision_loss)] // a line of words
    let tight = under.chars().count() as f32 * 7.6 > l.width - 210.0;
    // three have a line of their own whatever it says, so a list of them lines up
    l.phone && (n > 2 || n > 1 && (tight || l.width < 360.0))
}

/// [`act`] as the first of a line's: under the words it starts where they do.
pub fn first_act(key: &str, name: &str, n: usize, under: &str, l: &Look) -> El {
    act(key, name, l).ml(if stacks(n, under, l) { -8.0 } else { 0.0 })
}

/// A plain sentence where a list would be.
#[must_use]
pub fn quiet(say: &str, l: &Look) -> El {
    words("quiet", say, theme::row(), l.t.mut_).py(8.0)
}

/// Where a list would be: that it's coming, why it couldn't be read and a way to ask again, or that there's nothing.
#[must_use]
pub fn instead(app: &App, key: &str, none: &str, l: &Look) -> Vec<El> {
    let Some(say) = app.unread(key) else { return vec![quiet(none, l)] };
    vec![unread(app, key, &say, l)]
}

/// Why a read isn't here: it's on its way, or it failed, with a way to ask again.
pub fn unread(app: &App, key: &str, say: &str, l: &Look) -> El {
    if app.reads.get(key).is_none_or(|r| r.v.is_some() || r.bad.is_empty()) {
        return quiet(say, l);
    }
    let of = [key.to_owned()];
    col()
        .w_full()
        .child(super::warned("quiet", format!("This couldn\u{2019}t be read. {say}"), l).py(8.0))
        .child(again(&format!("try-{key}"), l).on_press(move |s: &mut App| s.reread(&of)))
}

/// Try again, under the words that say what failed.
pub fn again(key: &str, l: &Look) -> El {
    act(key, "Try again", l).ml(16.0).self_start()
}

/// A page of which nothing could be read: why, once, and one way to ask for all of it.
pub fn unread_all(app: &App, keys: &[&str], l: &Look) -> El {
    let say = keys.iter().find_map(|k| app.unread(k)).unwrap_or_default();
    let of: Vec<String> = keys.iter().map(|k| (*k).to_owned()).collect();
    col()
        .w_full()
        .mt(16.0)
        .child(super::warned("quiet", format!("This couldn\u{2019}t be read. {say}"), l).py(8.0))
        .child(again("try-all", l).on_press(move |s: &mut App| s.reread(&of)))
}

/// Something small to press at the end of a line.
#[must_use]
pub fn act(key: &str, name: &str, l: &Look) -> El {
    text(name.to_owned())
        .key(key.to_owned())
        .role("button")
        .focusable(true)
        .font(theme::row())
        .color(l.t.mut_)
        .min_w(l.tall(0.0))
        .px(8.0)
        .py(if l.finger { 12.0 } else { 6.0 })
        .radius(theme::round(8.0))
        .hover_fill(l.t.hov)
        .nowrap()
}

/// A section with something to press beside its name.
#[must_use]
pub fn part(title: &str, right: Vec<El>, rows: Vec<El>, l: &Look) -> El {
    col()
        .key(title.to_owned())
        .w_full()
        .mt(32.0)
        .child(
            row()
                .w_full()
                .min_h(32.0)
                .gap(6.0)
                .center_y()
                // what doesn't fit beside the name goes under it
                .flex_wrap()
                .child(text(title.to_owned()).font(theme::small_b()).color(l.t.mut_).grow(1.0))
                .children(right),
        )
        .children(rows)
}

/// A long list by its first few, with the rest a press away.
#[must_use]
pub fn few(app: &App, name: &str, mut rows: Vec<El>, at_first: usize, l: &Look) -> Vec<El> {
    let n = rows.len();
    // one more line isn't worth a button
    if n <= at_first + 1 {
        return rows;
    }
    let all = app.longer.contains(name);
    if !all {
        rows.truncate(at_first);
    }
    let me = name.to_owned();
    let says = if all { "Show fewer".to_owned() } else { format!("Show all {n}") };
    rows.push(act(&format!("all-{name}"), &says, l).ml(-8.0).mt(4.0).self_start().on_press(move |s: &mut App| {
        if !s.longer.remove(&me) {
            s.longer.insert(me.clone());
        }
    }));
    rows
}

/// How much of something is gone, as a bar.
#[must_use]
pub fn meter(part_gone: f32, l: &Look) -> El {
    let p = part_gone.clamp(0.0, 1.0);
    let c = if p >= 0.9 {
        l.t.bad
    } else if p >= 0.7 {
        l.t.ask
    } else {
        l.t.run
    };
    el().w_full().h(6.0).radius(3.0).fill(l.t.line).child(el().w_frac(p).h(6.0).radius(3.0).fill(c))
}

/// Less room than this over the keyboard, and a title, a field and the buttons don't fit one under the other.
const LOW: f32 = 280.0;

fn wrong(s: &Sheet, l: &Look) -> El {
    super::wrong_in("sheet-bad", s.complaint(), 4, l)
}

/// What's dimmed behind a form.
fn veil() -> El {
    el().key("sheet-veil")
        .label("Close")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .fill(rune::Color::BLACK.alpha(0.3))
        .cursor(rune::Cursor::Default)
        .on_press(|s: &mut App| {
            // words typed into a form aren't lost to a press beside it
            if s.sheet.as_ref().is_some_and(|x| x.fields.is_empty()) {
                s.shut_sheet();
            }
        })
}

pub fn view(app: &App, s: &Sheet, l: &Look) -> El {
    let mut c = col().key("sheet-in").w_full().gap(16.0);
    if !s.note.is_empty() {
        c = c.child(words("note", s.note.clone(), theme::row(), l.t.mut_).selectable(true));
    }
    if !s.code.is_empty() {
        c = c.child(
            text(s.code.clone())
                .key("code")
                .font(theme::CODE)
                .color(l.t.ink)
                .wrap()
                .w_full()
                .selectable(true)
                .px(12.0)
                .py(8.0)
                .radius(theme::round(8.0))
                .fill(l.t.up),
        );
    }
    for (i, f) in s.fields.iter().enumerate().filter(|(_, f)| s.asks(f)) {
        let next = s.fields.iter().skip(i + 1).find(|x| cfg!(phone) && s.asks(x) && x.kind.is_typed());
        c = c.child(one(app, i, f, next.map(|x| format!("f-{}", x.id)), l));
    }
    // under what scrolls, so it's seen from any field
    let says = s.says.as_ref().map(|f| f(app, &s.typed())).filter(|x| !x.is_empty() && s.complaint().is_empty());
    let says = says.map(|x| el().w_full().px(20.0).pt(12.0).child(words("says", x, theme::row(), l.t.mut_)));
    let go = if s.danger {
        super::pressable("sheet-go", &s.go, true, l).fill(l.t.bad).child(text(s.go.clone()).font(theme::row_b()).color(l.t.bg))
    } else {
        button("sheet-go", if s.busy { "One moment" } else { &s.go }, true, l)
    };
    let also = s.also.as_ref().filter(|_| !s.busy).map(|(name, does)| {
        let does = does.clone();
        act("sheet-also", name, l).ml(-8.0).on_press(move |s: &mut App| does(s))
    });
    // three buttons don't fit a phone: the third has a line of its own
    let (own, also) = if l.phone { (also, None) } else { (None, also) };
    // a phone on its side with its keyboard up: the buttons go beside the title, so a field has room under them
    let low = l.height - l.top - l.bottom < LOW;
    let top = if low { 8.0 } else { l.top };
    let title = text(s.title.clone()).font(theme::head()).color(l.t.ink);
    let (title, beside) = if low { (None, title.truncate()) } else { (Some(title.wrap().w_full().px(20.0).pt(20.0).pb(12.0)), el()) };
    let foot = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .children(also)
        .child(beside.grow(1.0).min_w(0.0))
        .children((!s.go.is_empty()).then(|| button("sheet-no", "Cancel", false, l).on_press(|s: &mut App| s.shut_sheet())))
        .child(if s.go.is_empty() {
            button("sheet-no", "Close", false, l).on_press(|s: &mut App| s.shut_sheet())
        } else {
            go.on_press(|s: &mut App| s.send_sheet())
        });
    let card = col()
        .key("sheet")
        .role("dialog")
        .label(s.title.clone())
        .w(if s.fields.is_empty() { 440.0 } else { 520.0 })
        .max_w(l.width - 32.0)
        .max_h(if low { l.height - top - l.bottom - 8.0 } else { (l.height - 80.0).min(l.height - l.top - l.bottom - 24.0) })
        .radius(theme::round(12.0))
        .fill(l.t.bg)
        .border(1.0, l.t.line)
        .shadow(16.0, 60.0, l.t.shade)
        .hit()
        .children(title)
        .children(low.then(|| foot.clone().px(20.0).pt(8.0)))
        .child(
            col()
                .key("sheet-body")
                .w_full()
                .shrink()
                .min_h(0.0)
                .px(20.0)
                .pb(if low { 8.0 } else { 0.0 })
                .scroll(rune::ScrollSpec::default())
                .child(c),
        )
        .children(says)
        .children((!s.complaint().is_empty()).then(|| col().w_full().px(20.0).pt(12.0).child(wrong(s, l).w_full())))
        .children(own.map(|b| row().w_full().px(20.0).pt(12.0).child(b)))
        .children((!low).then(|| foot.px(20.0).pt(12.0).pb(20.0)));
    super::holds(el().key("sheet-over"))
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .pt(top)
        .pb(l.bottom)
        .center()
        .child(veil())
        .child(card)
        .children(list(app, l))
}

/// The list one of its fields opened, over the form.
fn list(app: &App, l: &Look) -> Vec<El> {
    let Some(p) = app.pop.filter(|_| app.field_for().is_some()) else { return Vec::new() };
    vec![super::scrim(App::close_pop), super::picker::view(app, p, None, l)]
}

/// A box over the page with something of its own in it.
pub fn card(title: &str, w: f32, inner: El, close: impl Fn(&mut App) + 'static, l: &Look) -> El {
    super::holds(el().key("card-over"))
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .center()
        .child(
            el().key("card-veil")
                .label("Close")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .fill(rune::Color::BLACK.alpha(0.3))
                .cursor(rune::Cursor::Default)
                .on_press(move |s: &mut App| close(s)),
        )
        .child(
            col()
                .key("card")
                .role("dialog")
                .label(title.to_owned())
                .w(w)
                .max_w(l.width - 32.0)
                .max_h(l.height - 80.0)
                .radius(theme::round(12.0))
                .fill(l.t.bg)
                .border(1.0, l.t.line)
                .shadow(16.0, 60.0, l.t.shade)
                .hit()
                .child(text(title.to_owned()).font(theme::head()).color(l.t.ink).wrap().w_full().px(20.0).pt(20.0).pb(12.0))
                .child(
                    col().key("card-body").w_full().shrink().min_h(0.0).px(20.0).pb(20.0).scroll(rune::ScrollSpec::default()).child(inner),
                ),
        )
}

/// How many letters of choices stand side by side; more go in a menu.
const ONE_LINE: usize = 46;

fn at(s: &mut App, i: usize) -> Option<&mut Field> {
    s.sheet.as_mut().and_then(|x| x.fields.get_mut(i))
}

/// A field that opens one of the prompt box's own lists, saying what it is now.
fn opens(app: &App, key: &str, f: &Field, l: &Look) -> Option<El> {
    let now = f.text.text.as_str();
    let (pop, mark, says) = match &f.kind {
        Kind::Run(r) => {
            let p = crate::goes::run_from(now);
            (Pop::Agent, super::picker::face_of(&p.agent, l), app.run_named(&p, &r.usual))
        }
        Kind::Mode(usual) => {
            let says = if now.is_empty() && !usual.is_empty() { usual.as_str() } else { super::prompt::mode_name(now) };
            (Pop::Mode, Some((&icons::SHIELD, l.t.mut_)), says.to_owned())
        }
        Kind::Place(p) => {
            let i = if matches!(now, "" | "here") { &icons::PC } else { &icons::CLOUD };
            (Pop::Place, Some((i, l.t.mut_)), app.spot_said(now, p))
        }
        _ => return None,
    };
    let (to, heard) = (Goes::Field(f.id.clone()), format!("{}: {says}", f.name));
    let b = super::settings::shown(&format!("set-{key}"), mark, says, l).label(heard);
    Some(b.on_press(move |s: &mut App, tx: &mut rune::Tx| s.open_for(to.clone(), pop, tx)))
}

/// A field's name and what it is on one line.
fn beside(f: &Field, pick: El, l: &Look) -> El {
    col()
        .key(format!("w-{}", f.id))
        .w_full()
        .gap(6.0)
        .child(
            row()
                .w_full()
                .gap(16.0)
                .center_y()
                .child(text(f.name.clone()).font(theme::row()).color(l.t.ink).grow(1.0).shrink_by(0.0).nowrap())
                .child(pick),
        )
        .children((!f.hint.is_empty()).then(|| words("hint", f.hint.clone(), theme::small(), l.t.mut_)))
}

/// `next`: the field Enter goes to on a phone, whose keyboard covers the button.
fn one(app: &App, i: usize, f: &Field, next: Option<String>, l: &Look) -> El {
    let key = format!("f-{}", f.id);
    if f.kind == Kind::Switch {
        return row()
            .w_full()
            .gap(20.0)
            .center_y()
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .child(text(f.name.clone()).font(theme::row()).color(l.t.ink).wrap())
                    .children((!f.hint.is_empty()).then(|| words("hint", f.hint.clone(), theme::small(), l.t.mut_))),
            )
            .child(super::settings::switch(&key, &f.name, f.on, l).on_press(move |s: &mut App| {
                if let Some(f) = at(s, i) {
                    f.on = !f.on;
                }
            }));
    }
    if let Kind::Pick(list) = &f.kind {
        // its name and what it is on one line; more choices than fit beside it are a menu
        let set = move |s: &mut App, v: &str| {
            if let Some(f) = at(s, i) {
                f.text = rune::TextEdit::new(v);
            }
        };
        if f.id == "voice" {
            let set = move |s: &mut App, v: &str| {
                set(s, v);
                s.try_voice(v);
            };
            return beside(f, super::voices::choose(app, &key, list.clone(), &f.text.text, l, set), l);
        }
        let room = if l.phone { ONE_LINE / 2 } else { ONE_LINE };
        let pick = if list.iter().map(|x| x.1.chars().count() + 4).sum::<usize>() > room {
            super::settings::chooses(&key, list.clone(), &f.text.text, l, set)
        } else {
            super::settings::segments(&key, list, &f.text.text, l, set)
        };
        return beside(f, pick, l);
    }
    if let Some(opens) = opens(app, &key, f, l) {
        return beside(f, opens, l);
    }
    let c = col()
        .key(format!("w-{}", f.id))
        .w_full()
        .gap(6.0)
        .children((!f.name.is_empty()).then(|| text(f.name.clone()).font(theme::small_b()).color(l.t.mut_)));
    let last = next.is_none();
    let many = matches!(f.kind, Kind::Area | Kind::List);
    let mut t = text_input(&f.text, theme::row())
        .key(key)
        .label(f.name.clone())
        .placeholder(f.hint.clone(), l.t.mut_)
        .color(l.t.ink)
        .w_full()
        .on_edit_opt(move |s: &mut App| at(s, i).map(|f| &mut f.text));
    t = if many {
        t.wrap().min_h(80.0)
    } else {
        t.single_line().py(2.0).select_all_on_focus(true).on_submit(move |s: &mut App, tx: &mut rune::Tx| match next.clone() {
            Some(key) => tx.focus(key, true),
            None => s.send_sheet(),
        })
    };
    if cfg!(phone) && !many {
        t = t.enter_key_hint(if last { rune::EnterKeyHint::Go } else { rune::EnterKeyHint::Next });
    }
    if f.kind == Kind::Address {
        let mode = if f.hint.contains('@') { rune::InputMode::Email } else { rune::InputMode::Url };
        t = t.input_mode(mode).autocapitalize(rune::Autocapitalize::None).autocorrect(false);
    }
    if f.kind == Kind::Secret {
        t = t.secure();
    }
    c.child(el().w_full().px(12.0).py(8.0).radius(theme::round(8.0)).fill(l.t.up).child(if many {
        super::tall(&format!("box-{i}"), 260.0, t)
    } else {
        t
    }))
    .children((!f.under.is_empty()).then(|| words("under", f.under.clone(), theme::small(), l.t.mut_)))
}

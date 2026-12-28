//! A secret an agent asks for: the line over the prompt box, what became of it, and 1Password's items to pick from.

use rune::{El, col, row, text, text_input};
use serde_json::Value;
use wisp_view::model::s;

use super::desk::card;
use super::{Look, button, ic, icon_button, words};
use crate::icons;
use crate::state::{App, Turn};
use crate::theme;
use crate::vault::To;

/// Waiting for you, over the prompt box: the agent stands still until you say.
pub fn asks(app: &App, id: &str, l: &Look) -> Vec<El> {
    let name = app.task(id).map_or_else(String::new, |t| app.named(s(t, "agent"), "").0);
    let one = |r: Value| {
        let (task, task2, me, r2) = (id.to_owned(), id.to_owned(), s(&r, "id").to_owned(), r.clone());
        let head = row()
            .w_full()
            .gap(8.0)
            .center_y()
            .child(text(format!("{name} asks for")).font(theme::row_b()).color(l.t.ink).nowrap())
            .child(text(s(&r, "name").to_owned()).font(theme::CODE).color(l.t.ink).truncate().min_w(0.0));
        let said = col().grow(1.0).min_w(0.0).gap(4.0).child(head).children(
            (!s(&r, "reason").is_empty())
                .then(|| text(s(&r, "reason").to_owned()).font(theme::small()).color(l.t.mut_).wrap().max_lines(3)),
        );
        let no = me.clone();
        let acts = row()
            .gap(8.0)
            .shrink_by(0.0)
            .child(button("secret-no", "Don't", false, l).fill(l.t.hov).on_press(move |s: &mut App| s.refuse_secret(&task2, &no)))
            .child(button("secret-yes", "Answer", true, l).on_press(move |s: &mut App, tx: &mut rune::Tx| s.answer_secret(&task, &r2, tx)));
        // its name is what you say yes to: on a phone it has the line to itself
        let c = if l.phone {
            col().pt(12.0).pb(8.0).child(said.w_full()).child(acts.self_end())
        } else {
            row().center_y().py(8.0).child(said).child(acts)
        };
        c.key(format!("secret-{me}")).w_full().pl(16.0).pr(8.0).mb(6.0).gap(8.0).radius(theme::round(12.0)).fill(l.t.up)
    };
    app.asked_secrets(id).into_iter().filter(|r| s(r, "state") == "waiting" && !app.answered.contains(s(r, "id"))).map(one).collect()
}

/// What became of one, in words.
fn became(r: &Value) -> Option<String> {
    let name = s(r, "name");
    Some(match (s(r, "state"), s(r, "source"), s(r, "item")) {
        ("provided", "typed" | "", _) => format!("You gave it {name}"),
        ("provided", _, "") => format!("You gave it {name}, from 1Password"),
        ("provided", _, item) => format!("You gave it {name}, from {item} in 1Password"),
        ("declined", ..) => format!("You didn't give it {name}"),
        ("gone", ..) => format!("It stopped before you answered about {name}"),
        _ => return None,
    })
}

/// The ones a turn asked for and got an answer to.
pub fn answered(app: &App, id: &str, turn: &Turn, l: &Look) -> Vec<El> {
    let asked = app.asked_secrets(id);
    if asked.is_empty() {
        return Vec::new();
    }
    let next = app.turns_of(id).iter().filter(|t| t.idx > turn.idx).map(|t| t.by.at).min().unwrap_or(i64::MAX);
    let mine = |r: &&Value| (turn.by.at..next).contains(&r.get("at").and_then(Value::as_i64).unwrap_or(0));
    let line = |r: &Value| {
        let mark = row().size(16.0, 16.0).center().child(ic(&icons::SHIELD, 14.0, l.t.mut_));
        let said = became(r)?;
        Some(
            row()
                .key(format!("gave-{}", s(r, "id")))
                .h(28.0)
                .gap(8.0)
                .center_y()
                .child(mark)
                .child(text(said).font(theme::row()).color(l.t.mut_).truncate()),
        )
    };
    asked.iter().filter(mine).filter_map(line).collect()
}

/// 1Password, a step at a time: a vault, an item, a field.
pub fn pick(app: &App, l: &Look) -> El {
    let Some(p) = &app.picking else { return rune::el() };
    let title = match &p.to {
        To::Ask(_, _, name) | To::Keep(name) => format!("{name} from 1Password"),
    };
    let (hint, none) = match (&p.vault, &p.item) {
        (None, _) => ("Find a vault", "No vaults"),
        (_, None) => ("Find an item", "Nothing in this vault"),
        _ => ("Find a field", "This item has no fields"),
    };
    let mut c = col().key("vault-rows").w_full();
    match app.secret_choices() {
        Err(say) => c = c.child(words("wait", say, theme::row(), l.t.mut_).px(12.0).py(8.0)),
        Ok(list) if list.is_empty() => {
            let say = if p.q.text.trim().is_empty() { none } else { "Nothing by that name" };
            c = c.child(words("none", say.to_owned(), theme::row(), l.t.mut_).px(12.0).py(8.0));
        }
        Ok(list) => {
            for (i, x) in list.into_iter().enumerate() {
                let r = row()
                    .key(format!("choice-{i}"))
                    .role("option")
                    .label(x.name.clone())
                    .w_full()
                    .h(l.tall(32.0))
                    .shrink_by(0.0)
                    .px(12.0)
                    .gap(8.0)
                    .center_y()
                    .radius(theme::round(8.0))
                    .fill(if i == p.at { l.t.up } else { rune::Color::TRANSPARENT })
                    .my(1.0)
                    .hover_fill(l.t.hov)
                    .child(text(x.name).font(theme::row()).color(l.t.ink).truncate().grow(1.0).min_w(0.0))
                    .child(text(x.says).font(theme::small()).color(l.t.mut_).nowrap());
                let r = if p.item.is_none() { r.child(ic(&icons::CHEV, 14.0, l.t.mut_)) } else { r };
                c = c.child(r.on_press(move |s: &mut App| s.choose_secret(i)));
            }
        }
    }
    let find = row()
        .w_full()
        .h(l.tall(36.0))
        .px(12.0)
        .gap(8.0)
        .center_y()
        .radius(theme::round(8.0))
        .fill(l.t.up)
        .child(ic(&icons::SEARCH, 16.0, l.t.mut_))
        .child(
            text_input(&p.q, theme::row())
                .single_line()
                .key("vault-q")
                .label(hint)
                .placeholder(hint, l.t.mut_)
                .color(l.t.ink)
                .grow(1.0)
                .on_edit_opt(|s: &mut App| s.picking.as_mut().map(|p| &mut p.q))
                .on_input_change(|s: &mut App, _: &mut rune::Tx| {
                    if let Some(p) = &mut s.picking {
                        p.at = 0;
                    }
                }),
        );
    let mut body = col().w_full().gap(8.0);
    if let Some((_, v)) = &p.vault {
        let way = p.item.as_ref().map_or_else(|| v.clone(), |i| format!("{v} / {}", i.1));
        body = body.child(
            row()
                .w_full()
                .gap(6.0)
                .center_y()
                .child(icon_button("vault-back", &icons::BACK, "Back", l).on_press(|s: &mut App| {
                    s.secret_back();
                }))
                .child(text(way).font(theme::row()).color(l.t.mut_).truncate()),
        );
    }
    body = body.child(find).child(
        col()
            .key("vault-list")
            .w_full()
            .min_h(108.0)
            .max_h((l.height - 330.0).clamp(150.0, 320.0))
            .scroll(rune::ScrollSpec::default())
            .child(c),
    );
    if p.busy || !p.bad.is_empty() {
        body = body.child(if p.busy {
            words("vault-said", "One moment", theme::row(), l.t.mut_)
        } else {
            super::wrong("vault-said", p.bad.clone(), l)
        });
    }
    card(&title, 460.0, body, |s| (s.picking, s.card) = (None, None), l)
}

#[cfg(test)]
mod tests {
    use super::became;
    use serde_json::json;

    #[test]
    fn an_answered_request_says_what_you_did_and_never_its_value() {
        let r = |state: &str, source: &str, item: &str| json!({ "name": "KEY", "state": state, "source": source, "item": item });
        assert_eq!(became(&r("provided", "typed", "")).as_deref(), Some("You gave it KEY"));
        assert_eq!(became(&r("provided", "1password", "Vercel")).as_deref(), Some("You gave it KEY, from Vercel in 1Password"));
        assert_eq!(became(&r("waiting", "", "")), None);
    }
}

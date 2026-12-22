//! The parts of Settings that are more than switches: the things they look after, over their options.

use rune::{El, text};
use serde_json::{Value, json};
use wisp_view::model::s;

use super::desk::part;
use super::settings::{segments, setting};
use super::{Look, button};
use crate::settings::Part;
use crate::state::App;
use crate::theme;

pub fn view(app: &App, p: Part, l: &Look) -> Vec<El> {
    match p {
        Part::General => general(app, l),
        _ => Vec::new(),
    }
}

impl App {
    pub fn ask_part(&mut self, p: Part) {
        if p == Part::General {
            self.read("update", "update.view", json!({}));
        }
    }
}

fn general(app: &App, l: &Look) -> Vec<El> {
    let look = match app.dark {
        None => "",
        Some(true) => "dark",
        Some(false) => "light",
    };
    let looks = [("", "System"), ("light", "Light"), ("dark", "Dark")].map(|(a, b)| (a.to_owned(), b.to_owned()));
    let theme_row = segments("look", &looks, look, l, |s: &mut App, v: &str| {
        s.dark = match v {
            "dark" => Some(true),
            "light" => Some(false),
            _ => None,
        };
        s.keep();
    });
    let u = app.got("update");
    let (now, new) = (s(u, "current"), s(u, "latest"));
    let (says, act) = match (s(u, "status"), u.get("available") == Some(&Value::Bool(true))) {
        ("installing", _) => ("Installing".to_owned(), None),
        (_, true) => {
            (format!("Version {new} is out. This is {now}"), Some(("Update", "update.install", "Updating wisp. It starts again by itself")))
        }
        _ if now.is_empty() => ("One moment".to_owned(), None),
        _ => (format!("Version {now}, the newest"), Some(("Look again", "update.check", ""))),
    };
    let bad = s(u, "error");
    let says = if bad.is_empty() { says } else { format!("{says}. {bad}") };
    let update = act.map_or_else(
        || text(""),
        |(name, cmd, said)| button("update", name, false, l).on_press(move |s: &mut App| s.act(cmd, json!({}), said, &["update"])),
    );
    vec![
        setting("look", "Look", "", theme_row, l).mt(10.0),
        setting("version", "wisp", &says, update, l),
        part("The wisp this window shows", Vec::new(), vec![super::here::field(app, l)], l).mb(6.0),
    ]
}

/// Something small and muted at the end of a line.
pub fn note(words: &str, l: &Look) -> El {
    text(words.to_owned()).font(theme::ROW).color(l.t.mut_).nowrap()
}

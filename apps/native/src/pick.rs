//! Files and pictures of the device the app runs on. One way for a desktop, a phone and a browser: what's picked is a
//! handle, since only a desktop has a path to give.

use rune::{FileDialogOptions, FileHandle, Tx};
use serde_json::{Value, json};

use wisp_view::model::s;

use crate::desk::{Kind, Sheet, field};
use crate::link::{Bytes, For, News, Then};
use crate::state::{App, Page};

/// Opens the system's own picker. Nothing picked: `then` isn't called.
pub fn files(tx: &mut Tx, o: FileDialogOptions, then: impl FnOnce(&mut App, Vec<FileHandle>, &mut Tx) + 'static) {
    tx.pick_files(o, move |a: &mut App, r, tx| match r {
        Ok(Some(l)) if !l.is_empty() => then(a, l, tx),
        Ok(_) => {}
        Err(e) => a.say(format!("Files couldn't be opened: {e}")),
    });
}

/// Pictures and films from the phone's own album.
pub fn photos(tx: &mut Tx, to: fn(&mut App, Vec<FileHandle>)) {
    tx.pick_photos(rune::PhotoPickerOptions::new().unlimited(), move |a: &mut App, r, _| match r {
        Ok(Some(l)) => to(a, l),
        Ok(None) => {}
        Err(e) => a.say(format!("Your photos couldn't be opened: {e}")),
    });
}

impl App {
    /// A folder of the computer in view: its own picker when that's this one, else its path in words.
    pub fn folder(&mut self, title: &str, tx: &mut Tx, then: impl Fn(&mut Self, String) + 'static) {
        if self.is_here_now() {
            tx.open_folder(FileDialogOptions::default(), move |a: &mut Self, r, _| {
                if let Ok(Some(p)) = r {
                    then(a, p.to_string_lossy().into_owned());
                }
            });
            return;
        }
        let sheet = Sheet::new(title, "Add", move |a: &mut Self, v| then(a, s(&v, "path").trim().to_owned()))
            .with(field("path", "Where it is", Kind::Line).must().hint("~/projects/website"));
        self.open_sheet(sheet, tx);
    }

    /// The phone's camera, and the picture goes with what you write.
    pub fn take_picture(&mut self, to: fn(&mut Self, Vec<FileHandle>)) {
        self.phone("picture", &Value::Null, move |a, r| match r {
            Ok(v) if v.get("denied").is_some() => a.say("Allow the camera for wisp in the phone's settings".to_owned()),
            Ok(v) => {
                let p = std::path::PathBuf::from(s(&v, "path"));
                if p.is_file() {
                    to(a, vec![FileHandle::from_path(p)]);
                }
            }
            Err(e) => a.say(e),
        });
    }

    pub fn attach_picked(&mut self, l: Vec<FileHandle>) {
        if self.takes_files() {
            return self.give_picked(l);
        }
        // a recipe or a crew member dropped or picked is read here: the wisp it goes to is another matter
        let (read, sent): (Vec<_>, Vec<_>) = if self.page == Page::Stuff {
            (Vec::new(), l)
        } else {
            l.into_iter().partition(|f| (self.starts() && is_recipe(f.name())) || f.name().ends_with(".crew.json"))
        };
        for f in sent {
            self.attach(f.name().to_owned(), Bytes::Picked(f));
        }
        if !read.is_empty() {
            self.words_of(read, |a, l| {
                for (name, words) in l {
                    if is_recipe(&name) { a.formula_of(&name, &words) } else { a.look_in(&words, "") }
                }
            });
        }
    }

    /// What's written in files, by their names. One that isn't text is left out.
    pub fn words_of(&mut self, l: Vec<FileHandle>, then: impl FnOnce(&mut Self, Vec<(String, String)>) + Send + 'static) {
        let link = self.link.clone();
        let names: Vec<String> = l.iter().map(|f| f.name().to_owned()).collect();
        let then = Then::new(move |a: &mut Self, r: Result<Value, String>| {
            let all = r.ok().and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
            then(a, all);
        });
        crate::net::whole(l, move |got| {
            let all: Vec<(String, String)> =
                names.into_iter().zip(got).filter_map(|(n, b)| Some((n, String::from_utf8(b.ok()?).ok()?))).collect();
            link.tell(News::Answer(For::Then(then), Ok(json!(all))));
        });
    }

    /// Asks where, then writes it there.
    pub fn save_as(name: String, tx: &mut Tx, bytes: impl FnOnce(&mut Self, Box<dyn FnOnce(&mut Self, Vec<u8>) + Send>) + 'static) {
        let o = FileDialogOptions { file_name: Some(name), ..Default::default() };
        tx.pick_save_file(o, move |a: &mut Self, r, _| match r {
            Ok(Some(to)) => bytes(
                a,
                Box::new(move |a, b| {
                    let link = a.link.clone();
                    let done = Then::new(|a: &mut Self, r: Result<Value, String>| {
                        a.say(r.map_or_else(|e| format!("It couldn't be saved: {e}"), |_| "Saved".to_owned()));
                    });
                    crate::net::store(to, b, move |r| {
                        link.tell(News::Answer(For::Then(done), r.map(|()| Value::Null).map_err(|e| e.to_string())));
                    });
                }),
            ),
            Ok(None) => {}
            Err(e) => a.say(format!("It couldn't be saved: {e}")),
        });
    }
}

#[must_use]
pub fn is_recipe(name: &str) -> bool {
    name.ends_with(".task.yml") || name.ends_with(".task.yaml")
}

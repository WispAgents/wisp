//! What was heard, as you'd type it (ADR-0280): without the ums, and with the project's own file names where one was
//! said ("sync dot rs", "promptbox.tsx", "change log.md"). Pure and quick: it runs on every partial.

use std::collections::{HashMap, HashSet};

/// Sounds that are never words.
const UMS: [&str; 7] = ["um", "umm", "uh", "uhh", "uhm", "erm", "uhmm"];
/// Words the model runs into the name after them ("Openfloor.rs").
const GLUED: [&str; 20] = [
    "in", "to", "of", "at", "the", "and", "from", "open", "read", "edit", "fix", "move", "change", "check", "update", "add", "use", "see",
    "run", "rename",
];
/// How the model writes an ending it doesn't know, said letter by letter or as a word.
const SOUNDS: [(&str, &[&str]); 5] = [
    ("rs", &["rss", "ars", "artus", "artis", "artist", "artisan"]),
    ("py", &["pie", "pi"]),
    ("json", &["jason", "jayson"]),
    ("toml", &["tomble", "tommel", "tomel", "tumble"]),
    ("yml", &["yaml", "yammel", "yamel"]),
];
/// The most words a name is said in ("prompt box list").
const WORDS: usize = 4;

/// A project's file names, by how they sound: letters and digits of the name, and its ending.
#[derive(Debug, Default)]
pub struct Names {
    by: HashMap<String, HashMap<String, Option<String>>>,
    whole: HashSet<String>,
}

impl Names {
    #[must_use]
    pub fn new<'a>(files: impl Iterator<Item = &'a str>) -> Self {
        let mut me = Self::default();
        for f in files {
            let name = f.rsplit('/').next().unwrap_or(f);
            let Some((stem, end)) = name.rsplit_once('.') else { continue };
            if key(stem).len() < 2 || end.is_empty() || !me.whole.insert(name.to_owned()) {
                continue;
            }
            // two names that sound the same ("use-auth.ts", "useAuth.ts"): neither is a safe guess
            let twin = me.by.entry(key(stem)).or_default();
            twin.entry(end.to_lowercase()).and_modify(|x| *x = None).or_insert_with(|| Some(name.to_owned()));
        }
        me
    }

    fn find(&self, stem: &str, end: &str) -> Option<&str> {
        let ends = self.by.get(&key(stem))?;
        let end = key(end);
        let meant = SOUNDS.iter().filter(|(_, heard)| heard.contains(&end.as_str())).map(|x| x.0);
        std::iter::once(end.as_str()).chain(meant).find_map(|e| ends.get(e)?.as_deref())
    }
}

fn key(w: &str) -> String {
    w.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// A word without the marks after it, and those marks.
fn marks(w: &str) -> (&str, &str) {
    w.split_at(w.trim_end_matches([',', '.', '!', '?', ';', ':', ')']).len())
}

fn ends_sentence(w: &str) -> bool {
    w.ends_with(['.', '!', '?'])
}

/// The words as you'd type them.
#[must_use]
pub fn tidy(text: &str, names: &Names) -> String {
    let words = no_ums(text);
    if names.by.is_empty() { words.join(" ") } else { named(&words, names).join(" ") }
}

/// How many words of `tidied` (all of `text`, as you'd type it) are settled when the first `n` of `text` are: one that the
/// words after it are still part of ("sync dot" of "sync dot rs") isn't.
#[must_use]
pub fn settled(text: &str, n: usize, tidied: &str, names: &Names) -> usize {
    let first = tidy(&text.split_whitespace().take(n).collect::<Vec<_>>().join(" "), names);
    first.split_whitespace().zip(tidied.split_whitespace()).take_while(|(a, b)| a == b).count()
}

fn no_ums(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut opens = false;
    let mut it = text.split_whitespace().peekable();
    while let Some(w) = it.next() {
        let (bare, mark) = marks(w);
        let low = bare.to_lowercase();
        let between = out.last().is_some_and(|p| p.ends_with(','));
        // "uh oh" is said on purpose; "ah" is a word, but not between two commas
        let um = (UMS.contains(&low.as_str()) && it.peek().is_none_or(|n| key(n) != "oh")) || (low == "ah" && between && mark == ",");
        if um {
            opens |= bare.starts_with(char::is_uppercase) && out.last().is_none_or(|p| ends_sentence(p));
            if let Some(last) = out.last_mut() {
                // the commas around it were its own; a full stop after it was the sentence's
                if last.ends_with(',') && !mark.is_empty() {
                    last.pop();
                }
                if ends_sentence(mark) && !ends_sentence(last) {
                    last.push_str(mark);
                }
            }
            continue;
        }
        let plain = bare.chars().all(|c| c.is_lowercase() || c == '\'');
        out.push(if std::mem::take(&mut opens) && plain { capital(w) } else { w.to_owned() });
    }
    out
}

fn capital(w: &str) -> String {
    let mut c = w.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

fn named(words: &[String], names: &Names) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < words.len() {
        // "sync dot rs", "sync dot r s": the ending is one word, or its letters
        if key(&words[i]) == "dot" && !out.is_empty() {
            let most = (words.len() - i - 1).min(WORDS);
            let end = |n: usize| words[i + 1..=i + n].concat();
            let said = |n: &usize| *n == 1 || words[i + 1..=i + n].iter().all(|w| key(w).len() == 1);
            if let Some(n) = (1..=most).rev().filter(said).find(|n| put(&mut out, "", &end(*n), names)) {
                i += n + 1;
                continue;
            }
        }
        let (bare, mark) = marks(&words[i]);
        let whole = bare.rsplit_once('.').filter(|(a, b)| !a.is_empty() && !b.is_empty() && !a.contains(['/', '@', ':']));
        if !whole.is_some_and(|(stem, end)| put(&mut out, stem, &format!("{end}{mark}"), names)) {
            out.push(words[i].clone());
        }
        i += 1;
    }
    out
}

/// Puts the project's name for `stem`.`end` last in `out`, with the words before it that are part of the name. False when
/// the project has no such file.
fn put(out: &mut Vec<String>, stem: &str, end: &str, names: &Names) -> bool {
    let (end, mark) = marks(end);
    let least = usize::from(stem.is_empty());
    for n in (least..=WORDS.min(out.len())).rev() {
        let before = &out[out.len() - n..];
        if before.iter().any(|w| !marks(w).1.is_empty()) {
            continue;
        }
        if let Some(name) = names.find(&format!("{}{stem}", before.concat()), end) {
            let said = format!("{name}{mark}");
            out.truncate(out.len() - n);
            out.push(said);
            return true;
        }
    }
    let low = stem.to_lowercase();
    let apart = GLUED.iter().filter(|g| low.starts_with(**g)).find_map(|g| Some((&stem[..g.len()], names.find(&stem[g.len()..], end)?)));
    let Some((first, name)) = apart else { return false };
    let said = format!("{name}{mark}");
    out.extend([first.to_owned(), said]);
    true
}

#[cfg(test)]
mod tests {
    use super::{Names, settled, tidy};

    #[test]
    fn a_word_that_is_still_becoming_a_name_is_not_settled() {
        let of = |t: &str, n| settled(t, n, &tidy(t, &project()), &project());
        assert_eq!(of("Um, open sync dot rs now", 1), 0);
        assert_eq!(of("Um, open sync dot rs now", 2), 1);
        assert_eq!(of("Um, open sync dot rs now", 4), 1, "sync dot");
        assert_eq!(of("Um, open sync dot rs now", 5), 2);
        assert_eq!(of("Fix the login", 9), 3);
    }

    fn project() -> Names {
        Names::new(
            [
                "crates/a/src/sync.rs",
                "src/floor.rs",
                "src/voice.rs",
                "docs/voice.html",
                "src/calls.rs",
                "Cargo.toml",
                "web/package.json",
                "bench/words.py",
                "bench/drive_http.py",
                "ui/prompt-box.tsx",
                "ui/box.tsx",
                "ui/use-auth.ts",
                "CHANGELOG.md",
                "a/two-ways.ts",
                "b/twoWays.ts",
                "x/lib.rs",
                "y/lib.rs",
            ]
            .into_iter(),
        )
    }

    #[test]
    fn a_file_said_aloud_is_the_projects_name_for_it() {
        // left: what Moonshine wrote of two synthesized voices
        for (heard, typed) in [
            ("Fix the bug and sync.rss and run the tests.", "Fix the bug and sync.rs and run the tests."),
            ("Openfloor.rs and add a test.", "Open floor.rs and add a test."),
            ("Changevoice.artus, not calls.artus.", "Change voice.rs, not calls.rs."),
            ("Add the package to cargo.tomble", "Add the package to Cargo.toml"),
            ("Read package dot json first", "Read package.json first"),
            ("The bug is in words dot pie", "The bug is in words.py"),
            ("Move it from promptbox.tsx to use auth.ts.", "Move it from prompt-box.tsx to use-auth.ts."),
            ("Update the change log.md file.", "Update the CHANGELOG.md file."),
            ("Look at drive_http.py", "Look at drive_http.py"),
            ("Open lib dot R S.", "Open lib.rs."),
        ] {
            assert_eq!(tidy(heard, &project()), typed);
        }
    }

    #[test]
    fn what_isnt_a_file_of_the_project_stays() {
        for said in [
            "Add the package to cargo.com",
            "Open example.com and wisp.dev/voice.rs",
            "Set it to 3.5 and connect the dot to the line.",
            "It reads two ways.ts",
            "In the sync. Rs is next",
            "The voice, dot by dot",
        ] {
            assert_eq!(tidy(said, &project()), said);
        }
        assert_eq!(tidy("Open sync.rss", &Names::default()), "Open sync.rss");
    }

    #[test]
    fn ums_go_with_their_commas() {
        for (heard, typed) in [
            ("Um, fix the, uh, header and, um, run the tests.", "Fix the header and run the tests."),
            ("Um, fix the, ah, header and run it.", "Fix the header and run it."),
            ("It's slow, um. Uh, look at the list", "It's slow. Look at the list"),
            ("um", ""),
            ("Um, sync.rs is wrong", "sync.rs is wrong"),
            ("So um the list", "So the list"),
        ] {
            assert_eq!(tidy(heard, &Names::default()), typed);
        }
    }

    #[test]
    fn words_that_only_look_like_ums_stay() {
        for said in ["Uh oh, it broke.", "Ah, I see.", "The ER diagram", "An umbrella term", "uh-huh"] {
            assert_eq!(tidy(said, &Names::default()), said);
        }
    }
}

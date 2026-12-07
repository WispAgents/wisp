//! A sent prompt's mentions as people read them: `@[Title](wisp:<id>)` (a task), `crew:` (a crew member) and `stuff:`
//! (My Stuff) drawn as `@Title`, as the GUI's chip does. The same shape the runtime reads (runtime/core prompt/mentions.rs):
//! a title of 1–200 characters with no `]` or newline, an id of 6–40 lowercase letters and digits. Anything else stays.

const SCHEMES: [&str; 3] = ["wisp:", "crew:", "stuff:"];

/// One mention at the start of `s` → its title and the bytes it spans.
fn mention_at(s: &str) -> Option<(&str, usize)> {
    let rest = s.strip_prefix("@[")?;
    let close = rest.find(']')?;
    let title = &rest[..close];
    if title.is_empty() || title.chars().count() > 200 || title.contains('\n') {
        return None;
    }
    let after = rest[close..].strip_prefix("](")?;
    let id_part = SCHEMES.iter().find_map(|sc| after.strip_prefix(sc))?;
    let end = id_part.find(')')?;
    let id = &id_part[..end];
    if !(6..=40).contains(&id.len()) || !id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()) {
        return None;
    }
    let used = s.len() - id_part.len() + end + 1;
    Some((title, used))
}

/// `text` with each mention as `@Title`.
#[must_use]
pub fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find("@[") {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        if let Some((title, used)) = mention_at(rest) {
            out.push('@');
            out.push_str(title);
            rest = &rest[used..];
        } else {
            out.push_str("@[");
            rest = &rest[2..];
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::plain;

    #[test]
    fn mentions_read_as_their_titles() {
        let sent = "can the key be used for @[Mobile app release QA](wisp:01a2481a4eda7c988b2defa0e7c64ab9) ? ask @[Ana](crew:c0ffee12)";
        assert_eq!(plain(sent), "can the key be used for @Mobile app release QA ? ask @Ana");
        assert_eq!(plain("@[Logo](stuff:abc123) é"), "@Logo é");
    }

    #[test]
    fn what_is_not_a_mention_stays() {
        for s in ["@[x](wisp:short)", "@[x](http:abcdefg)", "@[x](wisp:ABCDEFG)", "@[ unclosed", "a @[b] c", "@[](wisp:abcdef)"] {
            assert_eq!(plain(s), s);
        }
    }
}

//! The keyboard as the Simulator takes it: USB HID usages (page 7) for each character of US English text and for the
//! named keys, with Shift where the character needs it.

/// Left Shift's usage.
pub const SHIFT: u16 = 0xE1;

/// A named key's usage (`Enter`, `Backspace`, `Tab`, `Escape`, `Delete`, arrows, `Space`).
pub fn named(key: &str) -> Option<u16> {
    Some(match key {
        "Enter" => 0x28,
        "Escape" => 0x29,
        "Backspace" => 0x2A,
        "Tab" => 0x2B,
        "Space" | " " => 0x2C,
        "Delete" => 0x4C,
        "ArrowRight" => 0x4F,
        "ArrowLeft" => 0x50,
        "ArrowDown" => 0x51,
        "ArrowUp" => 0x52,
        "Home" => 0x4A,
        "End" => 0x4D,
        "PageUp" => 0x4B,
        "PageDown" => 0x4E,
        _ => return None,
    })
}

/// A character's usage and whether it needs Shift; `None` for what a US keyboard can't type.
pub fn of(c: char) -> Option<(u16, bool)> {
    let u = |x: u32| u16::try_from(x).ok();
    Some(match c {
        'a'..='z' => (u(c as u32 - 'a' as u32 + 0x04)?, false),
        'A'..='Z' => (u(c as u32 - 'A' as u32 + 0x04)?, true),
        '1'..='9' => (u(c as u32 - '1' as u32 + 0x1E)?, false),
        '0' => (0x27, false),
        '\n' => (0x28, false),
        '\t' => (0x2B, false),
        ' ' => (0x2C, false),
        '-' => (0x2D, false),
        '_' => (0x2D, true),
        '=' => (0x2E, false),
        '+' => (0x2E, true),
        '[' => (0x2F, false),
        '{' => (0x2F, true),
        ']' => (0x30, false),
        '}' => (0x30, true),
        '\\' => (0x31, false),
        '|' => (0x31, true),
        ';' => (0x33, false),
        ':' => (0x33, true),
        '\'' => (0x34, false),
        '"' => (0x34, true),
        '`' => (0x35, false),
        '~' => (0x35, true),
        ',' => (0x36, false),
        '<' => (0x36, true),
        '.' => (0x37, false),
        '>' => (0x37, true),
        '/' => (0x38, false),
        '?' => (0x38, true),
        '!' => (0x1E, true),
        '@' => (0x1F, true),
        '#' => (0x20, true),
        '$' => (0x21, true),
        '%' => (0x22, true),
        '^' => (0x23, true),
        '&' => (0x24, true),
        '*' => (0x25, true),
        '(' => (0x26, true),
        ')' => (0x27, true),
        _ => return None,
    })
}

/// One key event: down or up, a usage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key {
    pub down: bool,
    pub usage: u16,
}

/// The key events that type `text` (what a US keyboard can't type is left out, and counted).
pub fn typing(text: &str) -> (Vec<Key>, usize) {
    let mut out = Vec::new();
    let mut skipped = 0;
    for c in text.chars() {
        let Some((usage, shift)) = of(c) else {
            skipped += 1;
            continue;
        };
        if shift {
            out.push(Key { down: true, usage: SHIFT });
        }
        out.push(Key { down: true, usage });
        out.push(Key { down: false, usage });
        if shift {
            out.push(Key { down: false, usage: SHIFT });
        }
    }
    (out, skipped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_digits_and_shifted_signs() {
        assert_eq!(of('a'), Some((0x04, false)));
        assert_eq!(of('Z'), Some((0x1D, true)));
        assert_eq!(of('1'), Some((0x1E, false)));
        assert_eq!(of('0'), Some((0x27, false)));
        assert_eq!(of('@'), Some((0x1F, true)));
        assert_eq!(of('é'), None);
    }

    #[test]
    fn typing_wraps_shifted_keys_in_shift_and_counts_what_it_skipped() {
        let (k, skipped) = typing("Hé!");
        let d = |u| Key { down: true, usage: u };
        let up = |u| Key { down: false, usage: u };
        assert_eq!(k, vec![d(SHIFT), d(0x0B), up(0x0B), up(SHIFT), d(SHIFT), d(0x1E), up(0x1E), up(SHIFT)]);
        assert_eq!(skipped, 1);
        assert_eq!(named("Enter"), Some(0x28));
        assert_eq!(named("F13"), None);
    }
}

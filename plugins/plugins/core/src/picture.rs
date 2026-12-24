//! A scene's picture (ADR-0234), looked at before any program decodes it: what it is and how large it says it is. A small
//! file can hold a picture of a billion pixels.

/// The largest file, in bytes.
pub const MAX: u64 = 4 * 1024 * 1024;
/// The longest side, in pixels.
pub const SIDE: u32 = 4096;

fn be(b: &[u8], at: usize, n: usize) -> Option<u32> {
    Some(b.get(at..at + n)?.iter().fold(0, |a, x| a << 8 | u32::from(*x)))
}

fn le(b: &[u8], at: usize, n: usize) -> Option<u32> {
    Some(b.get(at..at + n)?.iter().rev().fold(0, |a, x| a << 8 | u32::from(*x)))
}

/// A JPEG's size stands in its first frame, after parts of any length.
fn jpeg(b: &[u8]) -> Option<(u32, u32)> {
    let mut at = 2;
    loop {
        while b.get(at) == Some(&0xff) && b.get(at + 1) == Some(&0xff) {
            at += 1;
        }
        let kind = *b.get(at + 1).filter(|_| b.get(at) == Some(&0xff))?;
        if matches!(kind, 0xc0..=0xcf) && !matches!(kind, 0xc4 | 0xc8 | 0xcc) {
            return Some((be(b, at + 7, 2)?, be(b, at + 5, 2)?));
        }
        at += 2 + usize::try_from(be(b, at + 2, 2)?.max(2)).ok()?;
    }
}

fn webp(b: &[u8]) -> Option<(u32, u32)> {
    match b.get(12..16)? {
        b"VP8 " => Some((le(b, 26, 2)? & 0x3fff, le(b, 28, 2)? & 0x3fff)),
        b"VP8L" => {
            let n = le(b, 21, 4)?;
            Some(((n & 0x3fff) + 1, (n >> 14 & 0x3fff) + 1))
        }
        b"VP8X" => Some((le(b, 24, 3)? + 1, le(b, 27, 3)? + 1)),
        _ => None,
    }
}

/// What the picture is, or why it isn't drawn, to go after its file's name.
pub fn read(b: &[u8]) -> Result<&'static str, String> {
    if b.len() as u64 > MAX {
        return Err(format!("is larger than {} MB", MAX / 1024 / 1024));
    }
    let (kind, size) = if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        ("image/png", be(b, 16, 4).zip(be(b, 20, 4)))
    } else if b.starts_with(&[0xff, 0xd8, 0xff]) {
        ("image/jpeg", jpeg(b))
    } else if b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP") {
        ("image/webp", webp(b))
    } else {
        return Err("isn't a PNG, JPEG or WebP picture".into());
    };
    let moves = b.windows(4).take(4096).any(|w| w == b"acTL") || (b.get(12..16) == Some(b"VP8X") && b.get(20).is_some_and(|f| f & 2 != 0));
    match size {
        _ if moves => Err("is a moving picture: a scene moves a still one, and an html section can show it as it is".into()),
        Some((w, h)) if w == 0 || h == 0 => Err("has no size".into()),
        Some((w, h)) if w > SIDE || h > SIDE => Err(format!("is {w} by {h} pixels: {SIDE} a side at most")),
        Some(_) => Ok(kind),
        None => Err("can't be read: it's cut short".into()),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        [b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".as_slice(), &w.to_be_bytes(), &h.to_be_bytes(), &[8, 6, 0, 0, 0]].concat()
    }

    #[test]
    fn a_picture_is_known_by_what_it_holds() {
        assert_eq!(read(&png(640, 480)), Ok("image/png"));
        let jpg = [&[0xff, 0xd8, 0xff, 0xe0, 0, 4, 1, 2, 0xff, 0xc2, 0, 11, 8, 1, 0xe0, 2, 0x80][..], &[0; 8]].concat();
        assert_eq!((read(&jpg), jpeg(&jpg)), (Ok("image/jpeg"), Some((640, 480))));
        let webp = |kind: &[u8], rest: &[u8]| [b"RIFF\0\0\0\0WEBP", kind, b"\0\0\0\0", rest].concat();
        assert_eq!(read(&webp(b"VP8X", &[0, 0, 0, 0, 127, 2, 0, 223, 1, 0])), Ok("image/webp"));
        assert_eq!(super::webp(&webp(b"VP8X", &[0, 0, 0, 0, 127, 2, 0, 223, 1, 0])), Some((640, 480)));
        assert!(read(&webp(b"VP8X", &[2, 0, 0, 0, 127, 2, 0, 223, 1, 0])).unwrap_err().contains("moving"));
    }

    #[test]
    fn a_hostile_one_is_told_before_its_decoded() {
        assert!(read(&png(60_000, 60_000)).unwrap_err().contains("60000 by 60000"));
        assert!(read(&png(0, 10)).is_err());
        assert!(read(b"<svg xmlns='http://www.w3.org/2000/svg'><script>alert(1)</script></svg>").unwrap_err().contains("isn't a PNG"));
        assert!(read(&vec![0; usize::try_from(MAX).unwrap() + 1]).unwrap_err().contains("4 MB"));
        for cut in [&b"\x89PNG\r\n\x1a\n"[..], &[0xff, 0xd8, 0xff], &[0xff, 0xd8, 0xff, 0xe0, 0xff, 0xff], b"RIFF\0\0\0\0WEBPVP8L", b""] {
            assert!(read(cut).is_err());
        }
    }
}

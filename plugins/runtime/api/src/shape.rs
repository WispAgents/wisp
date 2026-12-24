//! How wide and tall a picture is, read from its first bytes: what shows it can keep its place before it's all there.

/// As much of a file as this has to see. A photo's own small picture and colour table can stand before its size.
pub const HEAD: usize = 256 * 1024;

/// A picture's width and height as it's shown (a photo taken with the phone on its side is turned). `None` for what
/// isn't a PNG, JPEG, GIF or WebP, or doesn't say.
#[must_use]
pub fn shape(b: &[u8]) -> Option<[u32; 2]> {
    let two = if b.starts_with(b"\x89PNG\r\n\x1a\n") && b.get(12..16) == Some(b"IHDR") {
        [be32(b, 16)?, be32(b, 20)?]
    } else if b.starts_with(b"GIF8") {
        [le16(b, 6)?, le16(b, 8)?]
    } else if b.starts_with(b"\xff\xd8") {
        jpeg(b)?
    } else if b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP") {
        webp(b)?
    } else {
        return None;
    };
    two.iter().all(|x| (1..=100_000).contains(x)).then_some(two)
}

fn be16(b: &[u8], i: usize) -> Option<u32> {
    let x = b.get(i..i + 2)?;
    Some(u32::from(u16::from_be_bytes([x[0], x[1]])))
}

fn le16(b: &[u8], i: usize) -> Option<u32> {
    let x = b.get(i..i + 2)?;
    Some(u32::from(u16::from_le_bytes([x[0], x[1]])))
}

fn be32(b: &[u8], i: usize) -> Option<u32> {
    Some(be16(b, i)? << 16 | be16(b, i + 2)?)
}

fn le24(b: &[u8], i: usize) -> Option<u32> {
    Some(le16(b, i)? | u32::from(*b.get(i + 2)?) << 16)
}

/// Its parts, one after the other, up to the one that says the size.
fn jpeg(b: &[u8]) -> Option<[u32; 2]> {
    let (mut i, mut turned) = (2, false);
    loop {
        if *b.get(i)? != 0xff {
            return None;
        }
        let kind = *b.get(i + 1)?;
        match kind {
            // filling between two parts
            0xff => {
                i += 1;
                continue;
            }
            0x01 | 0xd0..=0xd8 => {
                i += 2;
                continue;
            }
            // the size, in every way of packing one (C4, C8 and CC say something else)
            0xc0..=0xcf if !matches!(kind, 0xc4 | 0xc8 | 0xcc) => {
                let (h, w) = (be16(b, i + 5)?, be16(b, i + 7)?);
                return Some(if turned { [h, w] } else { [w, h] });
            }
            0xd9 | 0xda => return None,
            _ => {}
        }
        let long = be16(b, i + 2)? as usize;
        if long < 2 {
            return None;
        }
        if kind == 0xe1 {
            turned |= b.get(i + 4..i + 2 + long).and_then(on_its_side).unwrap_or(false);
        }
        i += 2 + long;
    }
}

/// Whether a photo's notes (Exif) say it's shown turned a quarter: orientations 5 to 8.
fn on_its_side(b: &[u8]) -> Option<bool> {
    let t = b.strip_prefix(b"Exif\0\0")?;
    let little = t.starts_with(b"II");
    let two = |i: usize| if little { le16(t, i) } else { be16(t, i) };
    let four = |i: usize| if little { Some(two(i)? | two(i + 2)? << 16) } else { be32(t, i) };
    let at = four(4)? as usize;
    let n = two(at)? as usize;
    (0..n).map(|k| at + 2 + k * 12).find(|i| two(*i) == Some(0x0112)).map(|i| matches!(two(i + 8), Some(5..=8)))
}

fn webp(b: &[u8]) -> Option<[u32; 2]> {
    match b.get(12..16)? {
        b"VP8X" => Some([le24(b, 24)? + 1, le24(b, 27)? + 1]),
        b"VP8L" => {
            let x = le16(b, 21)? | le16(b, 23)? << 16;
            Some([(x & 0x3fff) + 1, (x >> 14 & 0x3fff) + 1])
        }
        b"VP8 " => Some([le16(b, 26)? & 0x3fff, le16(b, 28)? & 0x3fff]),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::shape;

    fn png(w: u32, h: u32) -> Vec<u8> {
        [&b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"[..], &w.to_be_bytes(), &h.to_be_bytes()].concat()
    }

    fn jpeg(exif: Option<u8>) -> Vec<u8> {
        let mut b = b"\xff\xd8\xff\xe0\0\x04JF".to_vec();
        if let Some(o) = exif {
            let t = [&b"Exif\0\0MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0"[..], &[o], b"\0\0"].concat();
            b.extend([0xff, 0xe1]);
            b.extend(u16::try_from(t.len() + 2).unwrap().to_be_bytes());
            b.extend(t);
        }
        b.extend(b"\xff\xc4\0\x02\xff\xff\xc2\0\x11\x08\x01\xe0\x02\x80\x03");
        b
    }

    #[test]
    fn a_pictures_size_is_read_from_how_it_begins() {
        assert_eq!(shape(&png(1290, 2796)), Some([1290, 2796]));
        assert_eq!(shape(b"GIF89a\x40\x01\xf0\0\0"), Some([320, 240]));
        assert_eq!(shape(&jpeg(None)), Some([640, 480]));
        assert_eq!(shape(&jpeg(Some(1))), Some([640, 480]));
        assert_eq!(shape(&jpeg(Some(6))), Some([480, 640]), "taken with the phone upright");
        assert_eq!(shape(b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0\0\0\0\0\x7f\x02\0\xdf\x01\0"), Some([640, 480]));
        assert_eq!(shape(b"RIFF\0\0\0\0WEBPVP8L\0\0\0\0\x2f\x7f\xc2\x77\0"), Some([640, 480]));
        assert_eq!(shape(b"RIFF\0\0\0\0WEBPVP8 \0\0\0\0\0\0\0\x9d\x01\x2a\x80\x02\xe0\x01"), Some([640, 480]));
    }

    #[test]
    fn what_is_cut_short_or_something_else_says_nothing() {
        let j = jpeg(Some(6));
        for whole in [png(4, 4), j] {
            for n in 0..whole.len() {
                let _ = shape(&whole[..n]);
            }
        }
        assert_eq!(shape(&png(0, 10)), None);
        assert_eq!([shape(b""), shape(b"<svg/>"), shape(b"\xff\xd8\xff\xe0\0\0"), shape(b"\xff\xd8\xff\xda")], [None; 4]);
    }
}

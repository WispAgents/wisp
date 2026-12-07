//! serve-sim's screen comes as MJPEG (`multipart/x-mixed-replace`): parts of `Content-Length` bytes of JPEG between
//! boundary lines. wisp reads whole frames out of it, so it can drop the ones a slow viewer would only fall behind
//! on and re-send the rest as its own stream.

/// The boundary wisp's own stream uses.
pub const BOUNDARY: &str = "wispframe";

/// The content type of wisp's stream.
pub fn content_type() -> String {
    format!("multipart/x-mixed-replace; boundary={BOUNDARY}")
}

/// One frame of wisp's stream.
pub fn part(jpeg: &[u8]) -> Vec<u8> {
    let mut out = format!("--{BOUNDARY}\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\n\r\n", jpeg.len()).into_bytes();
    out.extend_from_slice(jpeg);
    out.extend_from_slice(b"\r\n");
    out
}

/// Reads frames out of an MJPEG body as it comes.
#[derive(Debug, Default)]
pub struct Reader {
    buf: Vec<u8>,
}

/// A JPEG over this is dropped as garbage (a 6K iPad frame is ~3 MB).
const MAX_FRAME: usize = 16 * 1024 * 1024;

impl Reader {
    /// Takes the next chunk; returns the frames it finished.
    pub fn feed(&mut self, chunk: &[u8]) -> Vec<Vec<u8>> {
        self.buf.extend_from_slice(chunk);
        let mut out = Vec::new();
        // a part's head: from a line starting `--` to the blank line
        while let Some(head_end) = find(&self.buf, b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&self.buf[..head_end]).into_owned();
            let len = head.lines().find_map(|l| {
                let (k, v) = l.split_once(':')?;
                k.trim().eq_ignore_ascii_case("content-length").then(|| v.trim().parse::<usize>().ok()).flatten()
            });
            let start = head_end + 4;
            match len {
                Some(n) if n <= MAX_FRAME => {
                    if self.buf.len() < start + n {
                        break;
                    }
                    out.push(self.buf[start..start + n].to_vec());
                    self.buf.drain(..start + n);
                }
                // no length (or a mad one): the JPEG runs to its end marker
                _ => {
                    let Some(end) = find(&self.buf[start..], &[0xFF, 0xD9]) else {
                        if self.buf.len() > MAX_FRAME {
                            self.buf.clear();
                        }
                        break;
                    };
                    out.push(self.buf[start..start + end + 2].to_vec());
                    self.buf.drain(..start + end + 2);
                }
            }
        }
        out
    }
}

fn find(h: &[u8], n: &[u8]) -> Option<usize> {
    h.windows(n.len()).position(|w| w == n)
}

/// A JPEG's size in pixels, from its first frame header (SOF0–SOF15 but the DHT/JPG/DAC markers).
pub fn jpeg_size(jpeg: &[u8]) -> Option<(u32, u32)> {
    let mut at = 2;
    while at + 9 < jpeg.len() {
        if jpeg[at] != 0xFF {
            return None;
        }
        let marker = jpeg[at + 1];
        let len = usize::from(u16::from_be_bytes([jpeg[at + 2], jpeg[at + 3]]));
        if (0xC0..=0xCF).contains(&marker) && !matches!(marker, 0xC4 | 0xC8 | 0xCC) {
            let height = u32::from(u16::from_be_bytes([jpeg[at + 5], jpeg[at + 6]]));
            let width = u32::from(u16::from_be_bytes([jpeg[at + 7], jpeg[at + 8]]));
            return Some((width, height));
        }
        at += 2 + len;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jpeg(n: u8) -> Vec<u8> {
        vec![0xFF, 0xD8, n, n, 0xFF, 0xD9]
    }

    #[test]
    fn frames_come_out_whole_however_the_body_is_cut() {
        let mut body = Vec::new();
        for n in 1..=3 {
            body.extend(b"--frame\r\nContent-Type: image/jpeg\r\nContent-Length: 6\r\n\r\n");
            body.extend(jpeg(n));
            body.extend(b"\r\n");
        }
        for cut in [1usize, 7, 50, body.len()] {
            let mut r = Reader::default();
            let mut got = Vec::new();
            for c in body.chunks(cut) {
                got.extend(r.feed(c));
            }
            assert_eq!(got, vec![jpeg(1), jpeg(2), jpeg(3)], "cut every {cut} bytes");
        }
    }

    #[test]
    fn a_part_without_a_length_runs_to_the_jpeg_end() {
        let mut r = Reader::default();
        let mut body = b"--frame\r\nContent-Type: image/jpeg\r\n\r\n".to_vec();
        body.extend(jpeg(9));
        assert_eq!(r.feed(&body), vec![jpeg(9)]);
    }

    #[test]
    fn wisps_own_part_reads_back() {
        let mut r = Reader::default();
        assert_eq!(r.feed(&part(&jpeg(4))), vec![jpeg(4)]);
        assert!(content_type().contains("boundary=wispframe"));
    }

    #[test]
    fn the_size_comes_from_the_frame_header() {
        // SOI, APP0 (len 4), SOF0 with height 2622 and width 1206
        let j = [0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0, 0, 0xFF, 0xC0, 0x00, 0x11, 0x08, 0x0A, 0x3E, 0x04, 0xB6, 3, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(jpeg_size(&j), Some((1206, 2622)));
        assert_eq!(jpeg_size(&[0xFF, 0xD8]), None);
    }
}

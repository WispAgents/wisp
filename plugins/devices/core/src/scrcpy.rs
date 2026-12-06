//! scrcpy-server's wire (v5, ADR-0183): the control messages wisp sends (touch, scroll, keys, text, rotate, a new
//! key frame) and the video packets it reads (a session packet per screen size, then H.264 packets with a 12-byte
//! header). Big-endian throughout, as the server's `DataInputStream` reads it.

/// The pinned server, from github.com/Genymobile/scrcpy/releases (Apache-2.0). Bumping it is bumping both.
pub const VERSION: &str = "5.0.1";
pub const SHA256: &str = "764eb6f79811d5211fe9df341120882ba9994c7a61b897d7bf3fb662e53bc536";
pub const URL: &str = "https://github.com/Genymobile/scrcpy/releases/download/v5.0.1/scrcpy-server-v5.0.1";
/// Where it's pushed on the device.
pub const DEVICE_JAR: &str = "/data/local/tmp/wisp-scrcpy-server-5.0.1.jar";

/// The longest side of the streamed screen: sharp in a side panel, light to encode and decode.
pub const MAX_SIZE: u32 = 1280;

/// The server's arguments (after `app_process / com.genymobile.scrcpy.Server`) for one session `scid` (31 bits,
/// hex): forward tunnel, video and control, no audio, the device's metadata off.
pub fn server_args(scid: u32) -> Vec<String> {
    [
        VERSION.to_owned(),
        format!("scid={:08x}", scid & 0x7fff_ffff),
        "log_level=warn".to_owned(),
        "tunnel_forward=true".to_owned(),
        "audio=false".to_owned(),
        "control=true".to_owned(),
        "cleanup=true".to_owned(),
        "video_codec=h264".to_owned(),
        format!("max_size={MAX_SIZE}"),
        "max_fps=60".to_owned(),
        "video_bit_rate=8000000".to_owned(),
        "send_device_meta=false".to_owned(),
        "stay_awake=true".to_owned(),
        "power_off_on_close=false".to_owned(),
        "clipboard_autosync=false".to_owned(),
    ]
    .to_vec()
}

/// The abstract socket a session listens on: `scrcpy_<scid>`.
pub fn socket(scid: u32) -> String {
    format!("localabstract:scrcpy_{:08x}", scid & 0x7fff_ffff)
}

pub const ACTION_DOWN: u8 = 0;
pub const ACTION_UP: u8 = 1;
pub const ACTION_MOVE: u8 = 2;
/// A finger, not a mouse: apps see a touch (`SC_POINTER_ID_GENERIC_FINGER`).
const FINGER: u64 = u64::MAX - 1;

fn position(out: &mut Vec<u8>, x: f64, y: f64, sw: u32, sh: u32) {
    let px = (x.clamp(0.0, 1.0) * f64::from(sw)).round().min(f64::from(sw.saturating_sub(1)));
    let py = (y.clamp(0.0, 1.0) * f64::from(sh)).round().min(f64::from(sh.saturating_sub(1)));
    #[allow(clippy::cast_possible_truncation)]
    {
        out.extend_from_slice(&(px as i32).to_be_bytes());
        out.extend_from_slice(&(py as i32).to_be_bytes());
    }
    out.extend_from_slice(&u16::try_from(sw).unwrap_or(u16::MAX).to_be_bytes());
    out.extend_from_slice(&u16::try_from(sh).unwrap_or(u16::MAX).to_be_bytes());
}

/// A touch at `x`,`y` (fractions of the screen as streamed, `sw`×`sh` pixels): `begin`, `move` or `end`.
pub fn touch(phase: &str, x: f64, y: f64, sw: u32, sh: u32) -> Option<Vec<u8>> {
    let action = match phase {
        "begin" => ACTION_DOWN,
        "move" => ACTION_MOVE,
        "end" => ACTION_UP,
        _ => return None,
    };
    if !(x.is_finite() && y.is_finite()) || sw == 0 || sh == 0 {
        return None;
    }
    let mut m = vec![2, action];
    m.extend_from_slice(&FINGER.to_be_bytes());
    position(&mut m, x, y, sw, sh);
    m.extend_from_slice(&(if action == ACTION_UP { 0u16 } else { 0xffff }).to_be_bytes());
    m.extend_from_slice(&0u32.to_be_bytes()); // action button
    m.extend_from_slice(&0u32.to_be_bytes()); // buttons
    Some(m)
}

/// A scroll at `x`,`y` by `dx`,`dy` fractions of the screen (a page's wheel): Android's axes run the other way
/// and count notches (±16 at most).
pub fn scroll(dx: f64, dy: f64, x: f64, y: f64, sw: u32, sh: u32) -> Option<Vec<u8>> {
    if ![dx, dy, x, y].iter().all(|v| v.is_finite()) || sw == 0 || sh == 0 {
        return None;
    }
    let fp = |v: f64| -> [u8; 2] {
        let n = (-v * 12.0).clamp(-16.0, 16.0) / 16.0;
        #[allow(clippy::cast_possible_truncation)]
        let i = (n * 32767.0).round() as i16;
        i.to_be_bytes()
    };
    let mut m = vec![3];
    position(&mut m, x, y, sw, sh);
    m.extend_from_slice(&fp(dx));
    m.extend_from_slice(&fp(dy));
    m.extend_from_slice(&0u32.to_be_bytes());
    Some(m)
}

/// One key event (`down` or up) of an Android keycode.
pub fn keycode(code: u32, down: bool) -> Vec<u8> {
    let mut m = vec![0, u8::from(!down)];
    m.extend_from_slice(&code.to_be_bytes());
    m.extend_from_slice(&0u32.to_be_bytes()); // repeat
    m.extend_from_slice(&0u32.to_be_bytes()); // meta state
    m
}

/// Text typed as it is (the server injects it as key events or, past ASCII, as text): at most 300 bytes a
/// message, cut on a character boundary.
pub fn text(s: &str) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let mut part = String::new();
    for c in s.chars() {
        if part.len() + c.len_utf8() > 300 {
            out.push(std::mem::take(&mut part));
        }
        part.push(c);
    }
    if !part.is_empty() {
        out.push(part);
    }
    out.into_iter()
        .map(|p| {
            let mut m = vec![1];
            m.extend_from_slice(&u32::try_from(p.len()).unwrap_or(0).to_be_bytes());
            m.extend_from_slice(p.as_bytes());
            m
        })
        .collect()
}

/// Turns the device a quarter (the server picks the next orientation).
pub fn rotate() -> Vec<u8> {
    vec![11]
}

/// Asks the encoder for a new session: a fresh config and key frame (a page joining or one that fell behind).
pub fn reset_video() -> Vec<u8> {
    vec![17]
}

/// Android keycodes for the named keys a page sends, and the device buttons.
pub fn named(key: &str) -> Option<u32> {
    Some(match key {
        "Enter" => 66,
        "Backspace" => 67,
        "Tab" => 61,
        "Escape" => 111,
        "Delete" => 112,
        "ArrowUp" => 19,
        "ArrowDown" => 20,
        "ArrowLeft" => 21,
        "ArrowRight" => 22,
        "Home" => 122,
        "End" => 123,
        "PageUp" => 92,
        "PageDown" => 93,
        // buttons
        "home" => 3,
        "back" => 4,
        "apps" => 187,
        "lock" | "power" => 26,
        "volumeUp" => 24,
        "volumeDown" => 25,
        _ => return None,
    })
}

/// What the video socket carries, packet by packet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Packet {
    /// a new capture session: the screen's size now (a rotation starts one)
    Session { width: u32, height: u32 },
    /// encoded video: `config` holds SPS/PPS for the next frame, `key` a frame that decodes alone
    Media { config: bool, key: bool, pts: u64, data: Vec<u8> },
}

impl Packet {
    /// Back on the wire as the server sent it (what a page reads).
    pub fn bytes(&self) -> Vec<u8> {
        match self {
            Self::Session { width, height } => {
                let mut b = vec![0x80, 0, 0, 0];
                b.extend_from_slice(&width.to_be_bytes());
                b.extend_from_slice(&height.to_be_bytes());
                b
            }
            Self::Media { config, key, pts, data } => {
                let mut head = pts & ((1 << 61) - 1);
                if *config {
                    head |= 1 << 62;
                }
                if *key {
                    head |= 1 << 61;
                }
                let mut b = Vec::with_capacity(12 + data.len());
                b.extend_from_slice(&head.to_be_bytes());
                b.extend_from_slice(&u32::try_from(data.len()).unwrap_or(0).to_be_bytes());
                b.extend_from_slice(data);
                b
            }
        }
    }
}

/// The longest packet wisp takes: a 4K key frame at a high rate is well under it.
const MAX_PACKET: usize = 16 << 20;

/// Reads the video socket as it comes in: first the dummy byte (forward tunnel) and the codec id, then packets.
#[derive(Debug, Default)]
pub struct VideoReader {
    buf: Vec<u8>,
    started: bool,
    pub codec: Option<u32>,
}

impl VideoReader {
    /// Feeds bytes; returns the whole packets now in. `Err` when the stream can't be read (wrong codec, a
    /// packet too big): the connection is done.
    pub fn feed(&mut self, bytes: &[u8]) -> Result<Vec<Packet>, String> {
        self.buf.extend_from_slice(bytes);
        let mut out = Vec::new();
        let mut at = 0;
        if !self.started {
            if self.buf.len() < 5 {
                return Ok(out);
            }
            let codec = u32::from_be_bytes([self.buf[1], self.buf[2], self.buf[3], self.buf[4]]);
            if codec != 0x6832_3634 {
                return Err(format!("the server streams codec {codec:#x}, not H.264"));
            }
            self.codec = Some(codec);
            self.started = true;
            at = 5;
        }
        loop {
            let rest = &self.buf[at..];
            if rest.len() < 12 {
                break;
            }
            if rest[0] & 0x80 != 0 {
                let width = u32::from_be_bytes([rest[4], rest[5], rest[6], rest[7]]);
                let height = u32::from_be_bytes([rest[8], rest[9], rest[10], rest[11]]);
                out.push(Packet::Session { width, height });
                at += 12;
                continue;
            }
            let head = u64::from_be_bytes([rest[0], rest[1], rest[2], rest[3], rest[4], rest[5], rest[6], rest[7]]);
            let len = u32::from_be_bytes([rest[8], rest[9], rest[10], rest[11]]) as usize;
            if len > MAX_PACKET {
                return Err(format!("a video packet of {len} bytes"));
            }
            if rest.len() < 12 + len {
                break;
            }
            out.push(Packet::Media {
                config: head & (1 << 62) != 0,
                key: head & (1 << 61) != 0,
                pts: head & ((1 << 61) - 1),
                data: rest[12..12 + len].to_vec(),
            });
            at += 12 + len;
        }
        self.buf.drain(..at);
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_touch_is_32_bytes_in_pixels_of_the_streamed_screen() {
        let m = touch("begin", 0.5, 0.25, 720, 1280).unwrap_or_default();
        assert_eq!(m.len(), 32);
        assert_eq!(&m[..2], &[2, ACTION_DOWN]);
        assert_eq!(&m[2..10], &(u64::MAX - 1).to_be_bytes());
        assert_eq!(&m[10..14], &360i32.to_be_bytes());
        assert_eq!(&m[14..18], &320i32.to_be_bytes());
        assert_eq!(&m[18..22], &[0x02, 0xd0, 0x05, 0x00]);
        assert_eq!(&m[22..24], &[0xff, 0xff]);
        let up = touch("end", 1.0, 1.0, 720, 1280).unwrap_or_default();
        assert_eq!((&up[10..14], &up[22..24]), (&719i32.to_be_bytes()[..], &[0u8, 0][..]), "the edge stays on screen, no pressure up");
        assert!(touch("tap", 0.5, 0.5, 720, 1280).is_none());
        assert!(touch("move", f64::NAN, 0.5, 720, 1280).is_none());
    }

    #[test]
    fn a_wheel_down_scrolls_android_down() {
        let m = scroll(0.0, 0.25, 0.5, 0.5, 100, 200).unwrap_or_default();
        assert_eq!(m.len(), 21);
        let v = i16::from_be_bytes([m[15], m[16]]);
        assert!(v < 0, "{v}");
    }

    #[test]
    fn text_goes_in_300_byte_messages_cut_between_characters() {
        let long = "é".repeat(200);
        let parts = text(&long);
        assert_eq!(parts.len(), 2);
        assert_eq!(u32::from_be_bytes([parts[0][1], parts[0][2], parts[0][3], parts[0][4]]), 300);
        assert_eq!(keycode(66, true), vec![0, 0, 0, 0, 0, 66, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(named("back"), Some(4));
    }

    #[test]
    fn the_video_stream_reads_in_any_split() {
        let mut wire = vec![0u8, 0x68, 0x32, 0x36, 0x34];
        let s = Packet::Session { width: 720, height: 1280 };
        let c = Packet::Media { config: true, key: false, pts: 0, data: vec![0, 0, 0, 1, 0x67] };
        let k = Packet::Media { config: false, key: true, pts: 33_000, data: vec![9; 3000] };
        for p in [&s, &c, &k] {
            wire.extend(p.bytes());
        }
        for split in [1, 7, 13, 2999, wire.len()] {
            let mut r = VideoReader::default();
            let mut got = Vec::new();
            for chunk in wire.chunks(split) {
                got.extend(r.feed(chunk).unwrap_or_default());
            }
            assert_eq!(got, vec![s.clone(), c.clone(), k.clone()], "split {split}");
        }
        assert!(VideoReader::default().feed(&[0, 0, 0x61, 0x76, 0x31]).is_err(), "AV1 isn't read");
    }

    #[test]
    fn the_server_runs_one_session_per_scid() {
        let a = server_args(0xdead_beef);
        assert_eq!(a[0], VERSION);
        assert!(a.contains(&"scid=5eadbeef".to_owned()));
        assert_eq!(socket(0x1234), "localabstract:scrcpy_00001234");
    }
}

//! The little WebSocket wisp speaks to serve-sim's input channel (RFC 6455, the client side): the opening request,
//! masked binary frames out, and the server's frames in. Only what that channel uses: binary and close, no
//! fragments out, no extensions.

/// The opening request for `path` on `host` (`127.0.0.1:3911`). The key is fixed: the server only echoes its hash,
/// and wisp doesn't check it (a loopback server wisp started).
pub fn handshake(host: &str, path: &str) -> String {
    format!(
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: d2lzcC1kZXZpY2VzLWtleQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
    )
}

/// Whether the server's answer (its head, up to the blank line) accepted the upgrade.
pub fn accepted(head: &str) -> bool {
    head.lines().next().is_some_and(|l| l.starts_with("HTTP/1.1 101"))
}

/// A masked binary frame of `payload`, with `mask` (any 4 bytes: the server unmasks it).
pub fn frame(payload: &[u8], mask: [u8; 4]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 14);
    out.push(0x82); // FIN, binary
    let n = payload.len();
    if n < 126 {
        out.push(0x80 | u8::try_from(n).unwrap_or(0));
    } else if let Ok(n16) = u16::try_from(n) {
        out.push(0x80 | 0x7e);
        out.extend_from_slice(&n16.to_be_bytes());
    } else {
        out.push(0x80 | 0x7f);
        out.extend_from_slice(&(n as u64).to_be_bytes());
    }
    out.extend_from_slice(&mask);
    out.extend(payload.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
    out
}

/// A frame read from the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum In {
    Binary(Vec<u8>),
    Text(String),
    Ping(Vec<u8>),
    Close,
}

/// Reads whole frames off the front of `buf` (what came so far), leaving a partial one there.
pub fn read(buf: &mut Vec<u8>) -> Vec<In> {
    let mut out = Vec::new();
    while let Some((frame, used)) = one(buf) {
        buf.drain(..used);
        if let Some(f) = frame {
            out.push(f);
        }
    }
    out
}

fn one(b: &[u8]) -> Option<(Option<In>, usize)> {
    if b.len() < 2 {
        return None;
    }
    let op = b[0] & 0x0f;
    let masked = b[1] & 0x80 != 0;
    let (len, mut at) = match b[1] & 0x7f {
        126 => (usize::from(u16::from_be_bytes([*b.get(2)?, *b.get(3)?])), 4),
        127 => {
            let mut x = [0u8; 8];
            x.copy_from_slice(b.get(2..10)?);
            (usize::try_from(u64::from_be_bytes(x)).ok()?, 10)
        }
        n => (usize::from(n), 2),
    };
    let mask = if masked {
        let m = [*b.get(at)?, *b.get(at + 1)?, *b.get(at + 2)?, *b.get(at + 3)?];
        at += 4;
        Some(m)
    } else {
        None
    };
    let end = at.checked_add(len)?;
    let mut data = b.get(at..end)?.to_vec();
    if let Some(m) = mask {
        for (i, x) in data.iter_mut().enumerate() {
            *x ^= m[i % 4];
        }
    }
    let f = match op {
        0x2 => Some(In::Binary(data)),
        0x1 => Some(In::Text(String::from_utf8_lossy(&data).into_owned())),
        0x8 => Some(In::Close),
        0x9 => Some(In::Ping(data)),
        _ => None, // pong, continuation: nothing the channel sends
    };
    Some((f, end))
}

/// A pong for a ping's `data` (masked, as every client frame is).
pub fn pong(data: &[u8], mask: [u8; 4]) -> Vec<u8> {
    let mut f = frame(data, mask);
    f[0] = 0x8A;
    f
}

#[cfg(test)]
mod tests {
    use super::*;

    /// what a server reading a client frame sees: unmasked
    fn unmask(f: &[u8]) -> Vec<u8> {
        let mut b = f.to_vec();
        b[1] &= 0x7f;
        let (len, at) = match f[1] & 0x7f {
            126 => (usize::from(u16::from_be_bytes([f[2], f[3]])), 4),
            127 => {
                let mut x = [0u8; 8];
                x.copy_from_slice(&f[2..10]);
                (usize::try_from(u64::from_be_bytes(x)).unwrap_or(0), 10)
            }
            n => (usize::from(n), 2),
        };
        let m = [f[at], f[at + 1], f[at + 2], f[at + 3]];
        let data: Vec<u8> = f[at + 4..at + 4 + len].iter().enumerate().map(|(i, x)| x ^ m[i % 4]).collect();
        let mut out = b[..at].to_vec();
        out.extend(data);
        out
    }

    #[test]
    fn a_frame_round_trips_at_every_length_form() {
        for n in [0usize, 5, 125, 126, 300, 70_000] {
            let payload: Vec<u8> = (0..n).map(|i| u8::try_from(i % 251).unwrap_or(0)).collect();
            let f = frame(&payload, [1, 2, 3, 4]);
            assert_eq!(f[0], 0x82);
            assert_ne!(f[1] & 0x80, 0, "a client's frames are masked");
            let mut buf = unmask(&f);
            assert_eq!(read(&mut buf), vec![In::Binary(payload)], "{n} bytes");
            assert_eq!(buf.len(), 0);
        }
    }

    #[test]
    fn partial_frames_wait_and_several_come_out_in_order() {
        let mut a = vec![0x82, 3, 9, 8, 7];
        a.extend([0x89, 1, 5]); // a ping
        a.extend([0x82, 4, 1]); // half of one
        let mut buf = a;
        assert_eq!(read(&mut buf), vec![In::Binary(vec![9, 8, 7]), In::Ping(vec![5])]);
        assert_eq!(buf, vec![0x82, 4, 1], "the half stays");
        buf.extend([2, 3, 4]);
        assert_eq!(read(&mut buf), vec![In::Binary(vec![1, 2, 3, 4])]);
        let mut close = vec![0x88, 0];
        assert_eq!(read(&mut close), vec![In::Close]);
    }

    #[test]
    fn the_upgrade_is_asked_for_and_read() {
        let h = handshake("127.0.0.1:3911", "/helper/U/ws");
        assert!(h.starts_with("GET /helper/U/ws HTTP/1.1\r\n") && h.contains("Upgrade: websocket") && h.ends_with("\r\n\r\n"));
        assert!(accepted("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket"));
        assert!(!accepted("HTTP/1.1 404 Not Found"));
        assert_eq!(pong(&[1], [0; 4])[0], 0x8A);
    }
}

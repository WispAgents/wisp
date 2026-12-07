//! serve-sim's input channel: binary WebSocket messages, a tag byte then JSON (its `device-session.ts`): a touch at a
//! fraction of the screen, a button, a key's HID usage, an orientation, a scroll. And the screen's size it pushes back.

use serde_json::{Value, json};

use crate::keys::Key;

fn msg(tag: u8, body: &Value) -> Vec<u8> {
    let mut out = vec![tag];
    out.extend_from_slice(body.to_string().as_bytes());
    out
}

/// A touch: `begin`, `move` or `end`, at `x`,`y` in 0..1 of the screen (clamped).
pub fn touch(phase: &str, x: f64, y: f64) -> Option<Vec<u8>> {
    if !matches!(phase, "begin" | "move" | "end") || !x.is_finite() || !y.is_finite() {
        return None;
    }
    Some(msg(0x03, &json!({ "type": phase, "x": x.clamp(0.0, 1.0), "y": y.clamp(0.0, 1.0) })))
}

/// A point as the user sees the screen (turned to `orientation`) → the same point on the device's portrait frame,
/// which is what serve-sim's touches are in (its CLI maps the same way).
pub fn upright(orientation: &str, x: f64, y: f64) -> (f64, f64) {
    match orientation {
        "landscape_left" => (y, 1.0 - x),
        "landscape_right" => (1.0 - y, x),
        "portrait_upside_down" => (1.0 - x, 1.0 - y),
        _ => (x, y),
    }
}

/// How far a page turns the portrait frame to show it as the user sees it, in degrees clockwise.
pub fn turn(orientation: &str) -> i32 {
    match orientation {
        "landscape_left" => 90,
        "landscape_right" => -90,
        "portrait_upside_down" => 180,
        _ => 0,
    }
}

/// The buttons serve-sim presses by name.
pub const BUTTONS: &[&str] = &["home", "lock", "siri", "volumeUp", "volumeDown", "app_switcher"];

pub fn button(name: &str) -> Option<Vec<u8>> {
    BUTTONS.contains(&name).then(|| msg(0x04, &json!({ "button": name })))
}

pub fn key(k: Key) -> Vec<u8> {
    msg(0x06, &json!({ "type": if k.down { "down" } else { "up" }, "usage": k.usage }))
}

pub const ORIENTATIONS: &[&str] = &["portrait", "portrait_upside_down", "landscape_left", "landscape_right"];

pub fn rotate(orientation: &str) -> Option<Vec<u8>> {
    ORIENTATIONS.contains(&orientation).then(|| msg(0x07, &json!({ "orientation": orientation })))
}

/// A scroll of `dx`,`dy` fractions of the screen, at `x`,`y`.
pub fn scroll(dx: f64, dy: f64, x: f64, y: f64) -> Option<Vec<u8>> {
    if ![dx, dy, x, y].iter().all(|v| v.is_finite()) {
        return None;
    }
    Some(msg(0x0b, &json!({ "dx": dx.clamp(-1.0, 1.0), "dy": dy.clamp(-1.0, 1.0), "x": x.clamp(0.0, 1.0), "y": y.clamp(0.0, 1.0) })))
}

/// The screen's size and orientation, from serve-sim's config message (tag 0x82): `(width, height, orientation)`.
pub fn config(msg: &[u8]) -> Option<(f64, f64, String)> {
    let (&tag, body) = msg.split_first()?;
    if tag != 0x82 {
        return None;
    }
    let cfg: Value = serde_json::from_slice(body).ok()?;
    let width = cfg.get("width")?.as_f64()?;
    let height = cfg.get("height")?.as_f64()?;
    let orientation = cfg.get("orientation").and_then(Value::as_str).unwrap_or("portrait").to_owned();
    Some((width, height, orientation))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(m: &[u8]) -> Value {
        serde_json::from_slice(&m[1..]).unwrap_or_default()
    }

    #[test]
    fn a_touch_is_tag_3_with_its_place_clamped() {
        let m = touch("begin", 0.5, 1.4).unwrap_or_default();
        assert_eq!(m[0], 0x03);
        assert_eq!(body(&m), json!({ "type": "begin", "x": 0.5, "y": 1.0 }));
        assert!(touch("tap", 0.1, 0.1).is_none());
        assert!(touch("move", f64::NAN, 0.1).is_none());
    }

    #[test]
    fn buttons_keys_rotation_and_scroll_have_their_tags() {
        assert_eq!(button("home").map(|m| m[0]), Some(0x04));
        assert!(button("selfdestruct").is_none());
        let k = key(Key { down: true, usage: 4 });
        assert_eq!((k[0], body(&k)), (0x06, json!({ "type": "down", "usage": 4 })));
        assert_eq!(rotate("landscape_left").map(|m| m[0]), Some(0x07));
        assert!(rotate("sideways").is_none());
        assert_eq!(scroll(0.0, -0.2, 0.5, 0.5).map(|m| m[0]), Some(0x0b));
    }

    #[test]
    fn a_point_seen_turned_lands_on_the_portrait_frame() {
        // the top-left corner as seen, in each orientation
        assert_eq!(upright("portrait", 0.0, 0.0), (0.0, 0.0));
        assert_eq!(upright("landscape_left", 0.0, 0.0), (0.0, 1.0));
        assert_eq!(upright("landscape_right", 0.0, 0.0), (1.0, 0.0));
        assert_eq!(upright("portrait_upside_down", 0.0, 0.0), (1.0, 1.0));
        assert_eq!(upright("landscape_left", 0.5, 0.5), (0.5, 0.5), "the middle stays");
        assert_eq!((turn("landscape_left"), turn("portrait")), (90, 0));
    }

    #[test]
    fn the_screen_config_reads_back() {
        let mut m = vec![0x82];
        m.extend(br#"{"width":402,"height":874,"orientation":"portrait"}"#);
        assert_eq!(config(&m), Some((402.0, 874.0, "portrait".to_owned())));
        assert_eq!(config(&[0x03]), None);
    }
}

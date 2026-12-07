//! An Android screen's elements, from `uiautomator dump`'s XML, in the shape `devices.ui` answers for iOS too (the
//! design stage reads one): `type` (the class's short name), `AXLabel` (content description, else text),
//! `AXValue` (text), `AXUniqueId` (resource id) and `frame` in pixels, with `children`.

use quick_xml::XmlVersion;
use quick_xml::events::{BytesStart, Event};
use serde_json::{Map, Value, json};

/// `[x1,y1][x2,y2]` as x, y, width, height.
pub fn bounds(b: &str) -> Option<(f64, f64, f64, f64)> {
    let n: Vec<f64> =
        b.split(|c: char| !(c.is_ascii_digit() || c == '-')).filter(|s| !s.is_empty()).filter_map(|s| s.parse().ok()).collect();
    let [x1, y1, x2, y2] = n[..] else { return None };
    (x2 >= x1 && y2 >= y1).then_some((x1, y1, x2 - x1, y2 - y1))
}

fn node(e: &BytesStart<'_>) -> Map<String, Value> {
    let mut attrs = std::collections::HashMap::new();
    for a in e.attributes().flatten() {
        let k: String = a.key.as_ref().to_owned();
        let v = a.normalized_value(XmlVersion::Implicit1_0).map(std::borrow::Cow::into_owned).unwrap_or_default();
        attrs.insert(k, v);
    }
    let get = |k: &str| attrs.get(k).map(String::as_str).filter(|s| !s.is_empty());
    let mut m = Map::new();
    let class = get("class").unwrap_or("View");
    m.insert("type".into(), json!(class.rsplit('.').next().unwrap_or(class)));
    if let Some(l) = get("content-desc").or_else(|| get("text")) {
        m.insert("AXLabel".into(), json!(l));
    }
    if let Some(t) = get("text") {
        m.insert("AXValue".into(), json!(t));
    }
    if let Some(id) = get("resource-id") {
        m.insert("AXUniqueId".into(), json!(id));
    }
    if let Some((x, y, w, h)) = get("bounds").and_then(bounds) {
        m.insert("frame".into(), json!({ "x": x, "y": y, "width": w, "height": h }));
    }
    m
}

/// The tree in a dump; anything before `<?xml` (the tool's chatter) or after the hierarchy is skipped.
pub fn tree(dump: &str) -> Result<Value, String> {
    let start = dump.find('<').ok_or("uiautomator dumped nothing")?;
    let mut r = quick_xml::Reader::from_str(&dump[start..]);
    let mut stack: Vec<Map<String, Value>> = Vec::new();
    let mut roots: Vec<Value> = Vec::new();
    let push = |stack: &mut Vec<Map<String, Value>>, roots: &mut Vec<Value>, n: Map<String, Value>| {
        if let Some(parent) = stack.last_mut() {
            let kids = parent.entry("children").or_insert_with(|| json!([]));
            if let Some(a) = kids.as_array_mut() {
                a.push(Value::Object(n));
            }
        } else {
            roots.push(Value::Object(n));
        }
    };
    loop {
        match r.read_event() {
            Ok(Event::Start(e)) if e.name().as_ref() == "node" => {
                if stack.len() > 128 {
                    return Err("the screen's tree is too deep".into());
                }
                stack.push(node(&e));
            }
            Ok(Event::Empty(e)) if e.name().as_ref() == "node" => push(&mut stack, &mut roots, node(&e)),
            Ok(Event::End(e)) if e.name().as_ref() == "node" => {
                if let Some(n) = stack.pop() {
                    push(&mut stack, &mut roots, n);
                }
            }
            Ok(Event::End(e)) if e.name().as_ref() == "hierarchy" => break,
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(e) => {
                if roots.is_empty() {
                    return Err(format!("uiautomator's dump: {e}"));
                }
                break;
            }
        }
    }
    if roots.is_empty() {
        return Err("uiautomator dumped no elements".into());
    }
    Ok(Value::Array(roots))
}

/// The display's size as seen, in pixels: `wm size`'s answer (an override wins over the physical size), turned by the
/// dump's `rotation` (1 and 3 are sideways).
pub fn display(wm_size: &str, dump: &str) -> Option<(f64, f64)> {
    let line = wm_size.lines().rfind(|l| l.contains("size:"))?;
    let (w, h) = line.rsplit(':').next()?.trim().split_once('x')?;
    let (w, h): (f64, f64) = (w.trim().parse().ok()?, h.trim().parse().ok()?);
    let rotation = dump.split("rotation=\"").nth(1).and_then(|r| r.chars().next());
    Some(if matches!(rotation, Some('1' | '3')) { (h, w) } else { (w, h) })
}

/// The tree under one root the size of the display: a dump holds only the window in front, and a dialog's window is
/// smaller than the screen (its frame read as the screen's, and every element in it as off screen).
pub fn on_display(tree: Value, display: Option<(f64, f64)>) -> Value {
    let Some((w, h)) = display else { return tree };
    json!([{ "type": "Screen", "frame": { "x": 0.0, "y": 0.0, "width": w, "height": h }, "children": tree }])
}

#[cfg(test)]
mod tests {
    use super::*;

    const DUMP: &str = r#"<?xml version='1.0' encoding='UTF-8' standalone='yes' ?><hierarchy rotation="0"><node index="0" text="" resource-id="" class="android.widget.FrameLayout" package="com.android.chrome" content-desc="" bounds="[0,0][1080,2400]"><node index="0" text="Search or type URL" resource-id="com.android.chrome:id/search_box_text" class="android.widget.EditText" content-desc="" bounds="[42,300][1038,420]" /><node index="1" text="" resource-id="" class="android.widget.ImageButton" content-desc="Tom &amp; Jerry's tab" bounds="[900,120][1020,240]"/></node></hierarchy>UI hierchary dumped to: /dev/tty"#;

    #[test]
    fn a_dump_reads_as_the_tree_ios_answers() {
        let t = tree(DUMP).unwrap_or_default();
        assert_eq!(t[0]["type"], "FrameLayout");
        assert_eq!(t[0]["frame"], json!({ "x": 0.0, "y": 0.0, "width": 1080.0, "height": 2400.0 }));
        let kids = &t[0]["children"];
        assert_eq!(kids[0]["AXLabel"], "Search or type URL");
        assert_eq!(kids[0]["AXUniqueId"], "com.android.chrome:id/search_box_text");
        assert_eq!(kids[0]["frame"]["width"], 996.0);
        assert_eq!(kids[1]["AXLabel"], "Tom & Jerry's tab");
        assert!(kids[1].get("AXValue").is_none());
    }

    #[test]
    fn a_dialog_sits_on_the_whole_display() {
        let dialog = r#"<hierarchy rotation="0"><node class="android.widget.FrameLayout" bounds="[28,994][1052,1508]"><node class="android.widget.Button" text="OK" bounds="[70,1319][1010,1445]"/></node></hierarchy>"#;
        let d = display("Physical size: 1080x2424\n", dialog);
        assert_eq!(d, Some((1080.0, 2424.0)));
        let t = on_display(tree(dialog).unwrap_or_default(), d);
        assert_eq!(t[0]["frame"]["height"], 2424.0);
        assert_eq!(t[0]["children"][0]["children"][0]["AXLabel"], "OK");
        assert_eq!(display("Physical size: 1080x2424\nOverride size: 720x1600", "<hierarchy rotation=\"1\">"), Some((1600.0, 720.0)));
        assert_eq!(display("error", dialog), None);
    }

    #[test]
    fn chatter_and_bad_bounds_are_left_out() {
        assert!(tree("ERROR: could not get idle state.").is_err());
        assert_eq!(bounds("[10,20][5,40]"), None);
        assert_eq!(bounds("[0,63][1080,2337]"), Some((0.0, 63.0, 1080.0, 2274.0)));
    }
}

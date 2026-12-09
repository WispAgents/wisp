//! The little of EC2's, IAM's and STS's XML answers wisp reads: a tree of elements by local name, their text joined.
//! No DTDs, no entities beyond XML's own (quick-xml expands none).

use quick_xml::events::Event;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct El {
    pub name: String,
    pub text: String,
    pub children: Vec<El>,
}

impl El {
    /// The first child named `name`.
    pub fn child(&self, name: &str) -> Option<&El> {
        self.children.iter().find(|c| c.name == name)
    }
    /// The trimmed text of the first child named `name`, if not empty.
    pub fn text_of(&self, name: &str) -> Option<&str> {
        self.child(name).map(|c| c.text.trim()).filter(|t| !t.is_empty())
    }
    /// Every element named `name` at any depth, in document order.
    pub fn all<'a>(&'a self, name: &str) -> Vec<&'a El> {
        let mut out = Vec::new();
        self.walk(name, &mut out);
        out
    }
    fn walk<'a>(&'a self, name: &str, out: &mut Vec<&'a El>) {
        for c in &self.children {
            if c.name == name {
                out.push(c);
            }
            c.walk(name, out);
        }
    }
    /// The trimmed text of the first element named `name` at any depth.
    pub fn find(&self, name: &str) -> Option<&str> {
        self.all(name).into_iter().map(|e| e.text.trim()).find(|t| !t.is_empty())
    }
    /// `<{set}><item>…</item></{set}>`: AWS's lists, the items of the first set named so.
    pub fn items<'a>(&'a self, set: &str) -> Vec<&'a El> {
        self.all(set).first().map(|s| s.children.iter().filter(|c| c.name == "item" || c.name == "member").collect()).unwrap_or_default()
    }
}

fn local(n: &str) -> String {
    n.rsplit(':').next().unwrap_or_default().to_owned()
}

/// The document's root element; None when it isn't XML (an HTML error page, an empty body).
pub fn parse(text: &str) -> Option<El> {
    let mut r = quick_xml::Reader::from_str(text);
    let mut stack: Vec<El> = Vec::new();
    loop {
        match r.read_event().ok()? {
            Event::Start(e) => {
                if stack.len() > 64 {
                    return None;
                }
                stack.push(El { name: local(e.local_name().as_ref()), ..El::default() });
            }
            Event::Empty(e) => {
                let el = El { name: local(e.local_name().as_ref()), ..El::default() };
                match stack.last_mut() {
                    Some(top) => top.children.push(el),
                    None => return Some(el),
                }
            }
            Event::End(_) => {
                let el = stack.pop()?;
                match stack.last_mut() {
                    Some(top) => top.children.push(el),
                    None => return Some(el),
                }
            }
            Event::Text(t) => {
                if let Some(top) = stack.last_mut() {
                    top.text.push_str(&t.xml10_content());
                }
            }
            Event::CData(c) => {
                if let Some(top) = stack.last_mut() {
                    top.text.push_str(&c.into_inner());
                }
            }
            Event::GeneralRef(g) => {
                let name = g.xml10_content();
                let t = quick_xml::escape::resolve_predefined_entity(&name).map(str::to_owned).or_else(|| {
                    let n = name.strip_prefix('#')?;
                    let code = match n.strip_prefix('x') {
                        Some(h) => u32::from_str_radix(h, 16).ok()?,
                        None => n.parse().ok()?,
                    };
                    char::from_u32(code).map(String::from)
                })?;
                if let Some(top) = stack.last_mut() {
                    top.text.push_str(&t);
                }
            }
            Event::Eof => return None,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_aws_sets_text_and_entities() {
        let x = r#"<?xml version="1.0" encoding="UTF-8"?>
<DescribeVpcsResponse xmlns="http://ec2.amazonaws.com/doc/2016-11-15/">
  <vpcSet><item><vpcId>vpc-1</vpcId><isDefault>true</isDefault></item><item><vpcId>vpc-2</vpcId></item></vpcSet>
  <note>a &amp; b &#65;</note><empty/>
</DescribeVpcsResponse>"#;
        let d = parse(x).unwrap();
        assert_eq!(d.name, "DescribeVpcsResponse");
        let v = d.items("vpcSet");
        assert_eq!(v.iter().filter_map(|i| i.text_of("vpcId")).collect::<Vec<_>>(), ["vpc-1", "vpc-2"]);
        assert_eq!(d.find("note"), Some("a & b A"));
        assert!(parse("<html><body>oops").is_none() && parse("").is_none());
    }
}

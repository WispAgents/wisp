//! A small, strict XML tree for SAML (ADR-0154), built from `quick-xml`'s tokens so every element keeps its qualified
//! name, its namespace declarations and its attributes as written: what canonicalization (`c14n.rs`) needs.
//!
//! Refused outright: a DOCTYPE (so no external entities, no entity expansion), any entity but XML's five and character
//! references, processing instructions, mismatched tags, more than one root, deeper than 64 levels or more than 20 000
//! nodes. Comments are dropped (exclusive canonicalization without comments never sees them).
use std::borrow::Cow;

use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

use crate::error::{Result, bad};

const MAX_DEPTH: usize = 64;
const MAX_NODES: usize = 20_000;

/// One attribute as written: its qualified name and its normalized value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attr {
    pub qname: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    El(Element),
    Text(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Element {
    /// as written: `saml:Assertion`, `Response`
    pub qname: String,
    /// the namespace declarations on this element: (prefix, uri), `""` the default
    pub ns: Vec<(String, String)>,
    /// its other attributes
    pub attrs: Vec<Attr>,
    pub children: Vec<Node>,
}

pub fn split(qname: &str) -> (&str, &str) {
    qname.split_once(':').unwrap_or(("", qname))
}

impl Element {
    pub fn prefix(&self) -> &str {
        split(&self.qname).0
    }
    pub fn local(&self) -> &str {
        split(&self.qname).1
    }
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|a| a.qname == name).map(|a| a.value.as_str())
    }
    pub fn elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|n| if let Node::El(e) = n { Some(e) } else { None })
    }
    /// Children named `local` in namespace `ns` (resolved with `scope`, the declarations above and on this element).
    pub fn kids<'a>(&'a self, scope: &'a Scope, ns: &'a str, local: &'a str) -> impl Iterator<Item = &'a Element> + 'a {
        let inner = scope.with(self);
        self.elements().filter(move |e| e.local() == local && inner.with(e).uri(e.prefix()) == Some(ns))
    }
    /// All the text in it.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for c in &self.children {
            match c {
                Node::Text(t) => out.push_str(t),
                Node::El(e) => out.push_str(&e.text()),
            }
        }
        out
    }
}

/// The namespace declarations in scope at an element: innermost last.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Scope(pub Vec<(String, String)>);

impl Scope {
    /// The scope inside `e` (its own declarations added).
    #[must_use]
    pub fn with(&self, e: &Element) -> Self {
        let mut s = self.0.clone();
        s.extend(e.ns.iter().cloned());
        Self(s)
    }
    /// The URI `prefix` means here (`""`: the default namespace; `xml` is fixed).
    pub fn uri(&self, prefix: &str) -> Option<&str> {
        if prefix == "xml" {
            return Some("http://www.w3.org/XML/1998/namespace");
        }
        self.0.iter().rev().find(|(p, _)| p == prefix).map(|(_, u)| u.as_str()).filter(|u| !u.is_empty() || prefix.is_empty())
    }
}

/// An element's namespace declarations, and its other attributes.
type Attrs = (Vec<(String, String)>, Vec<Attr>);

fn attrs_of(b: &BytesStart<'_>) -> Result<Attrs> {
    let refuse = |why: String| bad(format!("The identity provider's XML isn't valid: {why}"), 400);
    let (mut ns, mut attrs) = (Vec::new(), Vec::new());
    for a in b.attributes().with_checks(true) {
        let a = a.map_err(|e| refuse(e.to_string()))?;
        let qname: String = a.key.as_ref().to_owned();
        let value = a.normalized_value(XmlVersion::Implicit1_0).map_err(|e| refuse(e.to_string()))?.into_owned();
        if qname == "xmlns" {
            ns.push((String::new(), value));
        } else if let Some(p) = qname.strip_prefix("xmlns:") {
            ns.push((p.to_owned(), value));
        } else {
            attrs.push(Attr { qname, value });
        }
    }
    Ok((ns, attrs))
}

fn char_ref(name: &str) -> Option<String> {
    let n = name.strip_prefix('#')?;
    let code = if let Some(h) = n.strip_prefix('x') { u32::from_str_radix(h, 16).ok()? } else { n.parse::<u32>().ok()? };
    char::from_u32(code).map(String::from)
}

/// The document's root element.
pub fn parse(text: &str) -> Result<Element> {
    let refuse = |why: &str| bad(format!("The identity provider's XML isn't valid: {why}"), 400);
    let mut r = Reader::from_str(text);
    r.config_mut().check_end_names = true;
    r.config_mut().expand_empty_elements = false;
    let mut stack: Vec<Element> = Vec::new();
    let mut root: Option<Element> = None;
    let mut nodes = 0usize;
    let push_text = |stack: &mut Vec<Element>, t: Cow<'_, str>| {
        if let Some(top) = stack.last_mut() {
            if let Some(Node::Text(last)) = top.children.last_mut() {
                last.push_str(&t);
            } else {
                top.children.push(Node::Text(t.into_owned()));
            }
        }
    };
    loop {
        nodes += 1;
        if nodes > MAX_NODES {
            return Err(refuse("too big"));
        }
        match r.read_event().map_err(|e| refuse(&e.to_string()))? {
            Event::Decl(_) | Event::Comment(_) => {}
            Event::DocType(_) => return Err(refuse("a DOCTYPE isn't allowed")),
            Event::PI(_) => return Err(refuse("a processing instruction isn't allowed")),
            Event::Start(b) | Event::Empty(b) if root.is_some() => {
                let _ = b;
                return Err(refuse("more than one root element"));
            }
            Event::Start(b) => {
                if stack.len() >= MAX_DEPTH {
                    return Err(refuse("too deep"));
                }
                let (ns, attrs) = attrs_of(&b)?;
                let qname: String = b.name().as_ref().to_owned();
                stack.push(Element { qname, ns, attrs, children: Vec::new() });
            }
            Event::Empty(b) => {
                let (ns, attrs) = attrs_of(&b)?;
                let qname: String = b.name().as_ref().to_owned();
                let e = Element { qname, ns, attrs, children: Vec::new() };
                match stack.last_mut() {
                    Some(top) => top.children.push(Node::El(e)),
                    None => root = Some(e),
                }
            }
            Event::End(_) => {
                let e = stack.pop().ok_or_else(|| refuse("an end tag with no start"))?;
                match stack.last_mut() {
                    Some(top) => top.children.push(Node::El(e)),
                    None => root = Some(e),
                }
            }
            Event::Text(t) => {
                if stack.is_empty() {
                    if t.xml10_content().trim().is_empty() {
                        continue;
                    }
                    return Err(refuse("text outside the root"));
                }
                push_text(&mut stack, t.xml10_content());
            }
            Event::CData(c) => {
                push_text(&mut stack, Cow::Owned(c.into_inner().into_owned()));
            }
            Event::GeneralRef(g) => {
                let name = g.xml10_content();
                let t = quick_xml::escape::resolve_predefined_entity(&name)
                    .map(str::to_owned)
                    .or_else(|| char_ref(&name))
                    .ok_or_else(|| refuse("an entity that isn't XML's own"))?;
                if stack.is_empty() {
                    return Err(refuse("text outside the root"));
                }
                push_text(&mut stack, Cow::Owned(t));
            }
            Event::Eof => break,
        }
    }
    if !stack.is_empty() {
        return Err(refuse("it ends inside an element"));
    }
    root.ok_or_else(|| refuse("no root element"))
}

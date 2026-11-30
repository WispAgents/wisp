//! Exclusive XML Canonicalization 1.0, without comments (<https://www.w3.org/TR/xml-exc-c14n/>): the bytes an XML
//! signature's digest and signature are over. Of an element's subtree, with one element left out (the enveloped
//! `Signature`), and an `InclusiveNamespaces` prefix list.
//!
//! - A namespace declaration is written on an element only where that element (or one of its attributes) uses the
//!   prefix, or the prefix list names it, and the nearest written ancestor didn't already declare it the same way;
//!   `xmlns=""` only where an unprefixed element sits under a written non-empty default.
//! - Declarations sorted by prefix (the default first), attributes by namespace URI then local name.
//! - Text escapes `&`, `<`, `>`, CR; attribute values `&`, `<`, `"`, TAB, LF, CR. Empty elements are a start and an end
//!   tag. No XML declaration, no comments.
use super::xml::{Element, Node, Scope, split};

/// What canonicalizing a subtree takes.
#[derive(Debug, Clone, Copy)]
pub struct Opts<'a> {
    /// the element left out (the enveloped signature), by identity
    pub skip: Option<&'a Element>,
    /// `InclusiveNamespaces PrefixList`: `#default` is the default namespace
    pub inclusive: &'a [String],
}

fn text_esc(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\r' => out.push_str("&#xD;"),
            c => out.push(c),
        }
    }
}

fn attr_esc(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '"' => out.push_str("&quot;"),
            '\t' => out.push_str("&#x9;"),
            '\n' => out.push_str("&#xA;"),
            '\r' => out.push_str("&#xD;"),
            c => out.push(c),
        }
    }
}

/// `e`, canonicalized; `scope` the declarations in scope above it (from the document's root).
pub fn canonicalize(e: &Element, scope: &Scope, o: Opts<'_>) -> String {
    let mut out = String::new();
    render(e, scope, &[], o, &mut out);
    out
}

fn render(e: &Element, outer: &Scope, rendered: &[(String, String)], o: Opts<'_>, out: &mut String) {
    if o.skip.is_some_and(|s| std::ptr::eq(s, e)) {
        return;
    }
    let scope = outer.with(e);
    // the prefixes this element uses: its own, and its prefixed attributes' (never xml or xmlns)
    let mut used: Vec<String> = vec![e.prefix().to_owned()];
    for a in &e.attrs {
        let (p, _) = split(&a.qname);
        if !p.is_empty() && p != "xml" && !used.iter().any(|u| u == p) {
            used.push(p.to_owned());
        }
    }
    for p in o.inclusive {
        let p = if p == "#default" { "" } else { p.as_str() };
        // an inclusive prefix is written only when it's declared here
        if !used.iter().any(|u| u == p) && scope.0.iter().any(|(q, _)| q == p) {
            used.push(p.to_owned());
        }
    }
    let before = |p: &str| rendered.iter().rev().find(|(q, _)| q == p).map(|(_, u)| u.as_str());
    let mut decls: Vec<(String, String)> = Vec::new();
    for p in &used {
        if p == "xml" {
            continue;
        }
        let uri = scope.uri(p).unwrap_or_default().to_owned();
        let write = if p.is_empty() { before("").unwrap_or_default() != uri } else { !uri.is_empty() && before(p) != Some(uri.as_str()) };
        if write {
            decls.push((p.clone(), uri));
        }
    }
    decls.sort_by(|a, b| a.0.cmp(&b.0));
    let mut attrs: Vec<(String, String, &str, &str)> = e
        .attrs
        .iter()
        .map(|a| {
            let (p, local) = split(&a.qname);
            let uri = if p.is_empty() { String::new() } else { scope.uri(p).unwrap_or_default().to_owned() };
            (uri, local.to_owned(), a.qname.as_str(), a.value.as_str())
        })
        .collect();
    attrs.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    out.push('<');
    out.push_str(&e.qname);
    for (p, uri) in &decls {
        out.push_str(if p.is_empty() { " xmlns" } else { " xmlns:" });
        out.push_str(p);
        out.push_str("=\"");
        attr_esc(uri, out);
        out.push('"');
    }
    for (_, _, q, v) in &attrs {
        out.push(' ');
        out.push_str(q);
        out.push_str("=\"");
        attr_esc(v, out);
        out.push('"');
    }
    out.push('>');
    let mut inner: Vec<(String, String)> = rendered.to_vec();
    inner.extend(decls);
    for c in &e.children {
        match c {
            Node::Text(t) => text_esc(t, out),
            Node::El(k) => render(k, &scope, &inner, o, out),
        }
    }
    out.push_str("</");
    out.push_str(&e.qname);
    out.push('>');
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::super::xml::parse;
    use super::*;

    fn c14n(xml: &str) -> String {
        canonicalize(&parse(xml).unwrap(), &Scope::default(), Opts { skip: None, inclusive: &[] })
    }

    #[test]
    fn exclusive_canonicalization_writes_only_used_namespaces_sorted_and_escaped() {
        // unused declarations go; used ones come once, sorted; attributes sorted by namespace then name
        assert_eq!(
            c14n(r#"<a:r xmlns:z="urn:z" xmlns:a="urn:a" xmlns:b="urn:b" b:y="2" x="1"><a:c/><b:d>t</b:d></a:r>"#),
            r#"<a:r xmlns:a="urn:a" xmlns:b="urn:b" x="1" b:y="2"><a:c></a:c><b:d>t</b:d></a:r>"#
        );
        // a redeclaration the same way isn't repeated; a different one is
        assert_eq!(
            c14n(r#"<r xmlns="urn:d"><k xmlns="urn:d"/><k xmlns="urn:e"/></r>"#),
            r#"<r xmlns="urn:d"><k></k><k xmlns="urn:e"></k></r>"#
        );
        // an unprefixed element under a written default gets xmlns=""
        assert_eq!(c14n(r#"<r xmlns="urn:d"><k xmlns=""/></r>"#), r#"<r xmlns="urn:d"><k xmlns=""></k></r>"#);
        // escaping, entities resolved, CDATA as text, comments gone, attribute whitespace normalized
        assert_eq!(
            c14n("<r a=\"x&quot;&lt;\ty\">1 &amp; 2 &gt; &#65;<![CDATA[<z>]]><!-- c --></r>"),
            "<r a=\"x&quot;&lt; y\">1 &amp; 2 &gt; A&lt;z&gt;</r>"
        );
    }

    #[test]
    fn the_skipped_element_and_inclusive_prefixes() {
        let doc =
            parse(r#"<a:r xmlns:a="urn:a" xmlns:ds="urn:ds" xmlns:xs="urn:xs"><a:v>1</a:v><ds:Signature><ds:x/></ds:Signature></a:r>"#)
                .unwrap();
        let sig = doc.elements().nth(1).unwrap();
        let out = canonicalize(&doc, &Scope::default(), Opts { skip: Some(sig), inclusive: &[] });
        assert_eq!(out, r#"<a:r xmlns:a="urn:a"><a:v>1</a:v></a:r>"#);
        let xs = ["xs".to_owned()];
        let out = canonicalize(&doc, &Scope::default(), Opts { skip: Some(sig), inclusive: &xs });
        assert_eq!(out, r#"<a:r xmlns:a="urn:a" xmlns:xs="urn:xs"><a:v>1</a:v></a:r>"#);
        // a subtree takes its prefixes' declarations from above it
        let v = doc.elements().next().unwrap();
        let above = Scope::default().with(&doc);
        assert_eq!(canonicalize(v, &above, Opts { skip: None, inclusive: &[] }), r#"<a:v xmlns:a="urn:a">1</a:v>"#);
    }

    #[test]
    fn hostile_xml_is_refused() {
        assert!(parse(r#"<!DOCTYPE r [<!ENTITY x "boom">]><r>&x;</r>"#).is_err(), "no DTD");
        assert!(parse("<r>&nbsp;</r>").is_err(), "no entity but XML's own");
        assert!(parse("<?evil x?><r/>").is_err());
        assert!(parse("<r/><r/>").is_err());
        assert!(parse("<r><a></b></r>").is_err());
        let deep = format!("{}{}", "<a>".repeat(70), "</a>".repeat(70));
        assert!(parse(&deep).is_err());
    }
}

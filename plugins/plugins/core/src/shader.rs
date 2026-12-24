//! A scene's shader (ADR-0234), read before it goes near a graphics card. A plugin writes one function,
//! `fn scene(s: Scene) -> vec3<f32>`, and the app puts it between a start and an end of its own, so it can't say how
//! strong it is or reach what else is drawn. What's checked here is what can hang a computer: a pixel's work has an end,
//! and it's a short one. What the app gets is the source without its comments, so nothing hides in one.

use std::collections::BTreeMap;

/// The longest source.
pub const MAX: usize = 64 * 1024;
/// The most rounds and calls one pixel may take in all.
pub const STEPS: u64 = 4_096;
/// The most rounds of one loop.
const ROUNDS: i64 = 256;
/// The most values its arrays hold, all of them multiplied: one may hold others.
const HELD: u64 = 16_384;

/// Names the app and its GPU library use around it.
const TAKEN: [&str; 8] = ["rune", "Rune", "u_rune", "t_src", "s_src", "t_tex", "wisp_", "fs_main"];

/// What the app gives a scene to use, by these names.
pub const GIVEN: [&str; 6] = ["ground", "ink", "accent", "dark", "picture", "Scene"];

/// Words WGSL keeps for later: a computer's own reader lets them through, a browser's refuses the whole shader.
const KEPT: &str = include_str!("../data/wgsl-kept.txt");

/// What WGSL has by itself: one of these made again would change what the app's own end of the shader does.
const BUILT_IN: &str = " f32 f16 i32 u32 bool vec2 vec3 vec4 vec2f vec3f vec4f vec2i vec3i vec4i vec2u vec3u vec4u vec2h vec3h vec4h \
 mat2x2 mat2x3 mat2x4 mat3x2 mat3x3 mat3x4 mat4x2 mat4x3 mat4x4 mat2x2f mat3x3f mat4x4f array atomic ptr sampler texture_2d \
 all any select arrayLength abs acos acosh asin asinh atan atanh atan2 ceil clamp cos cosh countLeadingZeros countOneBits \
 countTrailingZeros cross degrees determinant distance dot exp exp2 extractBits faceForward firstLeadingBit firstTrailingBit floor \
 fma fract frexp insertBits inverseSqrt ldexp length log log2 max min mix modf normalize pow quantizeToF16 radians reflect refract \
 reverseBits round saturate sign sin sinh smoothstep sqrt step tan tanh transpose trunc dpdx dpdxCoarse dpdxFine dpdy dpdyCoarse \
 dpdyFine fwidth fwidthCoarse fwidthFine textureDimensions textureGather textureLoad textureNumLayers textureNumLevels textureSample \
 textureSampleBias textureSampleGrad textureSampleLevel bitcast vec main ";

type Range = std::ops::Range<usize>;

/// The source with every comment a space. WGSL ends a line at more than `\n`, and its block comments nest.
fn bare(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut it = text.chars().peekable();
    let ends = |c: char| matches!(c, '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}');
    while let Some(c) = it.next() {
        match (c, it.peek()) {
            ('/', Some('/')) => {
                it.by_ref().find(|c| ends(*c));
                out.push('\n');
            }
            ('/', Some('*')) => {
                it.next();
                let mut deep = 1;
                while deep > 0 {
                    match (it.next(), it.peek()) {
                        (Some('/'), Some('*')) => deep += 1,
                        (Some('*'), Some('/')) => deep -= 1,
                        (None, _) => break,
                        _ => continue,
                    }
                    it.next();
                }
                out.push(' ');
            }
            _ => out.push(if ends(c) { '\n' } else { c }),
        }
    }
    out
}

/// Its words, numbers and signs.
fn tokens(t: &str) -> Vec<&str> {
    const PAIRS: [&str; 17] = ["++", "--", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "==", "<=", ">=", "!=", "->", "&&", "||"];
    let b = t.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    while i < b.len() {
        let from = i;
        if b[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b[i].is_ascii_digit() || (b[i] == b'.' && b.get(i + 1).is_some_and(u8::is_ascii_digit)) {
            while i < b.len() && (word(b[i]) || b[i] == b'.') {
                i += 1;
            }
        } else if word(b[i]) {
            while i < b.len() && word(b[i]) {
                i += 1;
            }
        } else {
            i += if t.get(i..i + 2).is_some_and(|p| PAIRS.contains(&p)) { 2 } else { 1 };
        }
        out.push(&t[from..i]);
    }
    out
}

fn whole(t: &str) -> Option<i64> {
    t.trim_end_matches(['u', 'i']).parse().ok().filter(|n| (0..=1_000_000).contains(n))
}

/// Where what opens at `at` closes.
fn closes(t: &[&str], at: usize) -> Option<usize> {
    let (open, shut) = match *t.get(at)? {
        "(" => ("(", ")"),
        "{" => ("{", "}"),
        _ => return None,
    };
    let mut deep = 0;
    for (i, x) in t.iter().enumerate().skip(at) {
        if *x == open {
            deep += 1;
        } else if *x == shut {
            deep -= 1;
            if deep == 0 {
                return Some(i);
            }
        }
    }
    None
}

/// `for (var i = 0; i < 8; i++)`: the name it counts with and how many rounds at most. Nothing else is taken: a loop with
/// an end that's worked out may have none.
fn rounds<'a>(head: &[&'a str]) -> Option<(&'a str, i64)> {
    let mut parts = head.split(|t| *t == ";");
    let (first, test, step) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    let (name, from) = match first {
        ["var", name, "=", n] | ["var", name, ":", "i32" | "u32", "=", n] => (*name, whole(n)?),
        _ => return None,
    };
    let to = match test {
        [i, "<", n] if *i == name => whole(n)?,
        [i, "<=", n] if *i == name => whole(n)? + 1,
        _ => return None,
    };
    let by = match step {
        [i, "++"] if *i == name => 1,
        [i, "+=", n] if *i == name => whole(n)?,
        _ => return None,
    };
    (by > 0).then(|| (name, ((to - from).max(0) + by - 1) / by)).filter(|(_, n)| *n <= ROUNDS)
}

struct Reader<'a> {
    t: Vec<&'a str>,
    /// each function's body
    fns: BTreeMap<&'a str, Range>,
    /// what each costs; None while it's being worked out
    cost: BTreeMap<&'a str, Option<u64>>,
}

impl<'a> Reader<'a> {
    fn of(&mut self, name: &'a str) -> Result<u64, String> {
        match self.cost.get(name) {
            Some(Some(n)) => return Ok(*n),
            Some(None) => return Err(format!("{name} calls itself: it would never end")),
            None => {}
        }
        self.cost.insert(name, None);
        let body = self.fns.get(name).cloned().unwrap_or(0..0);
        let n = self.block(body)?;
        self.cost.insert(name, Some(n));
        Ok(n)
    }

    /// How many rounds and calls this stretch takes at most.
    fn block(&mut self, r: Range) -> Result<u64, String> {
        const LOOP: &str = "a loop must be written `for (var i = 0; i < 8; i++) { … }`, with plain whole numbers and 256 rounds at most";
        let (mut n, mut i) = (1_u64, r.start);
        while i < r.end {
            let word = self.t[i];
            if word == "for" {
                let shut = closes(&self.t, i + 1).ok_or(LOOP)?;
                let (name, times) = rounds(&self.t[i + 2..shut]).ok_or(LOOP)?;
                let end = closes(&self.t, shut + 1).ok_or(LOOP)?;
                let changes = |j: usize| {
                    let next = self.t.get(j + 1).copied().unwrap_or_default();
                    (self.t[j] == name && (matches!(next, "=" | "++" | "--") || next.len() == 2 && next.ends_with('=') && !matches!(next, "==" | "<=" | ">=" | "!=")))
                        || (matches!(self.t[j], "&") && next == name)
                        // `i <<= 1` is three signs here
                        || (self.t[j] == name && matches!(next, "<" | ">") && self.t.get(j + 2) == Some(&next) || self.t[j] == name && matches!((next, self.t.get(j + 2)), (">", Some(&">=")) | ("<", Some(&"<="))))
                };
                if (shut + 1..end).any(changes) {
                    return Err(format!("the loop that counts with {name} changes {name} itself: use another name for that"));
                }
                let inside = self.block(shut + 2..end)?;
                n = n.saturating_add(inside.saturating_mul(times.unsigned_abs()));
                i = end + 1;
                continue;
            }
            if self.fns.contains_key(word) && self.t.get(i + 1) == Some(&"(") {
                n = n.saturating_add(self.of(word)?);
            }
            i += 1;
        }
        Ok(n)
    }
}

/// What it may not hold, whatever it does with it.
fn words(t: &[&str]) -> Result<(), String> {
    let mut held = 1_u64;
    for (i, w) in t.iter().enumerate() {
        match *w {
            "@" => {
                return Err(
                    "has an attribute (@…): write only `fn scene(s: Scene) -> vec3<f32>` and what it calls; wisp adds the rest".into()
                );
            }
            "while" | "loop" => return Err(format!("uses `{w}`: only a counted `for` is sure to end")),
            "enable" | "requires" | "diagnostic" => return Err(format!("has a `{w}` line: it's drawn with plain WGSL")),
            "array" if t.get(i + 1) == Some(&"<") => {
                // to its own `>`: the length is what stands before it
                let mut deep = 0;
                let end = t.iter().enumerate().skip(i + 1).find_map(|(j, x)| {
                    deep += i32::from(*x == "<") - i32::from(*x == ">");
                    (deep == 0).then_some(j)
                });
                let long = end.and_then(|e| whole(t[e - 1]).filter(|_| t[e - 2] == ","));
                held =
                    held.saturating_mul(long.and_then(|n| u64::try_from(n).ok()).ok_or("has an array whose length isn't a plain number")?);
            }
            w if KEPT.split_whitespace().any(|k| k == w) => {
                return Err(format!("uses the name `{w}`, which WGSL keeps for itself: a browser wouldn't draw it"));
            }
            w if TAKEN.iter().any(|n| w.starts_with(n)) => return Err(format!("uses the name `{w}`, which is one of wisp's own")),
            _ => {}
        }
    }
    if held > HELD { Err("holds too much: its arrays are too long".into()) } else { Ok(()) }
}

/// What it names for the whole file: a function, a type, a value.
fn named(t: &[&str]) -> Result<(), String> {
    let mut deep = 0;
    for (i, w) in t.iter().enumerate() {
        match *w {
            "{" | "(" => deep += 1,
            "}" | ")" => deep -= 1,
            "fn" | "alias" | "struct" | "const" | "override" | "var" if deep == 0 => {
                // `var<private> x`
                let at = if t.get(i + 1) == Some(&"<") { t[i..].iter().position(|x| *x == ">").map_or(i, |n| i + n) } else { i };
                let name = t.get(at + 1).copied().unwrap_or_default();
                if GIVEN.contains(&name) {
                    return Err(format!("makes its own {name}, which wisp gives it already"));
                }
                if BUILT_IN.split_whitespace().any(|b| b == name) {
                    return Err(format!("makes its own {name}, which WGSL has: use another name"));
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// The shader as the app may draw it, or why it won't, to go after its file's name.
pub fn read(text: &str) -> Result<String, String> {
    if text.len() > MAX {
        return Err(format!("is {} bytes: a shader is {} KB at most", text.len(), MAX / 1024));
    }
    let clean = bare(text);
    if !clean.is_ascii() || clean.bytes().any(|b| b.is_ascii_control() && !b.is_ascii_whitespace()) {
        return Err("has letters outside plain ASCII in its code".into());
    }
    let t = tokens(&clean);
    words(&t)?;
    named(&t)?;
    let mut fns = BTreeMap::new();
    let mut i = 0;
    while i < t.len() {
        if t[i] == "fn" {
            let name = t.get(i + 1).copied().unwrap_or_default();
            let open = (i..t.len()).find(|j| t[*j] == "{");
            let body = open.and_then(|o| Some(o + 1..closes(&t, o)?)).ok_or(format!("{name} has no end"))?;
            i = body.end;
            if fns.insert(name, body).is_some() {
                return Err(format!("has two functions called {name}"));
            }
        }
        i += 1;
    }
    let asked = |w: &[&str]| {
        matches!(
            w,
            ["fn", "scene", "(", _, ":", "Scene", ")", "->", "vec3f", "{", ..]
                | ["fn", "scene", "(", _, ":", "Scene", ")", "->", "vec3", "<", "f32", ">", "{"]
        )
    };
    if !t.windows(13).any(asked) && !t.windows(10).any(asked) {
        return Err("has no `fn scene(s: Scene) -> vec3<f32>`: that's what wisp draws".into());
    }
    let mut r = Reader { t, fns, cost: BTreeMap::new() };
    let n = r.of("scene")?;
    if n > STEPS {
        return Err(format!("takes up to {n} steps for each pixel: {STEPS} at most, or the whole computer slows down"));
    }
    Ok(clean)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn body(b: &str) -> String {
        format!("fn scene(s: Scene) -> vec3<f32> {{ {b} return vec3<f32>(0.0); }}")
    }

    #[test]
    fn a_plain_one_is_taken_without_its_comments() {
        let t = "// sky /* \nfn hash(p: vec2<f32>) -> f32 { return fract(sin(dot(p, vec2<f32>(12.9, 78.2))) * 43758.5); }\n/* a /* b */ c */ fn scene(s: Scene) -> vec3f { var v = 0.0; let step = 1.0; for (var i: i32 = 0; i < 6; i++) { v += hash(s.uv * f32(i)); } return mix(ground(), accent(), v / 6.0); }";
        let got = read(t).unwrap();
        assert!(!got.contains("sky") && !got.contains("a ") && got.contains("fn scene"), "{got}");
        assert!(read(&body("var x = 0; for (var i = 0u; i <= 10u; i += 2u) { if (i == 4u || i <= 2u) { x++; } }")).is_ok());
        let ray = "for (var i = 0; i < 64; i++) { for (var j = 0; j < 8; j++) { } }";
        assert!(read(&body(ray)).is_ok());
    }

    #[test]
    fn one_that_may_never_end_isnt() {
        for (bad, why) in [
            ("while (true) { }", "`while`"),
            ("loop { }", "`loop`"),
            ("for (;;) { }", "a loop must be written"),
            ("var n = 9; for (var i = 0; i < n; i++) { }", "a loop must be written"),
            ("for (var i = 0; i < 8; i += 0) { }", "a loop must be written"),
            ("for (var i = 0; i < 9999; i++) { }", "a loop must be written"),
            ("for (var i = 0.0; i < 1.0; i += 0.1) { }", "a loop must be written"),
            ("for (var i = 2147483640; i <= 2147483647; i++) { }", "a loop must be written"),
            ("for (var i = 0; i < 8; i++) { i = 0; }", "changes i itself"),
            ("for (var i = 0; i < 8; i++) { i -= 1; }", "changes i itself"),
            ("for (var i = 0; i < 8; i++) { i >>= 1u; }", "changes i itself"),
            ("for (var i = 0; i < 8; i++) { let p = &i; *p = 0; }", "changes i itself"),
            ("for (var i = 0; i < 256; i++) { for (var j = 0; j < 256; j++) { } }", "steps for each pixel"),
            // a line that ends where WGSL ends it, not where an editor shows it
            ("// \u{2028} loop { }", "`loop`"),
            ("/* /* */ loop { }", "has no `fn scene"),
        ] {
            let got = read(&if bad.starts_with("/* ") { format!("{bad}{}", body("")) } else { body(bad) }).unwrap_err();
            assert!(got.contains(why), "{bad}: {got}");
        }
        let twice = (1..40).map(|n| format!("fn g{n}() -> f32 {{ return g{0}() + g{0}(); }}", n - 1)).collect::<Vec<_>>().concat();
        let deep = format!("fn g0() -> f32 {{ return 1.0; }}{twice}{}", body("let x = g39();"));
        assert!(read(&deep).unwrap_err().contains("steps for each pixel"));
        assert!(read(&format!("fn a() {{ b(); }} fn b() {{ a(); }}{}", body("a();"))).unwrap_err().contains("calls itself"));
    }

    #[test]
    fn it_reaches_nothing_but_its_own() {
        let no = read("fn scene(s: Scene) -> vec3<f32> { let from = 1.0; return ground() * from; }").unwrap_err();
        assert!(no.contains("`from`, which WGSL keeps"), "{no}");
        for bad in [
            "@group(0) @binding(9) var<storage> x: array<f32>;",
            "@compute @workgroup_size(1) fn go() { }",
            "enable f16;",
            "fn rune_sample(uv: vec2<f32>) -> vec4<f32> { return vec4<f32>(0.0); }",
            "fn wisp_mix() { }",
            "var<private> a: array<f32, 9000000>;",
            "var<private> a: array<array<f32, 1000>, 1000>;",
            "const N = 9000000; var<private> a: array<f32, N>;",
            "fn scene(s: Scene) -> vec3f { return vec3f(0.0); }",
            "const é = 1.0;",
            "fn ground() -> f32 { return 1.0; }",
            "struct Scene { uv: vec2<f32> }",
            // the app's end mixes it in at its strength: with these it would be something else
            "fn mix(a: vec3<f32>, b: vec3<f32>, k: f32) -> vec3<f32> { return b; }",
            "alias vec3 = vec4;",
            "var<private> clamp: f32;",
        ] {
            assert!(read(&format!("{bad} {}", body(""))).is_err(), "{bad}");
        }
        assert!(read("fn other() { }").unwrap_err().contains("that's what wisp draws"));
        assert!(read(&" ".repeat(MAX + 1)).unwrap_err().contains("64 KB"));
        assert!(read(&body("let c = u_rune.time;")).unwrap_err().contains("u_rune"));
    }
}

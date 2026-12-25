//! What the looks of your plugins draw under the app's words (`contributes.look.scenes`, ADR-0234): a gradient or a
//! picture through one shader of ours, or a shader of the plugin's between a start and an end of ours. Each is worked out
//! once, when the look changes; the page only places it. Its time is one number the graphics card reads, moved by a timer
//! that runs only while a moving scene is in sight: the page isn't made again for it, and nothing is there with no scene.
//!
//! Words on it stay readable whatever two looks make together: a gradient gets no more strength than the colours that are
//! worn now allow, and each point of a picture or a shader is held to them as it's drawn (`scene-held.wgsl`).

use std::cell::Cell;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use rune::image::{Image, ImageCache};
use rune::{Color, Cx, El, ElementShader, Live, ShaderSpec, ShaderUniforms, el};
use serde_json::{Value, json};
use wisp_view::model::s;

use crate::link::{For, Then};
use crate::state::App;
use crate::sys::Instant;
use crate::theme::Theme;

const OURS: &str = concat!(include_str!("scene-held.wgsl"), include_str!("scene.wgsl"));
const START: &str = concat!(include_str!("scene-start.wgsl"), include_str!("scene-held.wgsl"));
const END: &str = include_str!("scene-end.wgsl");
/// How often a gradient or a picture moves in a second, and a shader: slow things need no more.
const SLOW: u8 = 30;
const FAST: u8 = 60;
/// The most points a side of a picture is kept at.
const SIDE: f32 = 2048.0;

/// The part of the app a scene is under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum On {
    Home,
    Page,
    Side,
    Box,
    Send,
}

const ALL: [(On, &str); 5] = [(On::Home, "home"), (On::Page, "page"), (On::Side, "sidebar"), (On::Box, "box"), (On::Send, "send")];

type Rgb = [u8; 3];

fn rgb(c: Color) -> Rgb {
    let h = c.hex();
    [1, 3, 5].map(|i| h.get(i..i + 2).and_then(|x| u8::from_str_radix(x, 16).ok()).unwrap_or(0))
}

/// How light a colour is, from 0 to 1 (WCAG 2).
fn light(c: Rgb) -> f64 {
    let l = |x: u8| {
        let x = f64::from(x) / 255.0;
        if x <= 0.040_45 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
    };
    0.2126f64.mul_add(l(c[0]), 0.7152f64.mul_add(l(c[1]), 0.0722 * l(c[2])))
}

/// What a scene there lies on, and what must be read on it and how well: the kernel's own table (`look::READ`).
fn read(on: On, t: &Theme) -> (Rgb, Vec<(Rgb, f64)>) {
    let (ground, inks): (Color, Vec<(Color, f64)>) = match on {
        On::Home | On::Page => {
            (t.bg, vec![(t.ink, 4.5), (t.mut_, 3.5), (t.main, 1.5), (t.run, 3.0), (t.fin, 3.0), (t.bad, 3.0), (t.ask, 3.0)])
        }
        On::Side => (t.side, vec![(t.ink, 4.5), (t.mut_, 3.5)]),
        On::Box => (t.up, vec![(t.ink, 4.5), (t.mut_, 3.5), (t.main, 1.5)]),
        On::Send => {
            let own = t.send.unwrap_or((t.main, t.on_main));
            (own.0, vec![(own.1, 4.5)])
        }
    };
    (rgb(ground), inks.into_iter().map(|(c, n)| (rgb(c), n)).collect())
}

/// How dark and how light a point there may be for all of it to be read.
fn band(on: On, t: &Theme) -> [f32; 2] {
    let (ground, inks) = read(on, t);
    let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
    for (ink, least) in inks {
        let l = light(ink) + 0.05;
        if light(ground) + 0.05 > l { lo = lo.max(l.mul_add(least, -0.05)) } else { hi = hi.min(l / least - 0.05) }
    }
    #[allow(clippy::cast_possible_truncation)] // from 0 to 1
    [lo.min(1.0) as f32, hi.max(0.0) as f32]
}

/// Every colour a gradient passes, in eighths of the way from each to the next: as the kernel's check has it.
fn passed(stops: &[Rgb]) -> Vec<Rgb> {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // between two bytes
    let one = |a: u8, b: u8, k: f64| (f64::from(b) - f64::from(a)).mul_add(k, f64::from(a)).round() as u8;
    let mut out: Vec<Rgb> =
        stops.windows(2).flat_map(|w| (0..8u8).map(|n| [0, 1, 2].map(|i| one(w[0][i], w[1][i], f64::from(n) / 8.0)))).collect();
    out.extend(stops.last());
    out
}

/// The most of these colours, from 0 to 1 in hundredths, that leaves the words readable.
fn most(on: On, t: &Theme, over: &[Rgb]) -> f64 {
    let (ground, inks) = read(on, t);
    let holds = |k: f64| {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // held to a byte
        let one =
            |c: Rgb, i: usize| (f64::from(c[i]) - f64::from(ground[i])).mul_add(k, f64::from(ground[i])).round().clamp(0.0, 255.0) as u8;
        let all: Vec<f64> = std::iter::once(&ground).chain(over).map(|c| light([one(*c, 0), one(*c, 1), one(*c, 2)])).collect();
        inks.iter().all(|(ink, least)| {
            let ink = light(*ink);
            let side = light(ground) > ink;
            all.iter().all(|l| (l.max(ink) + 0.05) / (l.min(ink) + 0.05) >= *least && (*l > ink) == side)
        })
    };
    (1..=100u8).map(|n| f64::from(n) / 100.0).take_while(|k| holds(*k)).last().unwrap_or(0.0)
}

/// A file of a plugin's: from what was kept of it, or from its folder while it's tried.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct File {
    plugin: String,
    path: String,
    /// what was kept, as one word: another one has another file. Empty: it runs from its folder, and is read each time
    mark: String,
    trying: bool,
}

enum Got {
    Waiting,
    Picture(Image),
    /// its source, comments taken out
    Code(ShaderSpec),
    Wrong(String),
}

/// One scene, ready to draw.
#[derive(Debug, Clone, PartialEq)]
struct Scene {
    /// what comes before its time, and after, as `scene.wgsl` reads them
    first: [f32; 4],
    rest: Vec<f32>,
    moves: u8,
    picture: Option<File>,
    code: Option<File>,
    ground: Color,
}

fn num(v: &Value, k: &str) -> Option<f32> {
    #[allow(clippy::cast_possible_truncation)] // a small number
    v.get(k).and_then(Value::as_f64).map(|n| n as f32)
}

fn part(c: Rgb) -> [f32; 3] {
    c.map(|x| f32::from(x) / 255.0)
}

/// Its colours and their places. None: they aren't.
fn stops(v: &Value) -> Option<Vec<(Rgb, f32)>> {
    let l = v.get("stops")?.as_array()?;
    let l: Option<Vec<_>> = l.iter().map(|x| Some((rgb(rune::hex(x.get(0)?.as_str()?)?), num(&json!({ "n": x.get(1)? }), "n")?))).collect();
    l.filter(|l| (2..=8).contains(&l.len()))
}

impl Scene {
    fn of(v: &Value, on: On, t: &Theme, file: &impl Fn(&str) -> File) -> Option<Self> {
        let motion = ["still", "drift", "breathe", "turn"].iter().position(|m| *m == s(v, "motion")).unwrap_or(0);
        let shape = ["linear", "radial", "conic"].iter().position(|m| *m == s(v, "gradient"));
        let path = |k: &str| Some(s(v, k)).filter(|p| !p.is_empty()).map(file);
        let (code, picture) = (path("shader"), path("image"));
        let colours = if shape.is_some() { stops(v)? } else { Vec::new() };
        let said = num(v, "strength").map(|k| k.clamp(0.0, 1.0));
        #[allow(clippy::cast_possible_truncation)] // from 0 to 1
        let strength = match (&code, shape) {
            (Some(_), _) => said.unwrap_or(1.0),
            (None, Some(_)) => {
                let most = most(on, t, &passed(&colours.iter().map(|c| c.0).collect::<Vec<_>>())) as f32;
                said.unwrap_or(1.0).min(most)
            }
            (None, None) => {
                picture.as_ref()?;
                said.unwrap_or_else(|| most(on, t, &[[0; 3], [255; 3]]) as f32)
            }
        };
        let [lo, hi] = band(on, t);
        if strength < 0.01 || lo > hi {
            return None;
        }
        #[allow(clippy::cast_precision_loss)] // a handful
        let n = |x: usize| x as f32;
        let own = [40.0, 40.0, 12.0, 90.0][motion];
        let tile = if s(v, "fit") == "tile" { num(v, "size").unwrap_or(240.0).max(1.0) } else { 0.0 };
        let at = |i: usize| v.get("center").and_then(|c| c.get(i)).and_then(Value::as_f64).unwrap_or(0.5);
        let ground = read(on, t).0;
        #[allow(clippy::cast_possible_truncation)] // from 0 to 1
        let mut rest = vec![num(v, "period").unwrap_or(own).max(1.0), strength, tile, at(0) as f32, at(1) as f32, n(colours.len()), 0.0];
        for (c, more) in [(ground, f32::from(u8::from(t.dark))), (rgb(t.ink), lo), (rgb(t.main), hi)] {
            rest.extend(part(c));
            rest.push(more);
        }
        for (c, place) in &colours {
            rest.extend(part(*c));
            rest.push(*place);
        }
        let first = [f32::from(u8::from(shape.is_none())), n(shape.unwrap_or(0)), num(v, "angle").unwrap_or(180.0).to_radians(), n(motion)];
        let moves = if code.is_some() {
            FAST
        } else if motion > 0 {
            SLOW
        } else {
            0
        };
        Some(Self {
            first,
            rest,
            moves,
            picture,
            code,
            ground: rune::hex(&format!("#{:02x}{:02x}{:02x}", ground[0], ground[1], ground[2]))?,
        })
    }

    fn files(&self) -> impl Iterator<Item = &File> {
        self.picture.iter().chain(&self.code)
    }
}

#[derive(Default)]
struct Beat {
    a_second: u8,
    going: bool,
    secs: f64,
    at: Option<Instant>,
}

/// The time every scene is drawn at, in seconds. It stands still while none is in sight, and goes on from there.
#[derive(Clone)]
pub struct Clock {
    now: Live<f32>,
    beat: Arc<Mutex<Beat>>,
}

impl Default for Clock {
    fn default() -> Self {
        Self { now: Live::new(0.0), beat: Arc::default() }
    }
}

impl Clock {
    fn beat(&self) -> std::sync::MutexGuard<'_, Beat> {
        self.beat.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Moves the time on, and says how long to wait before the next one. None: it stopped.
    fn tick(&self) -> Option<u64> {
        let mut b = self.beat();
        if b.a_second == 0 {
            (b.going, b.at) = (false, None);
            return None;
        }
        let now = Instant::now();
        // a computer that slept, or a page put away, goes on from where it was
        let gone = b.at.replace(now).map_or(0.0, |at| (now - at).as_secs_f64().min(0.1));
        b.secs += gone;
        #[allow(clippy::cast_possible_truncation)] // a time to draw at
        self.now.set(b.secs as f32);
        Some(1000 / u64::from(b.a_second))
    }

    /// So many times a second from now on; 0: it stops.
    fn run(&self, a_second: u8) {
        let starts = {
            let mut b = self.beat();
            b.a_second = a_second;
            let starts = a_second > 0 && !b.going;
            b.going |= starts;
            starts
        };
        if starts {
            go_on(self.clone());
        }
    }

    #[must_use]
    pub fn running(&self) -> bool {
        self.beat().a_second > 0
    }

    #[must_use]
    pub fn seconds(&self) -> f32 {
        self.now.get()
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn go_on(c: Clock) {
    std::thread::spawn(move || {
        while let Some(ms) = c.tick() {
            std::thread::sleep(std::time::Duration::from_millis(ms));
        }
    });
}

#[cfg(target_arch = "wasm32")]
fn go_on(c: Clock) {
    if let Some(ms) = c.tick() {
        crate::net::later(ms, move || go_on(c));
    }
}

#[derive(Default)]
pub struct Scenes {
    /// for light and for dark, in the order of [`ALL`]
    of: [[Option<Scene>; 5]; 2],
    files: BTreeMap<File, Got>,
    cache: Option<ImageCache>,
    ours: Option<ShaderSpec>,
    pub clock: Clock,
    /// how often the ones the page being made shows move
    seen: Cell<u8>,
}

impl Drop for Scenes {
    fn drop(&mut self) {
        self.clock.run(0);
    }
}

impl Scenes {
    /// What's under this part of the app, for the page to put first in it.
    #[must_use]
    pub fn under(&self, on: On, dark: bool, round: f32) -> Option<El> {
        let all = &self.of[usize::from(dark)];
        let one = |on: On| all.get(ALL.iter().position(|a| a.0 == on)?)?.as_ref();
        // New task's own stands in for the one every page has
        let x = one(on).or_else(|| one(On::Page).filter(|_| on == On::Home))?;
        self.seen.set(self.seen.get().max(x.moves));
        self.drawn(x, round)
    }

    /// The same of a look that isn't worn, for its card: a gradient as it begins. The files of the others aren't here.
    #[must_use]
    pub fn small(&self, look: &Value, on: On, t: &Theme, round: f32) -> Option<El> {
        let name = ALL.iter().find(|a| a.0 == on)?.1;
        let v = sided(look.get("scenes")?.get(name)?, t.dark)?;
        let file = |path: &str| File { plugin: String::new(), path: path.to_owned(), mark: String::new(), trying: true };
        let x = Scene::of(v, on, t, &file).filter(|x| x.picture.is_none() && x.code.is_none())?;
        self.drawn(&Scene { moves: 0, ..x }, round)
    }

    fn drawn(&self, x: &Scene, round: f32) -> Option<El> {
        let picture = match x.picture.as_ref().map(|f| self.files.get(f)) {
            None => None,
            Some(Some(Got::Picture(p))) => Some(p),
            // what it's drawn from isn't here
            Some(_) => return None,
        };
        let own;
        let spec = match x.code.as_ref().map(|f| self.files.get(f)) {
            None if self.ours.is_none() => {
                own = ShaderSpec::new(OURS);
                &own
            }
            None => self.ours.as_ref()?,
            Some(Some(Got::Code(spec))) => spec,
            Some(_) => return None,
        };
        let mut u = ShaderUniforms::new().vec4(x.first);
        u = if x.moves > 0 { u.live_f32(&self.clock.now) } else { u.f32(0.0) };
        u = x.rest.iter().fold(u, |u, n| u.f32(*n));
        let mut shader = ElementShader::new(spec).uniforms(u);
        if let Some(p) = picture {
            shader = shader.texture(p.pixels());
        }
        let scene = el().absolute(0.0, 0.0).w_full().h_full().fill(x.ground).shader(shader);
        // a shader fills its whole square: what holds it is round
        Some(if round > 0.0 {
            el().key("scene").absolute(0.0, 0.0).w_full().h_full().clip_rounded(round).child(scene)
        } else {
            scene.key("scene")
        })
    }

    /// The page is about to be made.
    pub fn begin(&self) {
        self.seen.set(0);
    }

    /// It's made: the time goes on if something in it moves, and someone is looking who didn't ask for less of it.
    pub fn end(&self, cx: &Cx<App>) {
        let n = self.seen.get();
        // asked only with a scene in sight: the page is made again when either changes
        let looks = n > 0 && cx.window_focused() && !cx.system_reduced_motion();
        self.clock.run(if looks { n } else { 0 });
    }

    /// Why a scene of this plugin isn't drawn.
    #[must_use]
    pub fn wrong(&self, plugin: &str) -> Option<String> {
        self.files.iter().filter(|(f, _)| f.plugin == plugin && !f.trying).find_map(|(f, g)| match g {
            Got::Wrong(why) => Some(format!("{} isn't drawn: {why}", f.path)),
            _ => None,
        })
    }

    /// Whether anything is drawn anywhere.
    #[must_use]
    pub fn any(&self) -> bool {
        self.of.iter().flatten().any(Option::is_some)
    }

    /// A shader the graphics card refused: some do what the check here can't know.
    fn refused(&mut self, spec: &ShaderSpec) -> bool {
        let mut any = false;
        for g in self.files.values_mut() {
            if matches!(g, Got::Code(x) if x == spec) {
                *g = Got::Wrong("this computer can't run it".to_owned());
                any = true;
            }
        }
        any
    }

    /// The shaders in use, to ask how they went.
    fn specs(&self) -> impl Iterator<Item = &ShaderSpec> {
        self.files.values().filter_map(|g| if let Got::Code(x) = g { Some(x) } else { None })
    }
}

/// The one of a surface for light or dark, where each has its own.
fn sided(v: &Value, dark: bool) -> Option<&Value> {
    let both = v.get("light").is_none() && v.get("dark").is_none();
    if both { Some(v) } else { v.get(if dark { "dark" } else { "light" }) }
}

/// The scenes of the looks that are on, the last one's over the others', in the colours that are worn.
fn dressed(all: &Value, t: &Theme) -> [Option<Scene>; 5] {
    let mut out: [Option<Scene>; 5] = Default::default();
    for p in all.as_array().into_iter().flatten() {
        let Some(scenes) = p.pointer("/look/scenes") else { continue };
        let file = |path: &str| File {
            plugin: s(p, "plugin").to_owned(),
            path: path.to_owned(),
            mark: s(p, "mark").to_owned(),
            trying: p.get("trying").is_some(),
        };
        for (i, (on, name)) in ALL.iter().enumerate() {
            if let Some(v) = scenes.get(*name).and_then(|v| sided(v, t.dark)) {
                out[i] = Scene::of(v, *on, t, &file);
            }
        }
    }
    out
}

/// What a plugin wrote between our start and our end, or what's wrong with it.
fn code(text: &str) -> Result<ShaderSpec, String> {
    let whole = format!("{START}{text}{END}");
    #[cfg(not(target_arch = "wasm32"))]
    {
        // what Rune puts before it, as far as ours uses it
        const RUNE: &str = include_str!("scene-rune.wgsl");
        rune_wgsl::parse_and_validate(&format!("{RUNE}{whole}")).map_err(|e| format!("it isn't right as WGSL: {}", e.message))?;
    }
    Ok(ShaderSpec::new(whole))
}

impl App {
    /// The scenes made again for these looks, and what they're drawn from asked for.
    pub fn set_scenes(&mut self, all: &Value) {
        let of = [dressed(all, &self.worn[0]), dressed(all, &self.worn[1])];
        let want: Vec<File> = of.iter().flatten().flatten().flat_map(Scene::files).cloned().collect();
        self.scenes.of = of;
        self.scenes.files.retain(|f, _| want.contains(f));
        if self.scenes.any() && self.scenes.ours.is_none() {
            self.scenes.ours = Some(ShaderSpec::new(OURS));
        }
        for f in want {
            if self.scenes.files.contains_key(&f) {
                continue;
            }
            let args = json!({ "id": f.plugin, "path": f.path, "trying": f.trying });
            self.scenes.files.insert(f.clone(), Got::Waiting);
            let link = if f.trying { self.on(&self.change.by) } else { &self.link };
            link.cmd("plugins.file", args, For::Then(Then::new(move |a: &mut Self, r| a.scene_came(&f, r))));
        }
    }

    /// What's read from a plugin's own folder may have changed there.
    pub fn scenes_again(&mut self) {
        self.scenes.files.retain(|f, _| !f.mark.is_empty());
    }

    fn scene_came(&mut self, f: &File, r: Result<Value, String>) {
        let Some(at) = self.scenes.files.get_mut(f) else { return };
        let got = r.and_then(|v| {
            if s(&v, "type") == "wgsl" {
                return code(s(&v, "data")).map(Got::Code);
            }
            let b = crate::pins::from_base64(s(&v, "data")).ok_or("it can't be read")?;
            let waker = self.waker.clone().ok_or("there is no window for it")?;
            Ok(Got::Picture(self.scenes.cache.get_or_insert_with(|| ImageCache::new(waker)).load_scaled(b, SIDE, 1.0)))
        });
        *at = got.unwrap_or_else(Got::Wrong);
    }

    /// A shader that failed once it was on the graphics card is taken out, and Settings says so.
    pub fn look_scenes(&self, cx: &mut Cx<Self>) {
        for spec in self.scenes.specs() {
            if cx.shader_status(spec).is_failed() && !self.scenes_failed.borrow().contains(spec) {
                self.scenes_failed.borrow_mut().push(spec.clone());
                if let Some(w) = &self.waker {
                    w();
                }
            }
        }
    }

    pub fn poll_scenes(&mut self) -> bool {
        let failed = std::mem::take(&mut *self.scenes_failed.borrow_mut());
        failed.iter().fold(false, |any, spec| self.scenes.refused(spec) | any)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use serde_json::{Value, json};

    use super::{ALL, Clock, END, On, START, Scene, band, code, dressed, light, most, passed, read};
    use crate::theme::Theme;

    fn file(path: &str) -> super::File {
        super::File { plugin: "user.x".into(), path: path.into(), mark: "m".into(), trying: false }
    }

    /// The kernel's check and the app allow the same (the kernel's own test writes this file).
    #[test]
    fn what_is_readable_is_the_same_here_and_where_its_checked() {
        let kept: Value = serde_json::from_str(include_str!("../../../crates/wisp-kernel/src/scene-most.json")).unwrap();
        let sets = [
            ("any", vec![[0; 3], [255; 3]]),
            ("pale", passed(&[[219, 231, 255], [255, 255, 255], [255, 227, 236]])),
            ("deep", passed(&[[27, 35, 80], [13, 13, 16], [58, 23, 52]])),
            ("loud", passed(&[[255, 0, 102], [0, 51, 255]])),
        ];
        for (on, name) in ALL {
            for dark in [false, true] {
                for (set, over) in &sets {
                    let key = format!("{name} {} {set}", if dark { "dark" } else { "light" });
                    let got = most(on, &Theme::of(dark), over);
                    assert!((got - kept[&key].as_f64().unwrap()).abs() < 1e-9, "{key}: {got}");
                }
            }
        }
    }

    #[test]
    fn a_point_held_to_its_band_leaves_every_word_readable() {
        for (on, name) in ALL {
            for dark in [false, true] {
                let t = Theme::of(dark);
                let [lo, hi] = band(on, &t).map(f64::from);
                let (ground, inks) = read(on, &t);
                assert!((lo..=hi).contains(&light(ground)), "{name} {dark}");
                for (ink, least) in inks {
                    let ink = light(ink);
                    for l in [lo, hi] {
                        assert!((l.max(ink) + 0.05) / (l.min(ink) + 0.05) > least - 0.001, "{name} {dark} {least}: {l} {ink}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_look_that_changes_the_colours_under_a_gradient_changes_how_much_of_it_is_seen() {
        let v = json!({ "gradient": "linear", "stops": [["#1b2350", 0], ["#3a1734", 1]], "strength": 1, "motion": "drift" });
        let k = |t: &Theme| Scene::of(&v, On::Home, t, &file).unwrap();
        assert!((k(&Theme::of(true)).rest[1] - 1.0).abs() < 1e-6 && k(&Theme::of(false)).rest[1] < 0.3);
        assert_eq!(k(&Theme::of(true)).moves, super::SLOW);
        for none in
            [json!({}), json!({ "gradient": "linear" }), json!({ "gradient": "linear", "stops": [["red", 0], ["#000", 1]] }), json!(3)]
        {
            assert_eq!(Scene::of(&none, On::Home, &Theme::of(true), &file), None, "{none}");
        }
    }

    #[test]
    fn the_last_look_stands_and_one_for_dark_alone_leaves_light_as_it_was() {
        let g = |c: &str| json!({ "gradient": "radial", "stops": [[c, 0], ["#111111", 1]] });
        let all = json!([
            { "plugin": "user.a", "look": { "scenes": { "home": g("#202020"), "sidebar": g("#202020") } } },
            { "plugin": "user.b", "look": { "scenes": { "home": { "dark": g("#1b2350") } } } },
        ]);
        let (l, d) = (dressed(&all, &Theme::of(false)), dressed(&all, &Theme::of(true)));
        assert!(l[0].is_some() && d[2].is_some() && d[0] != dressed(&json!([all[0]]), &Theme::of(true))[0]);
        assert_eq!(dressed(&json!([{ "look": { "rows": "roomy" } }]), &Theme::of(true)), <[Option<Scene>; 5]>::default());
    }

    #[test]
    fn a_shader_is_read_before_the_graphics_card_has_it_and_what_is_wrong_is_said() {
        assert!(code("fn scene(s: Scene) -> vec3<f32> { return mix(ground(), accent(), s.uv.y) * picture(s.uv).a; }").is_ok());
        let no = code("fn scene(s: Scene) -> vec3<f32> { return s.nothing; }").unwrap_err();
        assert!(no.starts_with("it isn't right as WGSL"), "{no}");
        assert!(code("fn scene(s: Scene) -> f32 { return 1.0; }").is_err());
        assert!(code("").is_err());
        assert!(START.contains("fn ground()") && END.contains("wisp_held"));
        // ours too
        assert!(rune_wgsl::parse_and_validate(&format!("{}{}", include_str!("scene-rune.wgsl"), super::OURS)).is_ok());
        // and without the words a browser keeps for itself, which the reader here lets through
        for part in [super::OURS, START, END] {
            let words: Vec<&str> = part
                .lines()
                .filter_map(|l| l.split("//").next())
                .flat_map(|l| l.split(|c: char| !c.is_alphanumeric() && c != '_'))
                .collect();
            for kept in [
                "from", "of", "target", "filter", "set", "get", "mod", "move", "type", "pass", "common", "smooth", "shared", "layout",
                "resource", "meta", "with", "self",
            ] {
                assert!(!words.contains(&kept), "{kept}");
            }
        }
    }

    /// Ticked by hand: how late a busy computer wakes a thread says nothing about the clock.
    #[test]
    fn the_clock_stops_and_goes_on_from_where_it_was() {
        let c = Clock::default();
        let wait = || std::thread::sleep(std::time::Duration::from_millis(5));
        c.beat().a_second = 50;
        assert_eq!((c.tick(), c.seconds()), (Some(20), 0.0));
        wait();
        c.tick();
        let at = c.seconds();
        assert!(at > 0.0 && at <= 0.1, "a tick adds a tenth at most, however late it comes: {at}");
        // none in sight: it stands still
        c.beat().a_second = 0;
        assert_eq!(c.tick(), None);
        wait();
        assert!((c.seconds() - at).abs() < f32::EPSILON && !c.beat().going);
        // and goes on from there: the time it stood still isn't added
        c.beat().a_second = 50;
        c.tick();
        assert!((c.seconds() - at).abs() < f32::EPSILON);
        wait();
        c.tick();
        assert!(c.seconds() > at && c.seconds() <= at + 0.101);
    }

    #[test]
    fn the_clock_ticks_by_itself_until_it_is_stopped() {
        let c = Clock::default();
        let until = |done: &dyn Fn() -> bool| {
            while !done() {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        };
        for _ in 0..2 {
            let at = c.seconds();
            c.run(50);
            until(&|| c.seconds() > at);
            c.run(0);
            until(&|| !c.beat().going);
        }
    }
}

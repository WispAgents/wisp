// Before a plugin's own scene (ADR-0234): what it's given.
struct Scene { uv: vec2<f32>, size: vec2<f32>, time: f32 }
fn ground() -> vec3<f32> { return u_rune.params[3].rgb; }
fn ink() -> vec3<f32> { return u_rune.params[4].rgb; }
fn accent() -> vec3<f32> { return u_rune.params[5].rgb; }
fn dark() -> f32 { return u_rune.params[3].w; }
fn picture(uv: vec2<f32>) -> vec4<f32> { return rune_tex0_srgb(uv); }

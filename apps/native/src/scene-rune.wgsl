// The part of what Rune puts before every shader that a scene uses, to read one before a graphics card does (`scene.rs`).
struct RuneShaderTex { atlas_uv: vec4<f32>, place_rect: vec4<f32>, size: vec2<f32>, flags: u32, _pad: u32 };
struct RuneShaderUniforms {
    size: vec2<f32>, pixel_size: vec2<f32>, layer_offset: vec2<f32>, layer_size: vec2<f32>,
    scale: f32, time: f32, param_count: u32, srgb_blend: u32,
    params: array<vec4<f32>, 16>, tex: array<RuneShaderTex, 4>,
};
struct RuneShaderIn { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> };
@group(0) @binding(2) var<uniform> u_rune: RuneShaderUniforms;
fn rune_linear_to_srgb(x: vec3<f32>) -> vec3<f32> { return x; }
fn rune_srgb_to_linear(x: vec3<f32>) -> vec3<f32> { return x; }
fn rune_from_srgb(c: vec4<f32>) -> vec4<f32> { return c; }
fn rune_tex0_srgb(uv: vec2<f32>) -> vec4<f32> { return vec4<f32>(uv, 0.0, 1.0); }
fn rune_tex0_size() -> vec2<f32> { return u_rune.tex[0].size; }

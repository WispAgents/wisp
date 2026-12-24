
// Words are read on this: a point too light or too dark for them (params[4].w to params[5].w holds) is drawn nearer to what
// it lies on, as far as they need and more gently the farther it was.
fn wisp_light(c: vec3<f32>) -> f32 { return dot(rune_srgb_to_linear(c), vec3<f32>(0.2126, 0.7152, 0.0722)); }
fn wisp_held(c: vec3<f32>) -> vec4<f32> {
    let ground = u_rune.params[3].rgb;
    let on = wisp_light(ground);
    let off = wisp_light(c) - on;
    var room = u_rune.params[5].w - on;
    if (off < 0.0) {
        room = on - u_rune.params[4].w;
    }
    let far = abs(off) / max(room, 0.0001);
    var k = 1.0;
    if (far > 0.6) {
        k = (0.6 + 0.4 * (1.0 - exp((0.6 - far) / 0.4))) / far;
    }
    let base = rune_srgb_to_linear(ground);
    let held = base + (rune_srgb_to_linear(c) - base) * k;
    return rune_from_srgb(vec4<f32>(rune_linear_to_srgb(held), 1.0));
}

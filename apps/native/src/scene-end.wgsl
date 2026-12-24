
// After it: what it answers, at its strength, held to what the words need.
fn wisp_whole(x: f32) -> f32 {
    if (x > 0.0) {
        return min(x, 1.0);
    }
    return 0.0;
}
@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let c = scene(Scene(in.uv, u_rune.size, u_rune.params[1].x));
    let whole = vec3<f32>(wisp_whole(c.r), wisp_whole(c.g), wisp_whole(c.b));
    return wisp_held(mix(u_rune.params[3].rgb, whole, u_rune.params[1].z));
}

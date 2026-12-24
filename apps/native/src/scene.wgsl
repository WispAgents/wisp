// What a look draws under a part of the app (ADR-0234): a gradient of up to eight colours, or a picture. All of it is in
// u_rune.params, in sRGB: [0] what it is (0 a gradient, 1 a picture), the gradient's shape, its angle, its motion; [1] the
// time, one round of the motion, its strength, how wide a tile is (0: it fills); [2] its middle, how many colours; [3] what
// it lies on; [4] and [5] the words' colour and the accent, and after each how dark and how light it may be; from [6] each colour and its place.
const TURN: f32 = 6.2831853;

fn along(uv: vec2<f32>, round: f32) -> f32 {
    let shape = u_rune.params[0].y;
    let motion = u_rune.params[0].w;
    let size = u_rune.size;
    var angle = u_rune.params[0].z;
    var mid = u_rune.params[2].xy;
    var at = uv;
    var pushed = 0.0;
    if (motion == 1.0) {
        // it wanders, and bends a little on its way: each part comes back to where it was after one round
        at += vec2<f32>(sin(round + uv.y * 2.4), cos(round + uv.x * 2.1)) * 0.10;
        pushed = 0.12 * sin(round + (uv.x + uv.y) * 1.6);
    } else if (motion == 3.0) {
        if (shape == 1.0) {
            mid += vec2<f32>(cos(round), sin(round)) * 0.18;
        } else {
            angle += round;
        }
    }
    if (shape == 0.0) {
        let way = vec2<f32>(sin(angle), -cos(angle));
        let long = max(abs(size.x * way.x) + abs(size.y * way.y), 1.0);
        return dot((at - 0.5) * size, way) / long + 0.5 + pushed;
    }
    let off = (at - mid) * size;
    if (shape == 1.0) {
        let far = max(mid, 1.0 - mid) * size;
        return length(off) / max(length(far), 1.0) + pushed;
    }
    return fract((atan2(off.x, -off.y) - angle) / TURN);
}

fn gradient(uv: vec2<f32>, round: f32) -> vec3<f32> {
    let t = along(uv, round);
    var c = u_rune.params[6].rgb;
    for (var i = 1u; i < 8u; i++) {
        if (f32(i) >= u_rune.params[2].z) {
            break;
        }
        let a = u_rune.params[5u + i];
        let b = u_rune.params[6u + i];
        c = mix(c, b.rgb, clamp((t - a.w) / max(b.w - a.w, 0.0001), 0.0, 1.0));
    }
    return c;
}

fn picture(uv: vec2<f32>, round: f32) -> vec4<f32> {
    let motion = u_rune.params[0].w;
    let tile = u_rune.params[1].w;
    let its = max(rune_tex0_size(), vec2<f32>(1.0));
    let size = u_rune.size;
    if (tile > 0.0) {
        let one = vec2<f32>(tile, tile * its.y / its.x);
        var p = uv * size / one;
        if (motion == 1.0) {
            p += vec2<f32>(round / TURN);
        } else if (motion == 3.0) {
            p += vec2<f32>(cos(round), sin(round)) * 0.5;
        }
        return rune_tex0_srgb(fract(p));
    }
    var off = (uv - 0.5) * size;
    var room = size;
    if (motion == 1.0) {
        off = off / 1.12 + vec2<f32>(sin(round), sin(round * 2.0) * 0.5) * 0.05 * min(size.x, size.y);
        off = clamp(off, -0.5 * size, 0.5 * size);
    } else if (motion == 3.0) {
        off = vec2<f32>(off.x * cos(round) - off.y * sin(round), off.x * sin(round) + off.y * cos(round));
        room = vec2<f32>(length(size));
    }
    // it covers its place, and what's over is cut
    let grown = max(room.x / its.x, room.y / its.y);
    return rune_tex0_srgb(off / (its * grown) + 0.5);
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let round = TURN * fract(u_rune.params[1].x / max(u_rune.params[1].y, 1.0));
    var k = u_rune.params[1].z;
    if (u_rune.params[0].w == 2.0) {
        k *= 0.65 + 0.35 * cos(round);
    }
    let ground = u_rune.params[3].rgb;
    if (u_rune.params[0].x == 1.0) {
        let p = picture(in.uv, round);
        return wisp_held(mix(ground, p.rgb, k * p.a));
    }
    let c = mix(ground, gradient(in.uv, round), k);
    // half a step of noise, or a wide pale gradient shows its steps
    let grain = fract(sin(dot(in.pos.xy, vec2<f32>(12.9898, 78.233))) * 43758.547) - 0.5;
    return rune_from_srgb(vec4<f32>(c + grain / 255.0, 1.0));
}

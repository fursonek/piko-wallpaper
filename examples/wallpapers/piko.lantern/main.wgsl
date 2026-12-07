// Lantern: a forest at night, lit only by the lantern at the cursor. A click leaves a
// light behind that slowly burns out.

fn hash11(x: f32) -> f32 {
    return fract(sin(x * 127.1) * 43758.5453);
}

fn hash21(p: vec2f) -> f32 {
    return fract(sin(dot(p, vec2f(127.1, 311.7))) * 43758.5453);
}

fn vnoise(p: vec2f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash21(i), hash21(i + vec2f(1.0, 0.0)), u.x),
               mix(hash21(i + vec2f(0.0, 1.0)), hash21(i + vec2f(1.0, 1.0)), u.x), u.y);
}

fn to_plane(pixel: vec2f) -> vec2f {
    let uv = (pixel * 2.0 - piko.resolution) / piko.resolution.y;
    return vec2f(uv.x, -uv.y);
}

// How much of a row of firs covers `p`. `scale` is the number of trees per unit.
fn firs(p: vec2f, scale: f32, base: f32, seed: f32) -> f32 {
    let x = p.x * scale + seed;
    let id = floor(x);
    let rnd = hash11(id + seed * 3.7);
    let fx = fract(x) - 0.5;
    let height = (0.55 + 0.75 * rnd) / scale * 2.2;
    let y = p.y - base;
    // A fir: tiers of branches that get narrower toward the top.
    let up = clamp(y / height, 0.0, 1.0);
    let tier = 0.80 + 0.20 * fract(up * 7.0 + rnd * 3.0);
    let half_width = (1.0 - up) * 0.42 * tier;
    let blur = scale * 1.5 / piko.resolution.y;
    let tree = smoothstep(half_width + blur, half_width - blur, abs(fx)) * step(0.0, y) * step(y, height);
    return max(tree, step(y, 0.0));
}

fn piko_main(frag_coord: vec2f) -> vec4f {
    let p = to_plane(frag_coord);
    let t = piko.time * piko_props.speed;

    // The lantern follows the cursor; with no cursor it wanders on its own.
    var lantern = vec2f(sin(t * 0.21) * 0.9, -0.1 + 0.25 * sin(t * 0.34));
    if (piko.mouse.x >= 0.0) {
        lantern = to_plane(piko.mouse);
    }
    let flicker = 0.92 + 0.08 * sin(t * 9.0) * sin(t * 5.3);
    let reach = piko_props.reach * (1.0 + 0.35 * f32(piko.mouse_down));
    let dl = distance(p, lantern) / reach;
    var lit = flicker / (1.0 + dl * dl * 9.0);
    var hot = flicker * 0.004 / (dl * dl + 0.004);

    for (var i = 0; i < 8; i++) {
        let click = piko.clicks[i];
        let age = piko.time - click.z;
        if (age > 14.0) {
            continue;
        }
        // Flares up, then burns down over a quarter of a minute.
        let burn = (1.0 + 2.5 * exp(-age * 5.0)) * pow(1.0 - age / 14.0, 1.5);
        let d = distance(p, to_plane(click.xy)) / reach;
        lit += burn * 0.55 / (1.0 + d * d * 16.0);
        hot += burn * 0.0018 / (d * d + 0.002);
    }

    // Night sky and four rows of trees, far to near. Mist hangs between the rows.
    var albedo = mix(vec3f(0.10, 0.13, 0.22), vec3f(0.03, 0.04, 0.09), clamp(p.y * 0.6 + 0.5, 0.0, 1.0));
    var catch_light = 0.10;
    for (var k = 0; k < 4; k++) {
        let depth = f32(k) / 3.0;
        let scale = mix(7.0, 2.2, depth);
        let base = mix(0.05, -0.75, depth) + 0.05 * vnoise(vec2f(p.x * 1.5 + f32(k) * 9.0, 0.0));
        let sway = 0.006 * sin(t * 0.8 + p.x * 3.0 + f32(k)) * clamp(p.y - base, 0.0, 1.0);
        let cover = firs(p + vec2f(sway, 0.0), scale, base, f32(k) * 17.3 + 1.0);
        let bark = mix(vec3f(0.24, 0.27, 0.36), vec3f(0.11, 0.12, 0.13), depth);
        albedo = mix(albedo, bark, cover);
        catch_light = mix(catch_light, mix(0.45, 1.0, depth), cover);
        let mist = vnoise(vec2f(p.x * 1.2 + t * 0.03 * (1.0 + depth), p.y * 3.0 + f32(k) * 5.0));
        albedo = mix(albedo, vec3f(0.26, 0.31, 0.40), (1.0 - depth * 0.6) * 0.30 * mist);
    }

    let moonlight = vec3f(0.16, 0.22, 0.38);
    var color = albedo * (moonlight + piko_props.light * lit * catch_light * 6.0);
    color += piko_props.light * lit * 0.10;
    color += mix(piko_props.light, vec3f(1.0), 0.6) * hot;

    let d = frag_coord / piko.resolution - 0.5;
    color *= 1.0 - dot(d, d) * 0.6;
    let n = hash21(frag_coord);
    return vec4f(color + (n - 0.5) / 255.0, 1.0);
}

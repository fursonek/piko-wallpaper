// Comet: the cursor drags a glowing tail through the stars; a click throws sparks.

fn hash21(p: vec2f) -> f32 {
    return fract(sin(dot(p, vec2f(127.1, 311.7))) * 43758.5453);
}

fn hash22(p: vec2f) -> vec2f {
    return fract(sin(vec2f(dot(p, vec2f(127.1, 311.7)), dot(p, vec2f(269.5, 183.3)))) * 43758.5453);
}

fn to_plane(pixel: vec2f) -> vec2f {
    return (pixel * 2.0 - piko.resolution) / piko.resolution.y;
}

fn stars(p: vec2f, scale: f32, t: f32) -> f32 {
    let q = p * scale;
    let cell = floor(q);
    let rnd = hash22(cell);
    let d = length(fract(q) - 0.5 - (rnd - 0.5) * 0.7);
    let twinkle = 0.6 + 0.4 * sin(t * (1.0 + rnd.x * 2.0) + rnd.y * 6.2831);
    return smoothstep(0.07, 0.0, d) * step(0.72, rnd.x) * twinkle;
}

// Distance from `p` to the segment `a`..`b`, and how far along it the nearest point is.
fn segment(p: vec2f, a: vec2f, b: vec2f) -> vec2f {
    let ab = b - a;
    let along = clamp(dot(p - a, ab) / max(dot(ab, ab), 1e-6), 0.0, 1.0);
    return vec2f(length(p - a - ab * along), along);
}

fn piko_main(frag_coord: vec2f) -> vec4f {
    let p = to_plane(frag_coord);
    let t = piko.time * piko_props.speed;

    var color = mix(vec3f(0.015, 0.015, 0.05), vec3f(0.05, 0.03, 0.12), frag_coord.y / piko.resolution.y);
    let drift = vec2f(t * 0.004, t * 0.001);
    color += vec3f(0.80, 0.86, 1.0) * stars(p + drift, 9.0, t) * 0.55;
    color += vec3f(1.0, 0.92, 0.85) * stars(p + drift * 2.0 + 7.0, 5.0, t) * 0.85;

    // The tail: the trail drawn as a ribbon that thins and cools with age.
    var glow = 0.0;
    var core = 0.0;
    for (var i = 0; i < 31; i++) {
        let a = piko.trail[i];
        let b = piko.trail[i + 1];
        let age = piko.time - a.z;
        if (piko.time - b.z > 1.2) {
            break;
        }
        let hit = segment(p, to_plane(a.xy), to_plane(b.xy));
        let life = clamp(1.0 - (age + hit.y / 30.0) / 1.05, 0.0, 1.0);
        let width = 0.004 + 0.022 * life * life;
        glow = max(glow, exp(-hit.x * hit.x / (width * width * 6.0)) * life);
        core = max(core, smoothstep(width, width * 0.25, hit.x) * life);
    }
    color += piko_props.tail * glow * 0.75;
    color += mix(piko_props.tail, vec3f(1.0), 0.75) * core * core;

    if (piko.mouse.x >= 0.0) {
        let d = distance(p, to_plane(piko.mouse));
        let size = 1.0 + 0.6 * f32(piko.mouse_down);
        color += mix(piko_props.tail, vec3f(1.0), 0.6) * 0.0009 * size / (d * d + 0.0004);
    }

    // Sparks: each click throws a ring of them that slows down and burns out.
    for (var i = 0; i < 8; i++) {
        let click = piko.clicks[i];
        let age = piko.time - click.z;
        if (age > 1.6) {
            continue;
        }
        let origin = to_plane(click.xy);
        if (distance(p, origin) > 0.75) {
            continue;
        }
        let fade = 1.0 - age / 1.6;
        for (var k = 0; k < 18; k++) {
            let rnd = hash22(vec2f(f32(k) + 1.0, click.z));
            let angle = (f32(k) + rnd.x) * 6.2831 / 18.0;
            let reach = (0.18 + 0.42 * rnd.y) * (1.0 - exp(-age * 2.6));
            let spark = origin + vec2f(cos(angle), sin(angle)) * reach + vec2f(0.0, age * age * 0.10);
            let d = distance(p, spark);
            color += mix(vec3f(1.0, 0.85, 0.55), piko_props.tail, rnd.y) * 0.00012 * fade * fade / (d * d + 0.00004);
        }
        color += vec3f(1.0, 0.95, 0.9) * exp(-distance(p, origin) * 9.0) * exp(-age * 9.0);
    }

    let n = hash21(frag_coord);
    return vec4f(color + (n - 0.5) / 255.0, 1.0);
}

// Needles: a field of compass needles that point at the cursor. A click sends a shockwave.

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
    return (pixel * 2.0 - piko.resolution) / piko.resolution.y;
}

fn piko_main(frag_coord: vec2f) -> vec4f {
    let p = to_plane(frag_coord);
    let t = piko.time * piko_props.speed;
    let cells = piko_props.density * 0.5;
    let cell = floor(p * cells);
    let center = (cell + 0.5) / cells;

    // Without a cursor the needles follow a slow wind.
    var angle = vnoise(center * 1.3 + t * 0.05) * 12.566;
    var pull = 0.0;
    if (piko.mouse.x >= 0.0) {
        let to_mouse = to_plane(piko.mouse) - center;
        let near = exp(-length(to_mouse) * 1.1);
        pull = near;
        let wind = vec2f(cos(angle), sin(angle));
        let aim = normalize(to_mouse + 1e-5);
        let blend = mix(wind, aim, clamp(0.35 + near * 1.6, 0.0, 1.0));
        angle = atan2(blend.y, blend.x);
    }

    // A shockwave spins the needles it passes and lights them up.
    var shock = 0.0;
    for (var i = 0; i < 8; i++) {
        let click = piko.clicks[i];
        let age = piko.time - click.z;
        if (age > 3.0) {
            continue;
        }
        let x = distance(center, to_plane(click.xy)) - age * 0.9;
        let wave = exp(-x * x * 40.0) * exp(-age * 1.1);
        shock += wave;
        angle += wave * 5.0 * sign(hash21(cell) - 0.5);
    }

    let dir = vec2f(cos(angle), sin(angle));
    let local = (p - center) * cells;
    let along = dot(local, dir);
    let across = dot(local, vec2f(-dir.y, dir.x));
    let length_half = 0.40 + 0.05 * shock;
    // A needle: thick at the tail, tapering to the tip that points the way.
    let taper = mix(0.13, 0.03, clamp((along + length_half) / (2.0 * length_half), 0.0, 1.0));
    let blur = cells * 1.5 / piko.resolution.y;
    let shape = smoothstep(taper + blur, taper - blur, abs(across))
        * smoothstep(length_half + blur, length_half - blur, abs(along));

    let brightness = 0.34 + 0.75 * pull + 0.9 * shock + 0.10 * hash21(cell + 3.0);
    var color = mix(vec3f(0.035, 0.045, 0.07), vec3f(0.06, 0.075, 0.11), frag_coord.y / piko.resolution.y);
    color += mix(piko_props.color, vec3f(1.0), clamp(shock * 0.8 + pull * 0.25, 0.0, 0.9)) * shape * brightness;
    if (piko.mouse.x >= 0.0) {
        color += piko_props.color * exp(-distance(p, to_plane(piko.mouse)) * 3.5) * 0.10;
    }

    let n = hash21(frag_coord + 0.5);
    return vec4f(color + (n - 0.5) / 255.0, 1.0);
}

// Ember: sparks rising from a fire that is just out of frame.

fn hash21(p: vec2f) -> f32 {
    return fract(sin(dot(p, vec2f(127.1, 311.7))) * 43758.5453);
}

fn vnoise(p: vec2f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash21(i), hash21(i + vec2f(1.0, 0.0)), u.x),
        mix(hash21(i + vec2f(0.0, 1.0)), hash21(i + vec2f(1.0, 1.0)), u.x),
        u.y,
    );
}

fn sparks(uv: vec2f, scale: f32, speed: f32, seed: f32) -> f32 {
    let t = piko.time * piko_props.speed;
    var p = uv * scale;
    p.y -= t * speed;
    // Rising air makes them weave as they climb.
    p.x += sin(p.y * 1.3 + seed) * 0.35 + sin(t * 0.5 + seed) * 0.2;
    let cell = floor(p);
    let rnd = hash21(cell + seed);
    let center = vec2f(0.2 + 0.6 * hash21(cell + seed + 5.0), 0.5);
    let d = distance(fract(p), center);
    let flicker = 0.55 + 0.45 * sin(t * (3.0 + rnd * 6.0) + rnd * 60.0);
    return (smoothstep(0.09, 0.0, d) + smoothstep(0.30, 0.0, d) * 0.18) * flicker * step(0.45, rnd);
}

fn piko_main(frag_coord: vec2f) -> vec4f {
    let res = piko.resolution;
    let uv = vec2f(frag_coord.x / res.y, 1.0 - frag_coord.y / res.y);
    let height = uv.y;

    // Firelight from below, with smoke thinning it out higher up.
    let smoke = vnoise(vec2f(uv.x * 2.0, uv.y * 1.5 - piko.time * piko_props.speed * 0.06));
    var color = mix(vec3f(0.42, 0.11, 0.03), vec3f(0.03, 0.02, 0.04), smoothstep(0.0, 0.75, height + smoke * 0.25));
    color += vec3f(1.0, 0.42, 0.10) * exp(-height * 6.0) * 0.45;

    // Sparks cool from yellow to red and fade as they rise.
    let fade = smoothstep(1.05, 0.15, height);
    let glow = sparks(uv, 5.0, 0.22, 2.0) * 1.3 + sparks(uv, 9.0, 0.34, 19.0) + sparks(uv, 15.0, 0.50, 43.0) * 0.8;
    color += mix(vec3f(1.0, 0.25, 0.05), vec3f(1.0, 0.80, 0.35), fade) * glow * fade;

    let d = frag_coord / res - 0.5;
    color *= 1.0 - dot(d, d) * 0.7;
    let n = hash21(frag_coord);
    return vec4f(color + (n - 0.5) / 255.0, 1.0);
}

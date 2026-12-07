// Fireflies: warm lights blinking lazily in a dark wood.

fn hash21(p: vec2f) -> f32 {
    return fract(sin(dot(p, vec2f(127.1, 311.7))) * 43758.5453);
}

fn hash11(x: f32) -> f32 {
    return fract(sin(x * 127.1) * 43758.5453);
}

fn fireflies(uv: vec2f, scale: f32, seed: f32) -> f32 {
    let t = piko.time * piko_props.speed;
    let p = uv * scale + vec2f(seed, seed * 0.37);
    let cell = floor(p);
    let rnd = hash21(cell + seed);
    // Each one loops around inside its cell and blinks on its own rhythm.
    let center = 0.5 + 0.28 * vec2f(
        sin(t * (0.25 + rnd * 0.4) + rnd * 50.0),
        cos(t * (0.20 + rnd * 0.5) + rnd * 80.0),
    );
    let d = distance(fract(p), center);
    let blink = pow(0.5 + 0.5 * sin(t * (0.6 + rnd * 1.3) + rnd * 100.0), 3.0);
    return (smoothstep(0.045, 0.0, d) + smoothstep(0.30, 0.0, d) * 0.30) * blink * step(0.4, rnd);
}

fn piko_main(frag_coord: vec2f) -> vec4f {
    let res = piko.resolution;
    let uv = vec2f(frag_coord.x / res.y, 1.0 - frag_coord.y / res.y);
    let screen = frag_coord / res;

    // Dusk light filtering down between the trees.
    var color = mix(vec3f(0.02, 0.07, 0.07), vec3f(0.05, 0.14, 0.16), pow(1.0 - screen.y, 1.4));

    // Three rows of trunks, the nearest darkest and widest.
    for (var i = 0; i < 3; i++) {
        let k = f32(i);
        let spacing = 0.30 - k * 0.06;
        let x = uv.x + k * 0.41;
        let id = floor(x / spacing);
        let local = fract(x / spacing) - 0.5 + (hash11(id + k * 7.0) - 0.5) * 0.5;
        let width = 0.04 + k * 0.035 + hash11(id + 3.0) * 0.05;
        // Skip some trunks so the rows do not read as a fence.
        let present = step(0.3, hash11(id * 1.7 + k * 13.0));
        let trunk = smoothstep(width, width - 0.03, abs(local)) * present * (0.45 + 0.2 * k);
        let tone = mix(vec3f(0.03, 0.09, 0.10), vec3f(0.005, 0.02, 0.025), (k + 1.0) / 3.0);
        color = mix(color, tone, trunk);
    }

    let glow = fireflies(uv, 3.5, 3.0) * 0.9 + fireflies(uv, 6.0, 17.0) * 0.9 + fireflies(uv, 10.0, 41.0) * 0.6;
    color += piko_props.glow * glow;

    let d = screen - 0.5;
    color *= 1.0 - dot(d, d) * 0.8;
    let n = hash21(frag_coord);
    return vec4f(color + (n - 0.5) / 255.0, 1.0);
}

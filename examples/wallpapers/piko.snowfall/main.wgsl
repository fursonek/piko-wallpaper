// Snowfall: soft flakes drifting past at four depths on a still winter night.

fn hash21(p: vec2f) -> f32 {
    return fract(sin(dot(p, vec2f(127.1, 311.7))) * 43758.5453);
}

fn snow_layer(uv: vec2f, scale: f32, speed: f32, seed: f32) -> f32 {
    let t = piko.time * piko_props.speed;
    var p = uv * scale;
    p.y -= t * speed;
    p.x += sin(t * 0.3 + seed) * 0.4 + p.y * 0.15;
    let cell = floor(p);
    let rnd = hash21(cell + seed);
    // Each flake wanders a little inside its cell.
    let center = vec2f(
        0.5 + 0.3 * sin(t * (0.4 + rnd) + rnd * 30.0),
        0.2 + 0.6 * hash21(cell + seed + 9.1),
    );
    let radius = 0.05 + rnd * 0.09;
    let d = distance(fract(p), center);
    return smoothstep(radius, radius * 0.25, d) * step(0.35, rnd);
}

fn piko_main(frag_coord: vec2f) -> vec4f {
    let res = piko.resolution;
    let uv = vec2f(frag_coord.x / res.y, 1.0 - frag_coord.y / res.y);
    let screen = frag_coord / res;

    // Cold sky with a faint glow near the ground.
    var color = mix(vec3f(0.05, 0.08, 0.16), vec3f(0.16, 0.22, 0.34), pow(screen.y, 1.6));
    color += vec3f(0.30, 0.34, 0.45) * exp(-(1.0 - screen.y) * 9.0) * 0.5;

    // Rolling snowbanks along the bottom.
    let bank = 0.10 + 0.035 * sin(uv.x * 2.1 + 1.0) + 0.02 * sin(uv.x * 5.3);
    color = mix(color, vec3f(0.62, 0.68, 0.80), smoothstep(bank + 0.004, bank - 0.004, uv.y));

    color += vec3f(0.75, 0.82, 0.95) * snow_layer(uv, 22.0, 0.22, 11.0) * 0.30;
    color += vec3f(0.82, 0.88, 0.98) * snow_layer(uv, 14.0, 0.34, 23.0) * 0.50;
    color += vec3f(0.90, 0.94, 1.00) * snow_layer(uv, 8.0, 0.50, 37.0) * 0.75;
    color += vec3f(1.00, 1.00, 1.00) * snow_layer(uv, 4.5, 0.75, 53.0) * 0.55;

    let n = hash21(frag_coord);
    return vec4f(color + (n - 0.5) / 255.0, 1.0);
}

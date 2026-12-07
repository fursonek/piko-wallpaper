// Cumulus: fair-weather clouds drifting across a bright afternoon sky.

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

fn fbm(p: vec2f) -> f32 {
    var value = 0.0;
    var amplitude = 0.5;
    var q = p;
    for (var i = 0; i < 5; i++) {
        value += amplitude * vnoise(q);
        q = q * 2.02 + vec2f(9.1, 3.3);
        amplitude *= 0.5;
    }
    return value;
}

fn piko_main(frag_coord: vec2f) -> vec4f {
    let res = piko.resolution;
    let uv = vec2f(frag_coord.x / res.y, 1.0 - frag_coord.y / res.y);
    let t = piko.time * piko_props.speed * 0.012;

    var color = mix(vec3f(0.62, 0.80, 0.96), vec3f(0.16, 0.42, 0.82), pow(uv.y, 0.8));

    // Two decks of cloud moving at different speeds. Sampling the noise again slightly
    // toward the sun gives each cloud a lit top and a shaded base.
    for (var i = 0; i < 2; i++) {
        let k = f32(i);
        let p = vec2f(uv.x * (1.3 + k * 0.8) + t * (1.0 + k * 0.7) + k * 5.0, uv.y * (2.6 + k * 1.2));
        let density = fbm(p);
        let cover = smoothstep(0.50 - k * 0.03, 0.72, density);
        let lit = fbm(p + vec2f(0.06, 0.10));
        let shade = clamp(0.62 + (density - lit) * 2.6, 0.0, 1.0);
        let cloud = mix(vec3f(0.60, 0.68, 0.80), vec3f(1.0, 0.99, 0.96), shade);
        color = mix(color, cloud, cover * (0.92 - k * 0.25));
    }

    let n = hash21(frag_coord);
    return vec4f(color + (n - 0.5) / 255.0, 1.0);
}

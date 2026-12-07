// Nebula: slowly churning clouds of interstellar gas, built from domain-warped noise.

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
    for (var i = 0; i < 4; i++) {
        value += amplitude * vnoise(q);
        q = vec2f(q.x * 1.6 - q.y * 1.2, q.x * 1.2 + q.y * 1.6) + vec2f(3.1, 7.7);
        amplitude *= 0.5;
    }
    return value;
}

fn piko_main(frag_coord: vec2f) -> vec4f {
    let res = piko.resolution;
    let uv = (frag_coord * 2.0 - res) / res.y;
    let t = piko.time * piko_props.speed * 0.025;

    // Warp the noise by itself twice; each pass folds the clouds into finer filaments.
    let q = vec2f(fbm(uv * 1.1 + vec2f(0.0, t)), fbm(uv * 1.1 + vec2f(5.2, 1.3 - t)));
    let r = vec2f(
        fbm(uv * 1.4 + 3.5 * q + vec2f(1.7, 9.2) + t * 0.6),
        fbm(uv * 1.4 + 3.5 * q + vec2f(8.3, 2.8) - t * 0.5),
    );
    let f = fbm(uv * 1.2 + 3.0 * r);

    var color = mix(vec3f(0.02, 0.02, 0.07), vec3f(0.36, 0.12, 0.58), clamp(f * f * 3.4, 0.0, 1.0));
    color = mix(color, vec3f(0.98, 0.38, 0.48), clamp(length(q) * 0.6, 0.0, 1.0) * f);
    color = mix(color, vec3f(0.18, 0.62, 0.98), clamp(r.x * r.x * 1.2, 0.0, 1.0) * 0.6);
    color *= f * 1.7 + 0.12;

    // Stars show through where the gas is thin.
    let cell = floor(frag_coord / 2.5);
    let star = step(0.9972, hash21(cell));
    let twinkle = 0.55 + 0.45 * sin(piko.time * piko_props.speed * 1.7 + hash21(cell + 3.0) * 6.2831);
    color += vec3f(0.9, 0.95, 1.0) * star * twinkle * (1.0 - clamp(f * 1.6, 0.0, 1.0));

    let d = frag_coord / res - 0.5;
    color *= 1.0 - dot(d, d) * 0.7;
    return vec4f(pow(color, vec3f(0.92)), 1.0);
}

// Aurora: slow drifting bands of colour. Cheap enough for integrated GPUs.

fn hash(p: vec2f) -> f32 {
    return fract(sin(dot(p, vec2f(127.1, 311.7))) * 43758.5453);
}

fn noise(p: vec2f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash(i), hash(i + vec2f(1.0, 0.0)), u.x),
        mix(hash(i + vec2f(0.0, 1.0)), hash(i + vec2f(1.0, 1.0)), u.x),
        u.y,
    );
}

fn fbm(p: vec2f) -> f32 {
    var value = 0.0;
    var amplitude = 0.5;
    var q = p;
    for (var i = 0; i < 4; i++) {
        value += amplitude * noise(q);
        q = q * 2.03 + vec2f(17.0, 9.0);
        amplitude *= 0.5;
    }
    return value;
}

fn piko_main(frag_coord: vec2f) -> vec4f {
    let uv = frag_coord / piko.resolution;
    let aspect = piko.resolution.x / piko.resolution.y;
    let p = vec2f(uv.x * aspect, uv.y);
    let t = piko.time * piko_props.speed * 0.06;

    // Night sky gradient.
    var color = mix(vec3f(0.02, 0.03, 0.08), vec3f(0.01, 0.01, 0.03), uv.y);

    // Three curtains of light at different depths.
    for (var i = 0; i < 3; i++) {
        let layer = f32(i);
        let warp = fbm(vec2f(p.x * (1.2 + layer * 0.5) + t * (1.0 + layer * 0.4), layer * 3.7 + t));
        let center = 0.30 + layer * 0.12 + (warp - 0.5) * 0.35;
        let band = exp(-pow((uv.y - center) / (0.10 + 0.05 * warp), 2.0));
        let rays = 0.6 + 0.4 * noise(vec2f(p.x * 28.0 + layer * 11.0, t * 4.0));
        let hue = mix(vec3f(0.10, 0.95, 0.60), vec3f(0.45, 0.30, 1.00), fbm(vec2f(p.x * 0.8 - t, layer)));
        color += hue * band * rays * (0.55 - layer * 0.12);
    }

    // Sparse twinkling stars.
    let cell = floor(frag_coord / 3.0);
    let star = step(0.9985, hash(cell));
    let twinkle = 0.6 + 0.4 * sin(piko.time * piko_props.speed * 2.0 + hash(cell + 7.0) * 6.2831);
    color += vec3f(star * twinkle * 0.8) * (1.0 - uv.y * 0.6);

    // Soft vignette and a gentle tone curve.
    let d = uv - 0.5;
    color *= 1.0 - dot(d, d) * 0.6;
    color = color / (1.0 + color * 0.35);
    return vec4f(pow(color, vec3f(0.9)), 1.0);
}

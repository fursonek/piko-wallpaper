// Warp: stars streaming past as if the desktop were flying through space.

fn hash21(p: vec2f) -> f32 {
    return fract(sin(dot(p, vec2f(127.1, 311.7))) * 43758.5453);
}

fn piko_main(frag_coord: vec2f) -> vec4f {
    let res = piko.resolution;
    let uv = (frag_coord * 2.0 - res) / res.y;
    let t = piko.time * piko_props.speed * 0.06;

    var color = mix(vec3f(0.01, 0.01, 0.04), vec3f(0.04, 0.02, 0.10), length(uv) * 0.6);

    // Ten shells of stars. Each shell grows from a point at the centre until it leaves the
    // screen, then starts over.
    for (var i = 0; i < 10; i++) {
        let k = f32(i);
        let depth = fract(k / 10.0 + t);
        let scale = mix(26.0, 0.6, depth);
        let p = uv * scale + vec2f(k * 13.7, k * 5.1);
        let cell = floor(p);
        let rnd = hash21(cell + k);
        let center = vec2f(hash21(cell + 1.7), hash21(cell + 8.3)) * 0.7 + 0.15;
        let d = distance(fract(p), center);
        let size = (0.03 + rnd * 0.05) * (0.4 + depth);
        let star = smoothstep(size, 0.0, d) * step(0.72, rnd);
        // Fade in from the distance and out again just before the shell wraps.
        let fade = smoothstep(0.0, 0.25, depth) * smoothstep(1.0, 0.85, depth);
        let tint = mix(vec3f(0.65, 0.78, 1.0), vec3f(1.0, 0.88, 0.75), hash21(cell + 4.2));
        color += tint * star * fade * (0.5 + depth);
    }

    // A faint glow where everything comes from.
    color += vec3f(0.25, 0.30, 0.60) * exp(-length(uv) * 3.5) * 0.25;
    return vec4f(color, 1.0);
}

// Flow: soft liquid gradient that drifts slowly and leans toward the cursor.

fn palette(t: f32) -> vec3f {
    let a = vec3f(0.52, 0.42, 0.62);
    let b = vec3f(0.42, 0.36, 0.34);
    let c = vec3f(1.0, 1.0, 1.0);
    let d = vec3f(0.10, 0.38, 0.62);
    return a + b * cos(6.2831 * (c * t + d));
}

fn piko_main(frag_coord: vec2f) -> vec4f {
    let res = piko.resolution;
    var p = (frag_coord * 2.0 - res) / res.y;
    let t = piko.time * piko_props.speed * 0.12;

    // The cursor gently bends the field around itself.
    if (piko.mouse.x >= 0.0) {
        let m = (piko.mouse * 2.0 - res) / res.y;
        let d = p - m;
        p += d * 0.18 * exp(-dot(d, d) * 2.5);
    }

    // Domain warping with a few cheap sine octaves.
    var q = p;
    for (var i = 1; i < 5; i++) {
        let k = f32(i);
        q = q + vec2f(
            sin(q.y * k * 0.9 + t * 1.3 + k * 1.7),
            cos(q.x * k * 0.8 - t * 1.1 + k * 2.3),
        ) * (0.55 / k);
    }

    let v = 0.5 + 0.5 * sin(q.x * 0.9 + q.y * 0.7 + t);
    var color = palette(v * 0.55 + length(q) * 0.08 + t * 0.15);

    // Deepen the shadows and keep it calm enough to sit behind icons.
    color = mix(vec3f(0.03, 0.03, 0.07), color, 0.25 + 0.6 * v);
    let d = frag_coord / res - 0.5;
    color *= 1.0 - dot(d, d) * 0.7;

    // A little dithering hides banding in the smooth gradients.
    let n = fract(sin(dot(frag_coord, vec2f(12.9898, 78.233))) * 43758.5453);
    return vec4f(color + (n - 0.5) / 255.0, 1.0);
}

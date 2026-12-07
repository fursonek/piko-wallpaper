// Ripple: a still pool disturbed by a few wandering drops, and by the cursor.

fn wave(p: vec2f, source: vec2f, phase: f32) -> f32 {
    let d = distance(p, source);
    return sin(d * 26.0 - piko.time * piko_props.speed * 2.2 + phase) / (1.0 + d * 5.0);
}

fn surface(p: vec2f, aspect: f32) -> f32 {
    let t = piko.time * piko_props.speed * 0.13;
    var h = wave(p, vec2f(sin(t * 1.3) * aspect * 0.6, cos(t * 1.1) * 0.55), 0.0);
    h += wave(p, vec2f(cos(t * 0.9 + 2.0) * aspect * 0.7, sin(t * 1.4 + 1.0) * 0.6), 2.1);
    h += wave(p, vec2f(sin(t * 0.7 + 4.0) * aspect * 0.5, sin(t * 0.8 + 3.0) * 0.7), 4.2);
    if (piko.mouse.x >= 0.0) {
        let m = (piko.mouse * 2.0 - piko.resolution) / piko.resolution.y;
        h += wave(p, m, 1.0) * 1.6;
    }
    return h;
}

fn piko_main(frag_coord: vec2f) -> vec4f {
    let res = piko.resolution;
    let aspect = res.x / res.y;
    let uv = (frag_coord * 2.0 - res) / res.y;

    // Slope of the surface, from two nearby samples, lights the ripples from the upper left.
    let e = 0.004;
    let h = surface(uv, aspect);
    let slope = vec2f(surface(uv + vec2f(e, 0.0), aspect) - h, surface(uv + vec2f(0.0, e), aspect) - h) / e;
    let light = clamp(dot(normalize(vec3f(-slope * 0.05, 1.0)), normalize(vec3f(-0.5, -0.6, 0.65))), 0.0, 1.0);

    var color = mix(vec3f(0.02, 0.16, 0.24), vec3f(0.03, 0.34, 0.42), frag_coord.y / res.y);
    color *= 0.55 + light * 0.75;
    color += vec3f(0.75, 0.95, 1.0) * pow(light, 24.0) * 0.55;

    let d = frag_coord / res - 0.5;
    color *= 1.0 - dot(d, d) * 0.6;
    let n = fract(sin(dot(frag_coord, vec2f(12.9898, 78.233))) * 43758.5453);
    return vec4f(color + (n - 0.5) / 255.0, 1.0);
}

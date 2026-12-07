// Contour: a topographic map whose terrain shifts slowly, like dunes.

fn hash21(p: vec2f) -> f32 {
    return fract(sin(dot(p, vec2f(127.1, 311.7))) * 43758.5453);
}

fn vnoise(p: vec2f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    return mix(
        mix(hash21(i), hash21(i + vec2f(1.0, 0.0)), u.x),
        mix(hash21(i + vec2f(0.0, 1.0)), hash21(i + vec2f(1.0, 1.0)), u.x),
        u.y,
    );
}

fn terrain(p: vec2f, t: f32) -> f32 {
    var height = 0.0;
    var amplitude = 0.55;
    var q = p;
    for (var i = 0; i < 3; i++) {
        height += amplitude * vnoise(q + vec2f(t, -t * 0.7) * (1.0 + f32(i) * 0.6));
        q = q * 2.05 + vec2f(11.3, 4.7);
        amplitude *= 0.45;
    }
    return height;
}

fn piko_main(frag_coord: vec2f) -> vec4f {
    let res = piko.resolution;
    let uv = frag_coord / res.y;
    let height = terrain(uv * 2.2, piko.time * piko_props.speed * 0.018);

    // Contour lines every 1/14 of the height range; every fifth one is an index line.
    let levels = height * 14.0;
    let width = fwidth(levels);
    let line = smoothstep(width * 1.4, 0.0, abs(fract(levels - 0.5) - 0.5));
    let index_levels = levels / 5.0;
    let index_line = smoothstep(fwidth(index_levels) * 1.5, 0.0, abs(fract(index_levels - 0.5) - 0.5));

    // Land tint follows elevation: deep green valleys to pale ridges.
    var color = mix(vec3f(0.05, 0.09, 0.10), vec3f(0.12, 0.20, 0.18), smoothstep(0.2, 0.9, height));
    color = mix(color, vec3f(0.35, 0.72, 0.62), line * 0.45);
    color = mix(color, vec3f(0.70, 0.92, 0.80), index_line * 0.55);

    let screen = frag_coord / res - 0.5;
    color *= 1.0 - dot(screen, screen) * 0.8;
    return vec4f(color, 1.0);
}

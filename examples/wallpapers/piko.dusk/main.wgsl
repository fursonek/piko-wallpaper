// Dusk: layered mountain silhouettes under a slowly shifting evening sky.

fn hash1(x: f32) -> f32 {
    return fract(sin(x * 127.1) * 43758.5453);
}

fn noise1(x: f32) -> f32 {
    let i = floor(x);
    let f = fract(x);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(hash1(i), hash1(i + 1.0), u);
}

fn ridge(x: f32, seed: f32) -> f32 {
    var height = 0.0;
    var amplitude = 0.5;
    var frequency = 1.0;
    for (var i = 0; i < 5; i++) {
        height += amplitude * noise1(x * frequency + seed);
        amplitude *= 0.5;
        frequency *= 2.1;
    }
    return height;
}

fn piko_main(frag_coord: vec2f) -> vec4f {
    let res = piko.resolution;
    let uv = vec2f(frag_coord.x / res.x, 1.0 - frag_coord.y / res.y);
    let x = uv.x * res.x / res.y;
    let t = piko.time * piko_props.speed * 0.02;

    // Sky: warm horizon fading into a deep blue, breathing very slowly.
    let warmth = 0.5 + 0.5 * sin(piko.time * piko_props.speed * 0.03);
    let horizon = mix(vec3f(0.98, 0.52, 0.32), vec3f(0.95, 0.38, 0.48), warmth);
    let zenith = vec3f(0.10, 0.12, 0.30);
    var color = mix(horizon, zenith, pow(uv.y, 0.75));

    // Sun glow sitting on the horizon.
    let sun = vec2f(0.68 * res.x / res.y, 0.36);
    let glow = exp(-distance(vec2f(x, uv.y), sun) * 4.5);
    color += vec3f(1.0, 0.72, 0.42) * glow * 0.8;

    // Five mountain layers, far to near, each drifting at its own speed.
    for (var i = 0; i < 5; i++) {
        let layer = f32(i);
        let depth = layer / 4.0;
        let height = 0.46 - depth * 0.30
            + ridge(x * (1.2 + layer * 0.5) + t * (1.0 + layer * 1.5), layer * 13.7) * (0.26 - depth * 0.08);
        let tint = mix(vec3f(0.48, 0.34, 0.50), vec3f(0.04, 0.04, 0.10), depth);
        let haze = mix(tint, color, 0.35 * (1.0 - depth));
        let edge = smoothstep(height + 1.5 / res.y, height - 1.5 / res.y, uv.y);
        color = mix(color, haze, edge);
    }

    let n = fract(sin(dot(frag_coord, vec2f(12.9898, 78.233))) * 43758.5453);
    return vec4f(color + (n - 0.5) / 255.0, 1.0);
}

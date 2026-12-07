// Tide: rolling layers of water under a low sun.

fn piko_main(frag_coord: vec2f) -> vec4f {
    let res = piko.resolution;
    let uv = vec2f(frag_coord.x / res.x, 1.0 - frag_coord.y / res.y);
    let x = uv.x * res.x / res.y;
    let t = piko.time * piko_props.speed;

    // Sky: deep teal overhead, peach at the horizon.
    var color = mix(vec3f(0.99, 0.66, 0.46), vec3f(0.12, 0.22, 0.42), smoothstep(0.42, 1.0, uv.y));
    let sun = vec2f(0.5 * res.x / res.y, 0.56);
    let dist = distance(vec2f(x, uv.y), sun);
    color += vec3f(1.0, 0.82, 0.55) * exp(-dist * 5.0) * 0.9;
    color = mix(color, vec3f(1.0, 0.95, 0.82), smoothstep(0.075, 0.068, dist));

    // Eight wave bands, back to front. Nearer ones are taller, slower and darker.
    for (var i = 0; i < 8; i++) {
        let layer = f32(i);
        let depth = layer / 7.0;
        let base = 0.50 - depth * 0.46;
        let amplitude = 0.008 + depth * 0.03;
        let frequency = 9.0 - depth * 5.0;
        let speed = 0.35 + depth * 0.5;
        let crest = base
            + amplitude * sin(x * frequency + t * speed + layer * 1.9)
            + amplitude * 0.5 * sin(x * frequency * 2.3 - t * speed * 1.4 + layer * 4.1);
        let water = mix(vec3f(0.36, 0.56, 0.68), vec3f(0.03, 0.09, 0.19), depth);
        // A thin bright line on each crest, strongest under the sun.
        let glint = exp(-abs(x - sun.x) * 2.2) * (1.0 - depth * 0.6);
        let rim = smoothstep(0.012, 0.0, crest - uv.y) * step(uv.y, crest);
        let shaded = water + vec3f(1.0, 0.72, 0.45) * rim * glint * 0.8;
        color = mix(color, shaded, smoothstep(crest + 1.5 / res.y, crest - 1.5 / res.y, uv.y));
    }

    let n = fract(sin(dot(frag_coord, vec2f(12.9898, 78.233))) * 43758.5453);
    return vec4f(color + (n - 0.5) / 255.0, 1.0);
}

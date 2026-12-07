// Prism: a field of slowly shifting crystal cells with glowing seams.

fn hash22(p: vec2f) -> vec2f {
    let q = vec2f(dot(p, vec2f(127.1, 311.7)), dot(p, vec2f(269.5, 183.3)));
    return fract(sin(q) * 43758.5453);
}

fn piko_main(frag_coord: vec2f) -> vec4f {
    let res = piko.resolution;
    let uv = frag_coord / res.y * 4.5;
    let t = piko.time * piko_props.speed * 0.25;
    let cell = floor(uv);
    let local = fract(uv);

    // Nearest and second-nearest cell centres; their difference marks the seams.
    var nearest = 8.0;
    var second = 8.0;
    var nearest_id = vec2f(0.0);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let offset = vec2f(f32(x), f32(y));
            let rnd = hash22(cell + offset);
            let point = offset + 0.5 + 0.38 * sin(t + rnd * 6.2831);
            let d = distance(local, point);
            if (d < nearest) {
                second = nearest;
                nearest = d;
                nearest_id = cell + offset;
            } else if (d < second) {
                second = d;
            }
        }
    }

    let rnd = hash22(nearest_id);
    // Jewel tones, with each cell shaded from its centre outward like a cut facet.
    // Stay within one family of colours (teal through violet) so it reads as one material.
    let hue = 3.3 + rnd.x * 1.9 + 0.25 * sin(piko.time * piko_props.speed * 0.05 + rnd.y * 6.2831);
    var color = 0.5 + 0.5 * cos(hue + vec3f(0.0, 2.1, 4.2));
    color = mix(vec3f(0.04, 0.05, 0.14), color, 0.22 + rnd.y * 0.42);
    color *= 0.75 + 0.5 * (1.0 - nearest);

    let seam = smoothstep(0.07, 0.0, second - nearest);
    color += vec3f(0.60, 0.78, 1.0) * seam * 0.4;

    let d = frag_coord / res - 0.5;
    color *= 1.0 - dot(d, d) * 0.8;
    return vec4f(color, 1.0);
}

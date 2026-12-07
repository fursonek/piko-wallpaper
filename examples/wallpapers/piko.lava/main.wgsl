// Lava: warm blobs that merge and split like the inside of a lava lamp.

fn piko_main(frag_coord: vec2f) -> vec4f {
    let res = piko.resolution;
    let uv = (frag_coord * 2.0 - res) / res.y;
    let aspect = res.x / res.y;
    let t = piko.time * piko_props.speed * 0.22;

    // Sum the influence of seven blobs; where the sum passes 1 they fuse.
    var field = 0.0;
    for (var i = 0; i < 7; i++) {
        let k = f32(i);
        let center = vec2f(
            sin(t * (0.50 + k * 0.11) + k * 2.4) * aspect * 0.78,
            sin(t * (0.37 + k * 0.07) + k * 1.3) * 0.82,
        );
        let radius = 0.26 + 0.10 * sin(k * 3.1 + t * 0.6);
        let d = uv - center;
        field += radius * radius / (dot(d, d) + 0.0005);
    }

    let inside = smoothstep(0.95, 1.05, field);
    let core = smoothstep(1.0, 2.6, field);

    var color = mix(vec3f(0.08, 0.02, 0.10), vec3f(0.20, 0.03, 0.14), frag_coord.y / res.y);
    // A soft halo just outside the surface.
    color += vec3f(0.95, 0.25, 0.20) * smoothstep(0.45, 1.0, field) * 0.35;
    let blob = mix(vec3f(0.96, 0.28, 0.22), vec3f(1.0, 0.78, 0.30), core);
    color = mix(color, blob, inside);

    let n = fract(sin(dot(frag_coord, vec2f(12.9898, 78.233))) * 43758.5453);
    return vec4f(color + (n - 0.5) / 255.0, 1.0);
}

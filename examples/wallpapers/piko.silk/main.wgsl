// Silk: a mesh gradient whose colours drift around each other without ever settling.

fn piko_main(frag_coord: vec2f) -> vec4f {
    let res = piko.resolution;
    let aspect = res.x / res.y;
    let uv = (frag_coord * 2.0 - res) / res.y;
    let t = piko.time * piko_props.speed * 0.09;

    var colors = array<vec3f, 6>(
        vec3f(0.98, 0.42, 0.52),
        vec3f(0.40, 0.36, 0.95),
        vec3f(0.14, 0.72, 0.92),
        vec3f(1.00, 0.72, 0.36),
        vec3f(0.62, 0.26, 0.86),
        vec3f(0.10, 0.20, 0.50),
    );

    // Blend the colours by inverse distance to six points on slow looping paths.
    var sum = vec3f(0.0);
    var total = 0.0;
    for (var i = 0; i < 6; i++) {
        let k = f32(i);
        let point = vec2f(
            sin(t * (0.7 + k * 0.13) + k * 1.9) * aspect * 0.85,
            cos(t * (0.5 + k * 0.17) + k * 2.7) * 0.85,
        );
        let d = uv - point;
        let weight = 1.0 / pow(dot(d, d) + 0.02, 1.6);
        sum += colors[i] * weight;
        total += weight;
    }
    var color = sum / total;

    // Slightly deepen it so desktop icons stay readable, then hide banding with dither.
    color = pow(color, vec3f(1.15)) * 0.92;
    let n = fract(sin(dot(frag_coord, vec2f(12.9898, 78.233))) * 43758.5453);
    return vec4f(color + (n - 0.5) / 255.0, 1.0);
}

// Rain: three depths of falling rain over blurred city lights.

fn hash11(x: f32) -> f32 {
    return fract(sin(x * 127.1) * 43758.5453);
}

fn hash21(p: vec2f) -> f32 {
    return fract(sin(dot(p, vec2f(127.1, 311.7))) * 43758.5453);
}

// One sheet of rain: narrow columns, each with a streak falling at its own speed.
fn rain_layer(uv: vec2f, columns: f32, speed: f32, length_scale: f32, seed: f32) -> f32 {
    let tilted = vec2f(uv.x + uv.y * 0.08, uv.y);
    let column = floor(tilted.x * columns);
    let rnd = hash11(column + seed);
    let x = fract(tilted.x * columns) - 0.5;
    let y = fract(tilted.y * length_scale + piko.time * piko_props.speed * speed * (0.7 + rnd * 0.6) + rnd * 17.0);
    let across = smoothstep(0.14, 0.0, abs(x + (rnd - 0.5) * 0.5));
    let along = smoothstep(0.0, 0.25, y) * smoothstep(1.0, 0.25, y) * y;
    return across * along * step(0.35, rnd);
}

fn piko_main(frag_coord: vec2f) -> vec4f {
    let res = piko.resolution;
    let uv = frag_coord / res.y;
    let screen = frag_coord / res;

    // Night sky to wet street.
    var color = mix(vec3f(0.04, 0.07, 0.14), vec3f(0.08, 0.13, 0.20), screen.y);

    // Out-of-focus lights: one soft disc per cell, breathing slowly.
    for (var layer = 0; layer < 2; layer++) {
        let scale = 3.0 + f32(layer) * 2.5;
        let grid = uv * scale + vec2f(f32(layer) * 3.7, 0.0);
        let cell = floor(grid);
        let rnd = hash21(cell + f32(layer) * 31.0);
        let center = vec2f(hash21(cell + 1.3), hash21(cell + 7.9)) * 0.6 + 0.2;
        let d = distance(fract(grid), center);
        let radius = 0.10 + rnd * 0.16;
        let disc = smoothstep(radius, radius * 0.72, d) * step(0.55, rnd);
        let warm = mix(vec3f(1.0, 0.62, 0.25), vec3f(0.35, 0.75, 1.0), step(0.8, rnd));
        let pulse = 0.6 + 0.4 * sin(piko.time * piko_props.speed * (0.3 + rnd) + rnd * 40.0);
        color += warm * disc * pulse * (0.22 + 0.16 * f32(layer)) * smoothstep(0.10, 0.70, screen.y);
    }

    let far = rain_layer(uv, 190.0, 1.1, 2.2, 0.0);
    let mid = rain_layer(uv, 110.0, 1.6, 1.5, 51.0);
    let near = rain_layer(uv, 55.0, 2.3, 0.9, 113.0);
    color += vec3f(0.62, 0.74, 0.92) * (far * 0.45 + mid * 0.75 + near * 1.1);

    let d = screen - 0.5;
    color *= 1.0 - dot(d, d) * 0.9;
    let n = hash21(frag_coord);
    return vec4f(color + (n - 0.5) / 255.0, 1.0);
}

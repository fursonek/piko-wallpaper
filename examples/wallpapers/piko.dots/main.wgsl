// Dots: a sheet of dots that swells under the cursor and ripples when you click.

fn hash21(p: vec2f) -> f32 {
    return fract(sin(dot(p, vec2f(127.1, 311.7))) * 43758.5453);
}

fn to_plane(pixel: vec2f) -> vec2f {
    return (pixel * 2.0 - piko.resolution) / piko.resolution.y;
}

// How strongly the pointer acts on the dot at `center`: x pushes its size, y is a push away
// from the cursor.
fn push(center: vec2f) -> vec3f {
    var size = 0.0;
    var away = vec2f(0.0);
    if (piko.mouse.x >= 0.0) {
        let offset = center - to_plane(piko.mouse);
        let near = exp(-dot(offset, offset) * 9.0);
        size += near * (1.0 + 0.6 * f32(piko.mouse_down));
        away += normalize(offset + 1e-5) * near * 0.035;
    }
    for (var i = 0; i < 8; i++) {
        let click = piko.clicks[i];
        let age = piko.time - click.z;
        if (age > 3.5) {
            continue;
        }
        let offset = center - to_plane(click.xy);
        let x = length(offset) - age * 0.8;
        let wave = exp(-x * x * 55.0) * exp(-age * 0.9);
        size += wave * 1.1;
        away += normalize(offset + 1e-5) * wave * 0.03;
    }
    return vec3f(size, away);
}

fn piko_main(frag_coord: vec2f) -> vec4f {
    let p = to_plane(frag_coord);
    let t = piko.time * piko_props.speed;
    let cells = piko_props.density * 0.5;

    var color = mix(vec3f(0.045, 0.045, 0.075), vec3f(0.025, 0.025, 0.045), frag_coord.y / piko.resolution.y);
    let home = floor(p * cells);
    // A pushed dot can reach into the next cell, so look at the neighbours too.
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            let cell = home + vec2f(f32(i), f32(j));
            let center = (cell + 0.5) / cells;
            let acted = push(center);
            // A slow swell passes through the sheet when nobody touches it.
            let swell = 0.5 + 0.5 * sin(center.x * 2.4 + center.y * 1.7 + t * 0.7)
                * sin(center.y * 2.9 - t * 0.5);
            let radius = (0.10 + 0.10 * swell + 0.30 * min(acted.x, 1.4)) / cells;
            let d = distance(p, center + acted.yz);
            let blur = 1.5 / piko.resolution.y;
            let dot_shape = smoothstep(radius + blur, radius - blur, d);
            let tint = mix(piko_props.first, piko_props.second,
                clamp(0.5 + 0.5 * sin(center.x * 1.3 - center.y * 0.9 + t * 0.15) + acted.x * 0.35, 0.0, 1.0));
            let bright = 0.45 + 0.25 * swell + 0.7 * min(acted.x, 1.2);
            color = mix(color, tint * bright, dot_shape);
        }
    }

    let n = hash21(frag_coord);
    return vec4f(color + (n - 0.5) / 255.0, 1.0);
}

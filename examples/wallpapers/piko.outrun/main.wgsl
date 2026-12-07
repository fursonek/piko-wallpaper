// Outrun: an endless neon grid rolling toward a striped sun.

fn piko_main(frag_coord: vec2f) -> vec4f {
    let res = piko.resolution;
    let uv = (frag_coord * 2.0 - res) / res.y;
    let p = vec2f(uv.x, -uv.y);
    let t = piko.time * piko_props.speed;
    let horizon = 0.05;

    var color = vec3f(0.0);
    if (p.y > horizon) {
        // Sky and sun.
        let h = (p.y - horizon) / (1.0 - horizon);
        color = mix(vec3f(0.95, 0.30, 0.55), vec3f(0.05, 0.02, 0.16), pow(h, 0.55));
        let center = vec2f(0.0, horizon + 0.42);
        let d = length(p - center);
        let sun_color = mix(piko_props.sun, vec3f(1.0, 0.85, 0.30), clamp((p.y - center.y + 0.36) / 0.72, 0.0, 1.0));
        // Horizontal gaps that widen toward the bottom of the disc and drift downward.
        let band = fract((p.y - center.y) * 9.0 + t * 0.12);
        let gap = smoothstep(0.0, 0.35, center.y - p.y + 0.02) * 0.62;
        let stripes = step(gap, band);
        let disc = smoothstep(0.36, 0.352, d) * mix(1.0, stripes, step(p.y, center.y + 0.02));
        color = mix(color, sun_color, disc);
        color += vec3f(1.0, 0.35, 0.60) * exp(-max(d - 0.36, 0.0) * 5.5) * 0.35;

        let star_cell = floor(frag_coord / 3.0);
        let star = step(0.9985, fract(sin(dot(star_cell, vec2f(127.1, 311.7))) * 43758.5453));
        color += vec3f(star) * smoothstep(0.25, 0.8, h) * 0.8 * f32(piko_props.stars);
    } else {
        // Ground: project the pixel onto a plane and draw grid lines in plane space.
        let depth = 1.0 / (horizon - p.y + 0.0001);
        let plane = vec2f(p.x * depth * 0.9, depth * 0.9 + t * 0.9);
        let cell = abs(fract(plane) - 0.5);
        let width = vec2f(0.012, 0.012) * depth * vec2f(1.0, 1.6) + 0.006;
        let line = max(smoothstep(width.x, 0.0, cell.x), smoothstep(width.y, 0.0, cell.y));
        let fade = exp(-depth * 0.085);
        color = mix(vec3f(0.03, 0.01, 0.09), vec3f(0.10, 0.03, 0.22), fade);
        color += mix(piko_props.grid, vec3f(1.0, 0.25, 0.80), clamp(depth * 0.06, 0.0, 1.0)) * line * fade * 1.25;
        // Glow where the grid meets the horizon.
        color += vec3f(1.0, 0.30, 0.65) * exp(-(horizon - p.y) * 22.0) * 0.6;
    }

    let n = fract(sin(dot(frag_coord, vec2f(12.9898, 78.233))) * 43758.5453);
    return vec4f(color + (n - 0.5) / 255.0, 1.0);
}

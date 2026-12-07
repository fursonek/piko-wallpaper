// Spectrum: bars that rise with the music the computer is playing. Needs the `audio`
// permission; without sound the bars rest in a slow ripple.

fn hash21(p: vec2f) -> f32 {
    return fract(sin(dot(p, vec2f(127.1, 311.7))) * 43758.5453);
}

// Loudness under bar `index` of `count`: the loudest of the bands it covers.
fn bar_level(index: i32, count: i32) -> f32 {
    let first = index * 64 / count;
    let last = max(first + 1, (index + 1) * 64 / count);
    var loud = 0.0;
    for (var band = first; band < last; band++) {
        loud = max(loud, piko_band(band));
    }
    return loud;
}

fn piko_main(frag_coord: vec2f) -> vec4f {
    let res = piko.resolution;
    let uv = frag_coord / res;
    let count = i32(clamp(piko_props.bars, 8.0, 64.0));
    let margin = 0.09;
    let base = 0.70;
    let x = (uv.x - margin) / (1.0 - 2.0 * margin);
    let tint = mix(piko_props.first, piko_props.second, clamp(x, 0.0, 1.0));

    // A dark room, lit from the floor by how loud it is.
    var color = mix(vec3f(0.040, 0.040, 0.068), vec3f(0.018, 0.018, 0.032), uv.y);
    let loud = clamp(piko.audio.x * piko_props.sensitivity, 0.0, 1.0);
    let floor_glow = exp(-abs(uv.y - base) * 5.5) * exp(-pow((uv.x - 0.5) * 1.9, 2.0));
    color += tint * floor_glow * (0.05 + 0.22 * loud);

    if (x >= 0.0 && x < 1.0) {
        let slot = x * f32(count);
        let index = i32(floor(slot));
        let rest = 0.014 + 0.009 * sin(f32(index) * 0.55 + piko.time * 1.3);
        let level = clamp(pow(bar_level(index, count) * piko_props.sensitivity, 1.35), 0.0, 1.0);
        let height = max(rest, level * 0.50);

        // Distances to the bar's edges in pixels, for clean edges at any size.
        let slot_px = res.x * (1.0 - 2.0 * margin) / f32(count);
        let side = (0.39 - abs(fract(slot) - 0.5)) * slot_px;
        let top = base - height;
        let column = smoothstep(-0.75, 0.75, side);
        let body = column * smoothstep(-0.75, 0.75, (uv.y - top) * res.y) * step(uv.y, base);
        let up = clamp((base - uv.y) / max(height, 0.001), 0.0, 1.0);
        color = mix(color, tint * (0.50 + 0.55 * up), body);

        // The floor mirrors the bars, fading with depth.
        let depth = uv.y - base;
        let mirror = column * step(base, uv.y) * smoothstep(height * 0.55, 0.0, depth);
        color = mix(color, tint * 0.8, mirror * 0.20);

        // Light above each bar.
        let above = max(top - uv.y, 0.0);
        color += tint * column * exp(-above * 26.0) * step(uv.y, top) * (0.05 + 0.30 * level);
    }

    let n = hash21(frag_coord);
    return vec4f(color + (n - 0.5) / 255.0, 1.0);
}

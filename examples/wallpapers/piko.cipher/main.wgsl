// Cipher: columns of shifting glyphs raining down the screen.

fn hash11(x: f32) -> f32 {
    return fract(sin(x * 127.1) * 43758.5453);
}

fn hash21(p: vec2f) -> f32 {
    return fract(sin(dot(p, vec2f(127.1, 311.7))) * 43758.5453);
}

fn piko_main(frag_coord: vec2f) -> vec4f {
    let res = piko.resolution;
    let cell_size = max(14.0, res.y / 54.0);
    let grid = frag_coord / vec2f(cell_size * 0.62, cell_size);
    let cell = floor(grid);
    let local = fract(grid);
    let rows = res.y / cell_size;
    let t = piko.time * piko_props.speed;

    // Each column has a head that falls and wraps, leaving a fading trail above it.
    let rnd = hash11(cell.x);
    let speed = 4.0 + rnd * 9.0;
    let span = rows + 18.0 + rnd * 20.0;
    let head = (t * speed + rnd * 100.0) % span;
    let behind = head - cell.y;
    let trail = select(0.0, exp(-behind * (0.10 + rnd * 0.10)), behind >= 0.0);
    let is_head = select(0.0, 1.0, behind >= 0.0 && behind < 1.0);

    // A glyph is a random 3x5 pattern of dots that reshuffles now and then.
    let shuffle = floor(t * (1.5 + hash21(cell) * 3.0) + hash21(cell) * 10.0);
    let dot_cell = floor(local * vec2f(3.0, 5.0));
    let lit = step(0.45, hash21(cell * 7.3 + dot_cell * 1.7 + shuffle));
    let dot_local = fract(local * vec2f(3.0, 5.0)) - 0.5;
    let shape = smoothstep(0.45, 0.25, max(abs(dot_local.x), abs(dot_local.y)));
    let glyph = lit * shape;

    var color = vec3f(0.0, 0.02, 0.02);
    color += piko_props.color * glyph * trail;
    color += vec3f(0.75, 1.0, 0.90) * glyph * is_head;
    // The glow of each trail spills slightly beyond its glyphs.
    color += piko_props.color * 0.3 * trail * 0.25;

    let d = frag_coord / res - 0.5;
    color *= 1.0 - dot(d, d) * 0.9;
    return vec4f(color, 1.0);
}

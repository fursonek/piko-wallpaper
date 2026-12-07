// Fireworks: a night sky over the city. A click sets one off; a few go up on their own.

const SPARKS: i32 = 28;
const LIFE: f32 = 2.2;

fn hash11(x: f32) -> f32 {
    return fract(sin(x * 127.1) * 43758.5453);
}

fn hash21(p: vec2f) -> f32 {
    return fract(sin(dot(p, vec2f(127.1, 311.7))) * 43758.5453);
}

fn hash22(p: vec2f) -> vec2f {
    return fract(sin(vec2f(dot(p, vec2f(127.1, 311.7)), dot(p, vec2f(269.5, 183.3)))) * 43758.5453);
}

fn to_plane(pixel: vec2f) -> vec2f {
    let uv = (pixel * 2.0 - piko.resolution) / piko.resolution.y;
    return vec2f(uv.x, -uv.y);
}

// Light from one shell that burst at `origin`, `age` seconds ago. `seed` picks its colours.
fn burst(p: vec2f, origin: vec2f, age: f32, seed: f32) -> vec3f {
    // Nothing reaches further than this, so most pixels skip the sparks altogether.
    let range = distance(p, origin + vec2f(0.0, -0.1 * age * age));
    if (age < 0.0 || age > LIFE || range > 0.62) {
        return vec3f(0.0);
    }
    let hue = hash11(seed) * 6.2831;
    let base = 0.55 + 0.45 * cos(hue + vec3f(0.0, 2.1, 4.2));
    let fade = pow(1.0 - age / LIFE, 1.6);
    var light = vec3f(0.0);
    for (var k = 0; k < SPARKS; k++) {
        let rnd = hash22(vec2f(f32(k) + 1.0, seed));
        let angle = (f32(k) + rnd.x * 0.8) * 6.2831 / f32(SPARKS);
        // Sparks fly out fast, are slowed by the air and then sink.
        let reach = (0.26 + 0.20 * rnd.y) * (1.0 - exp(-age * 2.4));
        let spark = origin + vec2f(cos(angle), sin(angle)) * reach - vec2f(0.0, 0.1 * age * age);
        let d = distance(p, spark);
        let flicker = 0.7 + 0.3 * sin(age * 30.0 + rnd.x * 40.0);
        let tint = mix(base, vec3f(1.0, 0.95, 0.85), 0.25 + 0.5 * exp(-age * 3.0));
        // A short streak behind each spark, toward where it came from.
        let back = normalize(origin - spark + 1e-5);
        let streak = distance(p, spark + back * clamp(dot(p - spark, back), 0.0, 0.05 * fade + 0.01));
        light += tint * flicker * (0.00030 / (d * d + 0.00006) + 0.00012 / (streak * streak + 0.00005));
    }
    light += vec3f(1.0, 0.96, 0.9) * exp(-distance(p, origin) * 7.0) * exp(-age * 7.0) * 1.5;
    return light * fade * smoothstep(0.62, 0.50, range);
}

fn piko_main(frag_coord: vec2f) -> vec4f {
    let p = to_plane(frag_coord);
    let t = piko.time * piko_props.speed;

    var color = mix(vec3f(0.07, 0.05, 0.14), vec3f(0.01, 0.01, 0.04), clamp(p.y * 0.6 + 0.5, 0.0, 1.0));
    let star_cell = floor(frag_coord / 3.0);
    color += vec3f(step(0.9988, hash21(star_cell))) * 0.5 * smoothstep(-0.3, 0.4, p.y);

    var light = vec3f(0.0);
    for (var i = 0; i < 8; i++) {
        let click = piko.clicks[i];
        light += burst(p, to_plane(click.xy), (piko.time - click.z) * piko_props.speed, click.z + 3.0);
    }
    if (piko_props.show != 0u) {
        // Two launchers take turns, each firing every few seconds from a new spot.
        for (var k = 0; k < 2; k++) {
            let period = 3.4 + 1.3 * f32(k);
            let shifted = t + f32(k) * 1.9;
            let round = floor(shifted / period);
            let spot = hash22(vec2f(round, f32(k) + 5.0));
            let origin = vec2f((spot.x - 0.5) * 2.6, 0.15 + spot.y * 0.6);
            light += burst(p, origin, shifted - round * period - 0.6, round * 7.0 + f32(k));
        }
    }
    color += light;

    // The skyline in front, its windows catching the light of the bursts.
    let block = floor(p.x * 7.0);
    let roof = -0.80 + 0.30 * hash11(block + 2.0) + 0.06 * step(0.5, hash11(floor(p.x * 14.0) + 9.0));
    let building = step(p.y, roof);
    let window_grid = vec2f(p.x * 56.0, p.y * 34.0);
    let window_on = step(0.86, hash21(floor(window_grid) + block))
        * step(0.3, fract(window_grid.x)) * step(0.45, fract(window_grid.y)) * step(p.y, roof - 0.03);
    let facade = vec3f(0.014, 0.014, 0.035) + vec3f(1.0, 0.78, 0.45) * window_on * 0.30
        + light * 0.05;
    color = mix(color, facade, building);

    let n = hash21(frag_coord + 0.5);
    return vec4f(color + (n - 0.5) / 255.0, 1.0);
}

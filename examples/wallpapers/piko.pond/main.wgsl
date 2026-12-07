// Pond: still water. A click drops a stone, the moving cursor leaves a wake.

fn hash21(p: vec2f) -> f32 {
    return fract(sin(dot(p, vec2f(127.1, 311.7))) * 43758.5453);
}

fn vnoise(p: vec2f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash21(i), hash21(i + vec2f(1.0, 0.0)), u.x),
               mix(hash21(i + vec2f(0.0, 1.0)), hash21(i + vec2f(1.0, 1.0)), u.x), u.y);
}

fn to_plane(pixel: vec2f) -> vec2f {
    return (pixel * 2.0 - piko.resolution) / piko.resolution.y;
}

// Height of the surface at `p`.
fn surface(p: vec2f) -> f32 {
    let t = piko.time * piko_props.speed;
    // A slow swell, so the water is never quite flat.
    var h = 0.010 * sin(p.x * 3.1 + t * 0.6) * sin(p.y * 2.7 - t * 0.45);
    h += 0.014 * (vnoise(p * 2.6 + vec2f(t * 0.12, -t * 0.09)) - 0.5);

    var rings = 0.0;
    for (var i = 0; i < 8; i++) {
        let click = piko.clicks[i];
        let age = piko.time - click.z;
        if (age > 7.0) {
            continue;
        }
        // A packet of waves riding just behind a front that moves outward.
        let d = distance(p, to_plane(click.xy));
        let x = d - age * 0.5;
        rings += sin(x * 42.0) * exp(-x * x * 26.0) * exp(-age * 0.75) / (1.0 + d * 1.5);
    }
    h += 0.055 * rings * piko_props.ripples;

    var wake = 0.0;
    for (var i = 0; i < 32; i++) {
        let point = piko.trail[i];
        let age = piko.time - point.z;
        if (age > 1.5) {
            continue;
        }
        let x = distance(p, to_plane(point.xy)) - age * 0.28;
        wake += sin(x * 70.0) * exp(-x * x * 160.0) * exp(-age * 3.2);
    }
    h += 0.006 * wake * piko_props.ripples;
    return h;
}

fn piko_main(frag_coord: vec2f) -> vec4f {
    let p = to_plane(frag_coord);
    let e = 2.0 / piko.resolution.y;
    let h = surface(p);
    let slope = vec2f(surface(p + vec2f(e, 0.0)) - h, surface(p + vec2f(0.0, e)) - h) / e;
    let normal = normalize(vec3f(-slope, 1.0));

    // What lies under the water, seen through the bent surface.
    let bed = p + normal.xy * 0.22;
    let t = piko.time * piko_props.speed;
    let stones = vnoise(bed * 5.0) * 0.6 + vnoise(bed * 11.0) * 0.4;
    let caustic = pow(abs(sin((vnoise(bed * 3.2 + t * 0.07) + vnoise(bed * 3.2 - t * 0.05)) * 6.2831)), 6.0);

    let depth = frag_coord.y / piko.resolution.y;
    var color = mix(piko_props.water * 1.15, piko_props.water * 0.42, depth);
    color *= 0.72 + 0.4 * stones;
    color += vec3f(0.55, 0.85, 0.80) * caustic * 0.10;

    // Sky light glancing off the slopes.
    let glint = pow(max(dot(normal, normalize(vec3f(-0.35, -0.55, 0.76))), 0.0), 60.0);
    color += vec3f(0.85, 0.97, 1.0) * glint * 0.9;
    color += vec3f(0.55, 0.80, 0.85) * clamp(length(slope) * 0.9, 0.0, 0.5) * 0.35;

    let d = frag_coord / piko.resolution - 0.5;
    color *= 1.0 - dot(d, d) * 0.7;
    let n = hash21(frag_coord);
    return vec4f(color + (n - 0.5) / 255.0, 1.0);
}

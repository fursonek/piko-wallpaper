// Pulse: a ring that beats with the bass, with the spectrum standing on it as spikes.
// Needs the `audio` permission; without sound the ring breathes slowly.

const PI = 3.14159265;
const SPIKES = 72.0;

fn hash21(p: vec2f) -> f32 {
    return fract(sin(dot(p, vec2f(127.1, 311.7))) * 43758.5453);
}

fn piko_main(frag_coord: vec2f) -> vec4f {
    let res = piko.resolution;
    let p = (frag_coord * 2.0 - res) / res.y / piko_props.size;
    let r = length(p);
    let px = 2.0 / res.y / piko_props.size;
    let gain = piko_props.sensitivity;
    let bass = clamp(piko.audio.y * gain, 0.0, 1.0);
    let loud = clamp(piko.audio.x * gain, 0.0, 1.0);

    // Both halves of the ring show the same spectrum: low notes at the top, high at the bottom.
    let around = abs(atan2(p.x, -p.y)) / PI;
    let spike = floor(around * SPIKES);
    let center = (spike + 0.5) / SPIKES;
    let band = center * 51.0;
    let low = i32(floor(band));
    let heard = mix(piko_band(low), piko_band(low + 1), fract(band)) * gain;
    let rest = 0.035 + 0.025 * sin(center * 38.0 + piko.time * 1.4);
    let reach = max(rest, clamp(pow(heard, 1.3), 0.0, 1.0)) * 0.30;

    let ring = 0.36 + 0.055 * bass + 0.006 * sin(piko.time * 0.8);
    let tint = mix(piko_props.first, piko_props.second, around);
    let middle = mix(piko_props.first, piko_props.second, 0.5);

    // Dark, with light spilling out of the ring as it gets louder.
    var color = vec3f(0.030, 0.030, 0.052) * (1.0 - 0.35 * clamp(r * 0.6, 0.0, 1.0));
    color += middle * exp(-r * 1.9) * (0.07 + 0.30 * loud);

    // The spikes: thin bars standing on the ring, with a gap between neighbours.
    let across = abs(fract(around * SPIKES) - 0.5);
    let bar = smoothstep(0.36, 0.30, across);
    let foot = ring + 0.012;
    let body = bar * smoothstep(foot - px, foot + px, r) * smoothstep(foot + reach + px, foot + reach - px, r);
    let along = clamp((r - foot) / max(reach, 0.001), 0.0, 1.0);
    color = mix(color, tint * (0.55 + 0.6 * along), body);

    // The ring itself and the disc inside it, which fills with light on a beat.
    let line = smoothstep(0.006 + px, 0.006 - px, abs(r - ring));
    color = mix(color, tint * (0.8 + 0.4 * bass), line);
    let inside = smoothstep(ring - 0.006, ring - 0.006 - px * 2.0, r);
    let swirl = 0.5 + 0.5 * sin(atan2(p.y, p.x) * 3.0 + piko.time * 0.35 + r * 9.0);
    let core = middle * (0.045 + 0.26 * bass * bass) * (0.6 + 0.4 * swirl) * (1.0 - 0.6 * r / ring);
    color = mix(color, color * 0.35 + core, inside);

    let n = hash21(frag_coord);
    return vec4f(color + (n - 0.5) / 255.0, 1.0);
}

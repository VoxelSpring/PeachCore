struct View {
    vp: mat4x4f,
    inverse_vp: mat4x4f,
    shadows: array<mat4x4f, 2>,
    eye: vec4f,       // xyz in meters, w simulation seconds
    viewport: vec4f,  // logical width, height, low quality, reduced motion
    sun: vec4f,
    lights: array<vec4f, 4>, // xyz in meters, w radius
    colors: array<vec4f, 4>,
    materials: vec4u,
}
@group(0) @binding(0) var<uniform> camera: View;
@group(0) @binding(1) var near_map: texture_depth_2d;
@group(0) @binding(2) var far_map: texture_depth_2d;
@group(0) @binding(3) var compare_depth: sampler_comparison;
@group(0) @binding(4) var opaque: texture_depth_2d;
@group(0) @binding(5) var<uniform> projection: mat4x4f;
@group(0) @binding(6) var glyphs: texture_2d<f32>;
@group(1) @binding(0) var surface_tiles: texture_2d_array<f32>;
@group(1) @binding(1) var surface_sampler: sampler;

const WATER = 1.0;
const EMISSIVE = 2.0;
const UI = 3.0;
const SKY = 4.0;
const WOOD = 5.0;
const STONE = 6.0;
const GRASS = 7.0;
const PETAL = 8.0;
const BRASS = 9.0;
const TARGET = 10.0;
const GLYPH = 11.0;

struct Geometry {
    @location(0) center: vec4f,
    @location(1) size: vec4f,
    @location(2) tint: vec4f,
    @location(3) local: vec4f,
    @location(4) normal: vec3f,
    @location(5) uv: vec2f,
    @location(6) color: vec4f,
}

struct Varying {
    @builtin(position) position: vec4f,
    @location(0) world: vec3f,
    @location(1) normal: vec3f,
    @location(2) color: vec4f,
    @location(3) @interpolate(flat) kind: f32,
    @location(4) shape: vec3f,
    @location(5) uv: vec2f,
    @location(6) @interpolate(flat) texture_axis: f32,
}

fn kind_of(g: Geometry) -> f32 {
    return select(g.center.w, g.local.w, g.center.w < 0.0);
}

fn world_position(g: Geometry) -> vec3f {
    return g.center.xyz + g.local.xyz * g.size.xyz;
}

// The same indexed geometry feeds the opaque depth and both shadow passes.
@vertex fn depth_vertex(g: Geometry) -> @builtin(position) vec4f {
    let kind = kind_of(g);
    if kind == WATER || kind == PETAL { return vec4f(2,2,2,1); }
    return projection * vec4f(world_position(g), 1);
}

fn noise(cell: vec2f) -> f32 {
    var p = fract(vec3f(cell.xyx) * vec3f(0.1031, 0.1030, 0.0973));
    p += dot(p, p.yzx + 33.33);
    return fract((p.x + p.y) * p.z);
}

// Mesh UVs give grain direction and scale in meters. Boxes derive the same
// convention from their longest axis. The 1000 m offset marks end grain.
fn box_grain(g: Geometry) -> vec2f {
    let s = g.size.xyz;
    let p = g.local.xyz * s;
    let n = abs(g.normal);
    if s.y >= max(s.x, s.z) {
        if n.y > 0.5 { return vec2f(1000.0 + p.x, p.z); }
        return vec2f(p.y, select(p.x, p.z, n.x > 0.5));
    }
    if s.x >= s.z {
        if n.x > 0.5 { return vec2f(1000.0 + p.z, p.y); }
        return vec2f(p.x, select(p.y, p.z, n.y > 0.5));
    }
    if n.z > 0.5 { return vec2f(1000.0 + p.x, p.y); }
    return vec2f(p.z, select(p.y, p.x, n.x > 0.5));
}

fn petal_drift(center: vec3f) -> vec3f {
    if camera.viewport.w > 0.5 { return vec3f(0); }
    let seed = noise(center.xz);
    let drop = max(0.0, center.y - 0.025);
    let speed = 0.62 + seed * 0.53;
    let period = drop / speed + 9.0 + 5.0 * seed;
    let age = fract(camera.eye.w / period) * period;
    let fall = min(age * speed, drop);
    let sway = sin(age * 2.1 + seed * 6.28) - sin(seed * 6.28);
    return vec3f(0.08 * sway + 0.12 * fall, -fall, age * 0.51);
}

@vertex fn vertex(g: Geometry) -> Varying {
    var v: Varying;
    let corner = g.local.xy * 2.0;
    v.kind = kind_of(g);
    v.color = g.color * g.tint;
    v.normal = g.normal;
    v.uv = g.uv;
    v.texture_axis = max(0.0, -g.center.w - 1.0);
    if v.kind == SKY {
        v.position = vec4f(corner, 1.0, 1.0);
        let p = camera.inverse_vp * vec4f(corner, 0.5, 1.0);
        v.world = p.xyz / p.w - camera.eye.xyz;
    } else if v.kind == UI || v.kind == GLYPH {
        let half_size = g.size.xy * 0.5;
        let local = corner * half_size;
        let pixel = g.center.xy + local;
        v.world = vec3f(local, 0.0);
        v.shape = vec3f(half_size, g.size.z);
        // Glyph quads occupy an integral number of physical pixels. Their
        // instance stores density in center.z and the atlas origin in size.zw.
        if v.kind == GLYPH { v.uv = g.size.zw + g.uv * g.size.xy * g.center.z; }
        v.position = vec4f(pixel / camera.viewport.xy * vec2f(2,-2) + vec2f(-1,1),0,1);
    } else {
        v.world = world_position(g);
        if v.kind == WOOD && g.center.w >= 0.0 { v.uv = box_grain(g); }
        if v.kind == PETAL { v.world += petal_drift(g.center.xyz); }
        v.position = camera.vp * vec4f(v.world, 1);
    }
    return v;
}

fn sky(ray: vec3f) -> vec3f {
    let horizon = vec3f(1.0, 0.88, 0.70);
    let zenith = vec3f(0.105, 0.47, 0.78);
    let d = length(ray - camera.sun.xyz);
    let blue = mix(horizon, zenith, smoothstep(-0.09, 0.51, ray.y));
    let glow = mix(blue, vec3f(1.0, 0.82, 0.58), exp(-d * 7.0));
    return mix(glow,vec3f(1.0,0.995,0.84),1.0 - smoothstep(0.065,0.069,d));
}

fn screen_uv(clip: vec2f) -> vec2f {
    return clip * vec2f(0.5, -0.5) + 0.5;
}

fn edge(clip: vec2f) -> f32 {
    return max(abs(clip.x), abs(clip.y));
}

fn visibility(p: vec3f, n: vec3f) -> f32 {
    let near = (camera.shadows[0] * vec4f(p + n * 0.014, 1)).xyz;
    let near_weight = select(1.0 - smoothstep(0.82, 0.99, edge(near.xy)), 0.0, camera.viewport.z > 0.5);
    var lit = 1.0;
    if near_weight < 1.0 {
        let far = (camera.shadows[1] * vec4f(p + n * 0.052, 1)).xyz;
        if edge(far.xy) < 1.0 {
            let tap = textureSampleCompareLevel(far_map, compare_depth, screen_uv(far.xy), far.z - 0.00007);
            lit = mix(tap, 1.0, smoothstep(0.86, 1.0, edge(far.xy)));
        }
    }
    if near_weight > 0.0 {
        let tap = textureSampleCompareLevel(near_map, compare_depth, screen_uv(near.xy), near.z - 0.00002);
        lit = mix(lit, tap, near_weight);
    }
    return lit;
}

// Reconstruct a neighboring opaque sample from a separate, finished depth
// image. At the screen boundary clamp the lookup to the nearest valid pixel.
fn surface_at(pixel: vec2f) -> vec3f {
    let dims = vec2f(textureDimensions(opaque));
    let ij = clamp(floor(pixel), vec2f(0), dims - 1.0);
    let d = textureLoad(opaque, vec2i(ij), 0);
    let xy = (ij + 0.5) / dims * vec2f(2,-2) + vec2f(-1,1);
    let q = camera.inverse_vp * vec4f(xy, d, 1.0);
    return q.xyz / q.w;
}

fn contact(in: Varying, n: vec3f, dist: f32) -> f32 {
    if dist > 35.0 { return 0.0; }
    let offsets = array<vec2f, 8>(vec2f(1,0), vec2f(-1,0), vec2f(0,1), vec2f(0,-1),
                                  vec2f(2,2), vec2f(-2,-2), vec2f(-2,2), vec2f(2,-2));
    let count = select(8u, 4u, camera.viewport.z > 0.5);
    let radius = clamp(0.07 * f32(textureDimensions(opaque).y) / dist, 1.0, 14.0);
    var occlusion = 0.0;
    for (var i = 0u; i < count; i++) {
        let delta = surface_at(in.position.xy + offsets[i] * radius) - in.world;
        let len = max(length(delta), 0.001);
        occlusion += max(0.0, (dot(n, delta) - 0.012) / len) * (1.0 - smoothstep(0.12, 0.65, len));
    }
    return min(0.47, occlusion / f32(count) * 1.35) * (1.0 - smoothstep(24.0, 35.0, dist));
}

fn timber(uv: vec2f, p: vec3f, dist: f32) -> f32 {
    let end_grain = uv.x > 900.0;
    let st = vec2f(select(uv.x, uv.x - 1000.0, end_grain), uv.y);
    let cell = floor(st * 32.0);
    let bend = 0.35 * sin(cell.x * 0.31 + st.y * 3.0) + 0.84 * sin(cell.x * 0.104);
    let line = select(cell.y * 1.43 + bend, length(cell - vec2f(1.3, -1.5)) * 1.8, end_grain);
    let grain = sin(line) * 0.089 + noise(cell) * 0.1 - 0.05;
    let wet = smoothstep(0.03, 0.62, p.y);
    return (1.0 + grain * (1.0 - smoothstep(5.0, 19.0, dist))) * mix(0.61, 1.0, wet);
}

fn rings(uv: vec2f, n: vec3f, ink: vec3f) -> vec3f {
    let navy = vec3f(0.026, 0.066, 0.098);
    let ivory = vec3f(1.0, 0.93, 0.72);
    let d = length(uv - 0.5);
    if abs(n.z) < 0.9 || d > 0.475 { return navy; }
    if d < 0.103 { return ink; }
    if d < 0.148 || (d > 0.205 && d < 0.304) || d > 0.39 { return ivory; }
    return navy;
}

fn local_light(p: vec3f, n: vec3f, kind: f32) -> vec3f {
    var lit = vec3f(0);
    for (var i = 0u; i < 4u; i++) {
        let lamp = camera.lights[i];
        let delta = lamp.xyz - p;
        let d = length(delta);
        if d >= lamp.w { continue; }
        var gate = 1.0;
        // Small lamps illuminate fittings, timber and the adjoining half
        // of the deck. Room lights can illuminate all opaque materials.
        if lamp.w <= 3.5 {
            if kind != WOOD && kind != BRASS && kind != STONE { continue; }
            gate = 1.0 - smoothstep(0.27, 0.55, abs(delta.z) / lamp.w);
        }
        let diffuse = max(0.0, dot(n, delta) / max(d, 0.001));
        let attenuation = 1.0 - smoothstep(0.0, lamp.w, d);
        lit += camera.colors[i].rgb * gate * attenuation * (0.34 + 0.66 * diffuse);
    }
    return lit;
}

// Screen-space reflection of the first nearby pier or bank. Only confirmed
// opaque surfaces darken the reflection; gaps and offscreen rays reflect sky.
fn pier(p: vec3f, ray: vec3f) -> f32 {
    let taps = select(7u, 3u, camera.viewport.z > 0.5);
    for (var i = 1u; i <= taps; i++) {
        let q = p + ray * (0.115 * f32(i * i));
        let clip = camera.vp * vec4f(q, 1.0);
        if clip.w <= 0.0 || edge(clip.xy / clip.w) >= 1.0 { break; }
        let pixel = screen_uv(clip.xy / clip.w) * vec2f(textureDimensions(opaque));
        let sample_pos = surface_at(pixel);
        if sample_pos.y > p.y && distance(sample_pos, q) < 0.18 + f32(i) * 0.08 {
            return 1.0 - f32(i) * 0.088;
        }
    }
    return 0.0;
}

fn water(in: Varying, dist: f32, sunlight: f32) -> vec3f {
    let p = in.world;
    let ray = normalize(p - camera.eye.xyz);
    let t = camera.eye.w;
    let drift = p.xz - vec2f(0.0, 0.51 * t);
    let phase = sin(drift.y * 13.0 + drift.x * 3.0) + sin(drift.y * 4.7 - drift.x * 2.1);
    let tile = floor(drift * vec2f(1.8, 10.0) + phase * 0.21);
    let ripple = noise(tile);
    let normal = normalize(vec3f((ripple - 0.5) * 0.063, 1.0, 0.018 * phase));
    let reflected = reflect(ray, normal);
    let blocker = pier(p, reflected);
    let reflection = mix(sky(reflected), vec3f(0.12,0.074,0.054), blocker);
    let below = surface_at(in.position.xy);
    let bank = 1.0 - smoothstep(0.02, 1.57, distance(p, below));
    let shallow = clamp(bank + blocker * 0.3, 0.0, 1.0);
    let tint = mix(in.color.rgb * vec3f(0.84, 0.81, 0.88), vec3f(0.24,0.69,0.51), shallow);
    let foam = smoothstep(0.91, 1.0, bank + ripple * 0.087);
    let fresnel = 0.105 + 0.52 * pow(1.0 - abs(ray.y), 5.0);
    var color = mix(tint * (0.62 + 0.38 * sunlight), reflection, fresnel);
    color += 0.14 * foam + smoothstep(0.963, 1.0, ripple) * 0.21 * sunlight;
    let glint = pow(max(0.0, dot(reflected, camera.sun.xyz)), 280.0);
    color += vec3f(1.0,0.81,0.56) * glint * sunlight;
    for (var i = 0u; i < 4u; i++) {
        let lamp = camera.lights[i];
        let delta = lamp.xyz - p;
        if lamp.w <= 0.0 || delta.y <= 0.0 || length(delta.xz) >= lamp.w { continue; }
        let align = max(0.0, dot(normalize(delta), reflected));
        let glow = pow(align, 46.0) * (0.21 + 0.79 * ripple);
        color += camera.colors[i].rgb * glow * (1.0 - blocker) * 0.37;
    }
    return color;
}

// Inverse of a proper cube rotation. Codes 0..2 retain the legacy axis mapping.
fn texture_coordinates(p: vec3f, code: f32) -> vec3f {
    if code == 1.0 { return p.yxz; }
    if code == 2.0 { return p.xzy; }
    if code < 3.0 { return p; }
    let index = u32(code) - 3u;
    var q = p;
    switch index / 4u {
        case 1u: { q = vec3f(p.x, -p.y, -p.z); }
        case 2u: { q = vec3f(-p.y, p.x, p.z); }
        case 3u: { q = vec3f(p.y, -p.x, p.z); }
        case 4u: { q = vec3f(p.x, p.z, -p.y); }
        case 5u: { q = vec3f(p.x, -p.z, p.y); }
        default: {}
    }
    switch index % 4u {
        case 1u: { return vec3f(-q.z, q.y, q.x); }
        case 2u: { return vec3f(-q.x, q.y, -q.z); }
        case 3u: { return vec3f(q.z, q.y, -q.x); }
        default: { return q; }
    }
}

@fragment fn fragment(in: Varying) -> @location(0) vec4f {
    if in.kind == SKY { return vec4f(sky(normalize(in.world)), 1); }
    if in.kind == GLYPH {
        let coverage = textureLoad(glyphs, vec2i(in.uv), 0).r * in.color.a;
        return vec4f(in.color.rgb * coverage, coverage);
    }
    if in.kind == UI {
        let d = max(abs(in.world.xy) - in.shape.xy + in.shape.z, vec2f(0));
        if length(d) > in.shape.z { discard; }
        return vec4f(in.color.rgb * in.color.a, in.color.a);
    }
    let p = in.world;
    let n = normalize(in.normal);
    let dist = distance(camera.eye.xyz, p);
    let textured = (camera.materials.x & (1u << u32(in.kind))) != 0u;
    var color = in.color.rgb;
    if textured {
        let texture_p = texture_coordinates(p, in.texture_axis);
        let texture_n = texture_coordinates(n, in.texture_axis);
        var uv = vec2f(texture_p.x, -texture_p.z);
        var face = 1;
        if abs(texture_n.y) > 0.5 {
            face = select(2, 0, texture_n.y > 0.0);
        } else if abs(texture_n.x) > 0.5 {
            uv = vec2f(texture_p.z, -texture_p.y);
        } else {
            uv = vec2f(texture_p.x, -texture_p.y);
        }
        color = textureSampleLevel(surface_tiles, surface_sampler, uv, i32(in.kind) * 3 + face, 0.0).rgb;
    }
    if in.kind == WATER {
        var surface = in;
        surface.color = vec4f(color, in.color.a);
        color = water(surface, dist, visibility(p, n));
    } else if in.kind != EMISSIVE {
        let diffuse = max(0.0, dot(n, camera.sun.xyz));
        let sun = diffuse * visibility(p, n);
        let ambient = vec3f(0.44, 0.51, 0.60) * (1.0 + 0.32 * n.y);
        let direct = sun * vec3f(1.31, 1.07, 0.79);
        let eye = normalize(camera.eye.xyz - p);
        let specular = max(0.0, dot(eye, reflect(-camera.sun.xyz, n)));
        if in.kind == WOOD && !textured {
            color *= timber(in.uv, p, dist);
        } else if in.kind == STONE && !textured {
            let fleck = noise(floor((p.xz + p.y * vec2f(0.46, 1.17)) * 12.0));
            color *= (0.91 + 0.18 * fleck) * mix(0.54, 1.0, smoothstep(0.0, 0.52, p.y));
        } else if in.kind == GRASS && !textured {
            let tuft = noise(floor(p.xz * 14.0));
            color *= select(0.78, 1.03, n.y > 0.5) * (0.93 + 0.14 * tuft);
        } else if in.kind == TARGET && !textured {
            color = rings(in.uv, n, color);
        }
        let occlusion = contact(in, n, dist);
        color *= (ambient + direct + local_light(p, n, in.kind)) * (1.0 - occlusion);
        if in.kind == BRASS {
            color += vec3f(0.99, 0.74, 0.27) * (0.12 + sun * pow(specular, 36.0));
        } else if in.kind == WOOD || in.kind == STONE {
            color += sun * 0.16 * pow(specular, 24.0) * (1.0 - smoothstep(0.1, 0.69, p.y));
        }
    }
    let haze = 1.0 - exp(-0.00022 * dist * dist);
    return vec4f(mix(color,vec3f(0.67,0.87,0.85),haze), 1);
}

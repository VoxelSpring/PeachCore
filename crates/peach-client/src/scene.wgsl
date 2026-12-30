struct View {
    vp: mat4x4f,
    inverse_vp: mat4x4f,
    eye: vec4f,
    viewport: vec4f, // logical width, height, manual sRGB encoding, unused
}
@group(0) @binding(0) var<uniform> camera: View;

struct Varying {
    @builtin(position) position: vec4f,
    @location(0) world: vec3f,
    @location(1) normal: vec3f,
    @location(2) color: vec4f,
    @location(3) @interpolate(flat) kind: f32,
    @location(4) shape: vec3f,
}

const corners = array<vec2f, 6>(vec2f(-1,-1), vec2f(1,-1), vec2f(-1,1),
                                 vec2f(-1,1), vec2f(1,-1), vec2f(1,1));
const normals = array<vec3f, 6>(vec3f(1,0,0), vec3f(-1,0,0), vec3f(0,1,0),
                                 vec3f(0,-1,0), vec3f(0,0,1), vec3f(0,0,-1));

@vertex fn vertex(@builtin(vertex_index) vid: u32,
                  @location(0) center: vec4f, @location(1) size: vec4f,
                  @location(2) color: vec4f) -> Varying {
    var out: Varying;
    let uv = corners[vid % 6u];
    out.kind = center.w;
    out.color = color;
    if center.w == 4.0 {
        out.position = vec4f(uv, 1.0, 1.0);
        let point = camera.inverse_vp * vec4f(uv, 0.5, 1.0);
        out.world = point.xyz / point.w - camera.eye.xyz;
    } else if center.w == 3.0 {
        let half_size = size.xy * 0.5;
        let local = uv * half_size;
        let pixel = center.xy + local;
        out.world = vec3f(local, 0.0);
        out.shape = vec3f(half_size, size.z);
        out.position = vec4f(pixel / camera.viewport.xy * vec2f(2,-2) + vec2f(-1,1),0,1);
    } else {
        let face = vid / 6u;
        let normal = normals[face];
        var offset = vec3f(uv, 0.0);
        if face < 2u { offset = vec3f(0.0, uv.y, uv.x); }
        else if face < 4u { offset = vec3f(uv.x, 0.0, uv.y); }
        out.world = center.xyz + (normal + offset) * size.xyz * 0.5;
        out.normal = normal;
        out.position = camera.vp * vec4f(out.world, 1);
    }
    return out;
}

fn sky(ray: vec3f) -> vec3f {
    let horizon = vec3f(1.0, 0.92, 0.71);
    let zenith = vec3f(0.13, 0.53, 0.82);
    let sun = normalize(vec3f(-0.33, 0.235, -1.0));
    let d = length(ray - sun);
    let blue = mix(horizon, zenith, smoothstep(-0.11, 0.47, ray.y));
    let glow = mix(blue, vec3f(1.0, 0.84, 0.57), exp(-d * 8.0));
    return mix(glow, vec3f(1.0, 0.995, 0.84), 1.0 - smoothstep(0.067, 0.069, d));
}

fn encode(color: vec3f) -> vec3f {
    if camera.viewport.z == 0.0 { return color; }
    return select(color * 12.92, 1.055 * pow(max(color,vec3f(0)),vec3f(1.0/2.4)) - 0.055, color > vec3f(0.0031308));
}

@fragment fn fragment(in: Varying) -> @location(0) vec4f {
    if in.kind == 4.0 { return vec4f(encode(sky(normalize(in.world))), 1); }
    if in.kind == 3.0 {
        let d = max(abs(in.world.xy) - in.shape.xy + in.shape.z, vec2f(0));
        if length(d) > in.shape.z { discard; }
        return vec4f(encode(in.color.rgb), in.color.a);
    }
    let p = in.world;
    let dist = distance(camera.eye.xyz, p);
    let light = max(0.0, dot(in.normal, normalize(vec3f(-0.52, 0.82, 0.34))));
    var color = in.color.rgb * (vec3f(0.46,0.53,0.63) + light * vec3f(0.82,0.72,0.54));
    if in.kind == 1.0 {
        let ray = normalize(p - camera.eye.xyz);
        let reflection = sky(reflect(ray, vec3f(0,1,0)));
        let tile = floor(p.xz * vec2f(1.15, 5.0));
        let wave = fract(sin(dot(tile, vec2f(41.41, 13.17))) * 3876.24);
        let ripple = select(0.0, 0.18, wave > 0.95);
        color = mix(in.color.rgb, reflection, 0.12 + 0.48*pow(1.0-abs(ray.y),5.0)) + ripple;
    } else if in.kind == 2.0 { color = in.color.rgb; }
    let haze = 1.0 - exp(-0.00022 * dist * dist);
    color = mix(color,vec3f(0.67,0.87,0.85),haze);
    return vec4f(encode(color), 1);
}

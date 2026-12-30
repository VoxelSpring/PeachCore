@group(0) @binding(0) var scene: texture_2d<f32>;

@vertex fn fullscreen(@builtin(vertex_index) id: u32) -> @builtin(position) vec4f {
    let corners = array<vec2f, 3>(vec2f(-1,-1), vec2f(3,-1), vec2f(-1,3));
    return vec4f(corners[id], 0, 1);
}

@fragment fn encode(@builtin(position) p: vec4f) -> @location(0) vec4f {
    let color = textureLoad(scene, vec2i(p.xy), 0).rgb;
    let srgb = select(color * 12.92, 1.055 * pow(color, vec3f(1.0/2.4)) - 0.055,
                      color > vec3f(0.0031308));
    return vec4f(srgb, 1);
}

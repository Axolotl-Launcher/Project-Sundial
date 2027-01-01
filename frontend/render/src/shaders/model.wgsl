// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

struct Uniforms {
    pose: array<mat4x4f, 32>,
    scale: vec4f,
}
@group(0) @binding(0) var<uniform> scene: Uniforms;
@group(0) @binding(1) var atlas: texture_2d<f32>;

struct Vertex {
    @builtin(position) position: vec4f,
    @location(0) @interpolate(perspective, sample) uv: vec2f,
    @location(1) @interpolate(flat) light: f32,
}

@vertex fn vertex(@builtin(vertex_index) index: u32, @location(0) origin: vec3f,
    @location(1) across: vec3f, @location(2) down: vec3f,
    @location(3) rect: vec4f, @location(4) joint: u32) -> Vertex {
    let corner = vec2f(f32(index & 1u), f32(index >> 1u));
    let transform = scene.pose[joint];
    let point = transform * vec4f(origin + across * corner.x + down * corner.y, 1.0);
    let normal = normalize((transform * vec4f(cross(across, down), 0.0)).xyz);
    let light = 0.69 + 0.37 * max(dot(normal, vec3f(-0.34, -0.55, 0.78)), 0.0);
    let clip = point.xyz * scene.scale.xyz + vec3f(0.0, 0.0, scene.scale.w);
    return Vertex(vec4f(clip, 1.0), rect.xy + corner * rect.zw, light);
}

@fragment fn fragment(input: Vertex) -> @location(0) vec4f {
    let color = textureLoad(atlas, vec2i(input.uv), 0);
    if color.a < 0.1 { discard; }
    return vec4f(color.rgb * input.light, 1.0);
}

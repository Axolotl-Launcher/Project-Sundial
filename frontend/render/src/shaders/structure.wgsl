// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

struct View {
    eye: vec4f,
    right: vec4f,
    up: vec4f,
    forward: vec4f,
}
@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var atlas: texture_2d<f32>;
struct Vertex {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
    @location(1) @interpolate(flat) tint: vec4f,
    @location(2) @interpolate(flat) bounds: vec4f,
    @location(3) @interpolate(flat) portal: u32,
}
@vertex fn vertex(@builtin(vertex_index) index: u32, @location(0) origin: vec3f,
    @location(1) across: vec3f, @location(2) down: vec3f,
    @location(3) rect: vec4f, @location(4) tint: vec4f, @location(5) warp: f32,
    @location(6) portal: u32) -> Vertex {
    let corner = vec2f(f32(index & 1u), f32(index >> 1u));
    let p = origin + across * corner.x + down * corner.y + vec3f(0.0, warp * corner.x * corner.y, 0.0) - view.eye.xyz;
    let z = dot(p, view.forward.xyz);
    let w = select(z, view.eye.w, view.eye.w > 0.0);
    let depth = select(z - 0.02, z * view.forward.w, view.eye.w > 0.0);
    let pos = vec4f(dot(p, view.right.xyz) * view.right.w, dot(p, view.up.xyz) * view.up.w, depth, w);
    let end = rect.xy + rect.zw;
    let bounds = vec4f(min(rect.xy, end), max(rect.xy, end));
    return Vertex(pos, rect.xy + corner * rect.zw, tint, bounds, portal);
}
fn portal_color(input: Vertex) -> vec4f {
    let extent = input.bounds.zw - input.bounds.xy;
    var point = input.position.xy / extent + view.forward.xy * 0.25;
    var color = vec3f(0.012, 0.022, 0.055);
    for (var i = 0u; i < 5u; i++) {
        let texel = input.bounds.xy + fract(point) * extent;
        let star = textureLoad(atlas, vec2i(texel), 0).r;
        let layer = f32(i) * 0.25;
        color += star * mix(vec3f(0.19, 0.88, 0.78), vec3f(0.25, 0.19, 0.52), layer);
        point = vec2f(point.x - point.y, point.x + point.y) * 0.81 + vec2f(0.37, 0.21);
    }
    return vec4f(color * input.tint.rgb + (1.0 - input.tint.r) * vec3f(0.03, 0.32, 0.46), 1.0);
}
@fragment fn fragment(input: Vertex) -> @location(0) vec4f {
    if input.portal != 0u { return portal_color(input); }
    if input.bounds.z < 0.0 { return input.tint; }
    let first = floor(input.bounds.xy);
    let last = max(first, ceil(input.bounds.zw) - 1.0);
    let color = textureLoad(atlas, vec2i(clamp(input.uv, first, last)), 0);
    if color.a < 0.1 { discard; }
    return vec4f(color.rgb, 1.0) * input.tint;
}

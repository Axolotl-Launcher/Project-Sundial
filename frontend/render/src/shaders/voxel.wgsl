// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

struct Camera {
    origin: vec4i,
    offset: vec4f,
    right: vec4f,
    up: vec4f,
    forward: vec4f,
    background: vec4f,
    fog: vec4f,
}
@group(0) @binding(0) var<uniform> camera: Camera;
@group(0) @binding(1) var atlas: texture_2d<f32>;

const X = vec3f(1,0,0);
const Y = vec3f(0,1,0);
const Z = vec3f(0,0,1);
const ACROSS = array(Z, -Z, X, X, -X, X);
const UP = array(Y, Y, Z, -Z, Y, Y);
const SHADE = array(0.6, 0.6, 0.5, 1.0, 0.8, 0.8);

struct Vertex {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
    @location(1) @interpolate(flat) material: vec3f,
}

@vertex fn vertex(@builtin(vertex_index) index: u32, @location(0) block: vec3i,
    @location(1) face: vec4u, @location(2) extent: vec2u) -> Vertex {
    if (face.z & u32(camera.origin.w)) == 0u {
        return Vertex(vec4f(0,0,-1,1), vec2f(0), vec3f(0));
    }
    let across = ACROSS[face.x] * f32(extent.x);
    let up = UP[face.x] * f32(extent.y);
    let normal = cross(ACROSS[face.x], UP[face.x]);
    let corner = vec2f(f32(index & 1u), f32(index >> 1u));
    let offset = max(normal,vec3f(0)) + max(-across,vec3f(0)) + max(up,vec3f(0));
    let relative = vec3f(block - camera.origin.xyz) - camera.offset.xyz;
    let point = relative + offset + across * corner.x - up * corner.y;
    let z = dot(point,camera.forward.xyz);
    let x = dot(point,camera.right.xyz) * camera.right.w;
    let y = dot(point,camera.up.xyz) * camera.up.w;
    let material = vec3f(f32(face.y), SHADE[face.x], f32(face.w)/255.0);
    return Vertex(vec4f(x,y,z-camera.forward.w,z),corner * vec2f(extent),material);
}

@fragment fn fragment(input: Vertex) -> @location(0) vec4f {
    let width = f32(textureDimensions(atlas).x);
    let uv = (fract(input.uv) + vec2f(0,input.material.x)) * width;
    let texel = textureLoad(atlas,vec2i(uv),0).rgb * input.material.y;
    // Fragment position.w is reciprocal clip w, so recover linear view depth.
    let depth = 1.0 / input.position.w;
    let fog = clamp((depth - camera.fog.x) / camera.fog.y,0.0,1.0);
    return vec4f(mix(texel,camera.background.rgb,fog),input.material.z);
}

// SPDX-License-Identifier: AGPL-3.0-or-later
// Composites the offscreen 3D image (premultiplied, gamma space) into egui's frame.

@group(0) @binding(0) var image: texture_2d<f32>;
@group(0) @binding(1) var image_sampler: sampler;

struct BlitOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_blit(@builtin(vertex_index) i: u32) -> BlitOut {
    // Triangle strip covering the viewport.
    let x = f32(i & 1u);
    let y = f32((i >> 1u) & 1u);
    var out: BlitOut;
    out.clip = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    out.uv = vec2<f32>(x, y);
    return out;
}

@fragment
fn fs_blit_gamma(v: BlitOut) -> @location(0) vec4<f32> {
    return textureSample(image, image_sampler, v.uv);
}

fn to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        return c / 12.92;
    }
    return pow((c + 0.055) / 1.055, 2.4);
}

@fragment
fn fs_blit_linear(v: BlitOut) -> @location(0) vec4<f32> {
    let c = textureSample(image, image_sampler, v.uv);
    if c.a <= 0.0 {
        return vec4<f32>(0.0);
    }
    let rgb = c.rgb / c.a;
    return vec4<f32>(to_linear(rgb.r) * c.a, to_linear(rgb.g) * c.a, to_linear(rgb.b) * c.a, c.a);
}

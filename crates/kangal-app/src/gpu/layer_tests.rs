// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two faces that coincide but are divided into other triangles, read back
//! from the GPU: the one of the lower layer is seen, without spots of the
//! other (`kangal_core::face_layers`).

use super::dark_tests::{view, SIZE};
use super::resize_tests::{draw, picture, state};
use super::*;

/// The wall of a cylinder of radius 12 about the z axis, 30 high, in `n`
/// flat pieces, lit as the round wall it stands for.
fn wall(n: usize, color: [f32; 4], layer: f32) -> Vec<MeshVertex> {
    let corner = |k: usize, z: f32| {
        let (y, x) = (std::f32::consts::TAU * k as f32 / n as f32).sin_cos();
        MeshVertex {
            position: [12.0 * x, 12.0 * y, z],
            normal: [x, y, 0.0],
            color,
            layer,
        }
    };
    (0..n)
        .flat_map(|k| {
            let (a, b) = (corner(k, -15.0), corner(k + 1, -15.0));
            let (c, d) = (corner(k + 1, 15.0), corner(k, 15.0));
            [a, b, c, a, c, d]
        })
        .collect()
}

/// The pixels off the outline that show the red wall of `layer`, with a blue
/// one of layer 0 in the same place.
fn red_pixels(rs: &egui_wgpu::RenderState, layer: f32) -> usize {
    let [w, h] = SIZE.map(|v| v as usize);
    let mut faces = wall(61, [0.0, 0.0, 1.0, 1.0], 0.0);
    faces.extend(wall(84, [1.0, 0.0, 0.0, 1.0], layer));
    let faces = Arc::new(faces);
    let mut count = 0;
    for tilt in [0.6, 1.1, 1.5] {
        let frame = Frame {
            uniforms: view(tilt, 0.11),
            layers: Layers {
                faces: true,
                ..Layers::default()
            },
            size: SIZE,
            faces: faces.clone(),
            ..Frame::default()
        };
        draw(rs, Arc::new(frame));
        let seen = picture(rs, SIZE);
        assert!(seen.iter().filter(|p| p[3] == 255).count() > 10_000);
        for y in 3..h - 3 {
            for x in 3..w - 3 {
                let i = y * w + x;
                let inside = [i - 3, i + 3, i - 3 * w, i + 3 * w];
                if seen[i][0] > 0 && inside.iter().all(|&k| seen[k][3] == 255) {
                    count += 1;
                }
            }
        }
    }
    count
}

#[test]
fn of_two_faces_in_one_place_the_lower_layer_is_seen() {
    let rs = state();
    init(&rs, &Health::default()).expect("the GPU objects");
    let without = red_pixels(&rs, 0.0);
    assert!(without > 0, "in one layer both are seen: {without}");
    assert_eq!(red_pixels(&rs, 1.0), 0);
}

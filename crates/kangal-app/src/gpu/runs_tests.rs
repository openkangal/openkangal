// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pictures of a scene of which only some stretches are drawn, read back
//! from the GPU.

use super::resize_tests::{draw, picture, state};
use super::*;
use glam::Mat4;

const SIZE: [u32; 2] = [256, 256];

/// `count` squares in rows over the whole view, `steps` by `steps` pieces
/// each, facing the viewer.
fn squares(count: usize, steps: usize) -> Arc<Vec<MeshVertex>> {
    let row = (count as f64).sqrt().ceil() as usize;
    let side = 2.0 / row as f32;
    let small = 0.8 * side / steps as f32;
    let mut out = Vec::with_capacity(count * steps * steps * 6);
    for i in 0..count {
        let left = -1.0 + (i % row) as f32 * side;
        let low = -1.0 + (i / row) as f32 * side;
        for k in 0..steps * steps {
            let x = left + (k % steps) as f32 * small;
            let y = low + (k / steps) as f32 * small;
            let corner = |dx: f32, dy: f32| MeshVertex {
                position: [x + dx * small, y + dy * small, 0.5],
                normal: [0.0, 0.0, 1.0],
                color: [1.0, 0.5, 0.0, 1.0],
                layer: 0.0,
            };
            let [a, b, c, d] = [(0., 0.), (1., 0.), (1., 1.), (0., 1.)].map(|(x, y)| corner(x, y));
            out.extend([a, b, c, a, c, d]);
        }
    }
    Arc::new(out)
}

fn frame(faces: &Arc<Vec<MeshVertex>>, runs: Option<Runs>) -> Arc<Frame> {
    Arc::new(Frame {
        uniforms: Uniforms {
            view_proj: Mat4::IDENTITY.to_cols_array_2d(),
            view_rot: Mat4::IDENTITY.to_cols_array_2d(),
            light: [0.0, 0.0, 1.0, 0.0],
            ..Uniforms::default()
        },
        layers: Layers {
            faces: true,
            ..Layers::default()
        },
        size: SIZE,
        faces: faces.clone(),
        runs,
        ..Frame::default()
    })
}

/// How much of each quarter of the picture is covered, in pixels.
fn covered(rs: &egui_wgpu::RenderState) -> [usize; 4] {
    let mut out = [0; 4];
    let [w, h] = SIZE.map(|v| v as usize);
    for (i, p) in picture(rs, SIZE).iter().enumerate() {
        let (x, y) = (i % w, i / w);
        out[usize::from(x >= w / 2) + 2 * usize::from(y >= h / 2)] += usize::from(p[3] == 255);
    }
    out
}

#[test]
fn only_the_stretches_are_drawn_and_at_rest_all() {
    let rs = state();
    init(&rs, &Health::default()).expect("the GPU objects");
    let four = squares(4, 1);
    draw(&rs, frame(&four, None));
    let whole = covered(&rs);
    assert!(whole.iter().all(|n| *n > 9_000), "{whole:?}");
    // Without the first one, which stands at the lower left.
    let faces = std::iter::once(6..24).collect();
    let runs = Runs {
        faces,
        ..Runs::default()
    };
    draw(&rs, frame(&four, Some(runs)));
    assert_eq!(covered(&rs), [whole[0], whole[1], 0, whole[3]]);
    draw(&rs, frame(&four, None));
    assert_eq!(covered(&rs), whole);
}

/// Prints the time of a picture of 2000 parts of 800 triangles, whole and
/// without the nine of ten that are small. Run with
/// `cargo test -p kangal-app --release --features snapshots -- --ignored --nocapture two_thousand`.
#[test]
#[ignore = "benchmark; run explicitly"]
fn two_thousand_parts_whole_and_without_the_small_ones() {
    let rs = state();
    init(&rs, &Health::default()).expect("the GPU objects");
    let all = squares(2000, 20);
    let one = all.len() / 2000;
    let large = (0..200).map(|i| 10 * i * one..(10 * i + 1) * one);
    let runs = Runs {
        faces: large.collect(),
        ..Runs::default()
    };
    for (name, runs) in [("whole", None), ("without the small", Some(runs))] {
        // The first picture uploads the buffers.
        draw(&rs, frame(&all, runs.clone()));
        picture(&rs, SIZE);
        let t = std::time::Instant::now();
        for _ in 0..50 {
            draw(&rs, frame(&all, runs.clone()));
            picture(&rs, SIZE);
        }
        println!("{name}: {:.2} ms", t.elapsed().as_secs_f64() * 20.0);
    }
}

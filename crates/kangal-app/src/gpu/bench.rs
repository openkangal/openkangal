// SPDX-License-Identifier: AGPL-3.0-or-later
//! Steady-state cost of drawing the scene while orbiting: our scene pass alone,
//! with buffers already on the GPU and only the camera changing, waiting for the
//! GPU to finish every frame. Run with
//! `cargo test -p kangal-app --release --features snapshots -- --ignored --nocapture scene_pass`.

use super::*;
use eframe::egui_wgpu::{CallbackTrait as _, ScreenDescriptor};
use glam::{Mat4, Vec3};
use kangal_core::session::Session;
use kangal_core::sketch::SketchEntity;
use kangal_core::DVec2;
use std::time::Instant;

fn model() -> kangal_core::kernel::geom::Mesh {
    let mut s = Session::new();
    s.run("sketch");
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let sketch = s.cx.active_sketch.unwrap();
    let sk = s.cx.doc.sketch_mut(sketch).unwrap();
    for i in 0..28 {
        for j in 0..29 {
            sk.add(SketchEntity::Circle {
                center: DVec2::new(i as f64 * 12.0, j as f64 * 12.0),
                radius: 5.0,
            });
        }
    }
    s.run("exit_sketch");
    s.run("pad");
    s.ok();
    s.cx.build.shapes[0].mesh.clone()
}

#[test]
#[ignore = "benchmark; run explicitly"]
fn scene_pass_benchmark() {
    let mesh = model();
    let faces: Vec<MeshVertex> = mesh
        .tris
        .iter()
        .flat_map(|t| {
            t.p.map(|p| MeshVertex {
                position: p.as_vec3().to_array(),
                normal: t.normal.as_vec3().to_array(),
                color: [0.6, 0.67, 0.84, 1.0],
                layer: 0.0,
            })
        })
        .collect();
    let edges: Vec<LineVertex> = mesh
        .edges
        .iter()
        .flat_map(|e| {
            e.map(|p| LineVertex {
                position: p.as_vec3().to_array(),
                color: [0.08, 0.09, 0.13, 1.0],
            })
        })
        .collect();
    let (faces, edges, preview) = (Arc::new(faces), Arc::new(edges), Arc::new(Vec::new()));

    // A real GPU: integrated by default (the exit criterion), or the kind
    // named by KANGAL_GPU_BENCH=discrete / cpu.
    let wanted = match std::env::var("KANGAL_GPU_BENCH").ok().as_deref() {
        Some("discrete") => wgpu::DeviceType::DiscreteGpu,
        Some("cpu") => wgpu::DeviceType::Cpu,
        _ => wgpu::DeviceType::IntegratedGpu,
    };
    let mut setup = egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    setup.native_adapter_selector = Some(Arc::new(move |adapters, _surface| {
        adapters
            .iter()
            .find(|a| a.get_info().device_type == wanted)
            .cloned()
            .ok_or_else(|| format!("no {wanted:?} adapter"))
    }));
    let rs = egui_kittest::wgpu::create_render_state(
        egui_wgpu::WgpuSetup::CreateNew(setup),
        egui_wgpu::RendererOptions::default(),
    );
    init(&rs, &Health::default()).expect("the GPU objects");
    let info = rs.adapter.get_info();
    let size = [1920u32, 1080u32];
    let screen = ScreenDescriptor {
        size_in_pixels: size,
        pixels_per_point: 1.0,
    };
    let centre = Vec3::new(168.0, 174.0, 10.0);
    let frame_at = |k: usize| {
        let rot = Mat4::from_rotation_x(-0.9) * Mat4::from_rotation_z(k as f32 * 0.02);
        let view = rot * Mat4::from_translation(-centre);
        let s = 2.0 / 420.0;
        let proj = Mat4::from_cols(
            glam::Vec4::new(s * 1080.0 / 1920.0, 0.0, 0.0, 0.0),
            glam::Vec4::new(0.0, s, 0.0, 0.0),
            glam::Vec4::new(0.0, 0.0, -0.5 / 400.0, 0.0),
            glam::Vec4::new(0.0, 0.0, 0.5, 1.0),
        );
        let light = Vec3::new(0.35, 0.5, 0.8).normalize();
        Frame {
            uniforms: Uniforms {
                view_proj: (proj * view).to_cols_array_2d(),
                view_rot: rot.to_cols_array_2d(),
                light: [light.x, light.y, light.z, 0.0],
                screen: [1920.0, 1080.0, 1.0, 1.0],
                ..Uniforms::default()
            },
            layers: Layers {
                faces: true,
                edges: true,
                ..Layers::default()
            },
            size,
            faces: faces.clone(),
            edges: edges.clone(),
            preview: preview.clone(),
            ..Frame::default()
        }
    };
    let run = |k: usize| {
        let callback = ViewCallback(Arc::new(frame_at(k)));
        let mut encoder = rs
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let mut renderer = rs.renderer.write();
        let extra = callback.prepare(
            &rs.device,
            &rs.queue,
            &screen,
            &mut encoder,
            &mut renderer.callback_resources,
        );
        rs.queue
            .submit(extra.into_iter().chain(std::iter::once(encoder.finish())));
        rs.device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: None,
            })
            .expect("poll");
    };
    run(0); // uploads the buffers
    let frames = 300;
    let t = Instant::now();
    for k in 1..=frames {
        run(k);
    }
    let ms = t.elapsed().as_secs_f64() / frames as f64 * 1000.0;
    println!(
        "scene pass benchmark: {} triangles at {}x{} with 4x MSAA on {} ({:?}): {ms:.2} ms per frame, {:.0} fps",
        mesh.tris.len(),
        size[0],
        size[1],
        info.name,
        info.device_type,
        1000.0 / ms
    );
}

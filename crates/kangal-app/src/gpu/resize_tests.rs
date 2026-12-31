// SPDX-License-Identifier: AGPL-3.0-or-later
//! The picture of the 3D view after its size changed, read back from a real
//! GPU: what passes the depth test must be there at every size.

use super::*;
use eframe::egui_wgpu::{CallbackTrait as _, ScreenDescriptor};
use glam::Mat4;

const ORANGE: [f32; 4] = [1.0, 0.5, 0.0, 1.0];

/// A face over the middle half of the view, whatever its size.
fn frame(size: [u32; 2], faces: &Arc<Vec<MeshVertex>>) -> Arc<Frame> {
    Arc::new(Frame {
        uniforms: Uniforms {
            view_proj: Mat4::IDENTITY.to_cols_array_2d(),
            view_rot: Mat4::IDENTITY.to_cols_array_2d(),
            light: [0.0, 0.0, 1.0, 0.0],
            ..Uniforms::default()
        },
        layers: Layers {
            faces: true,
            edges: true,
            ..Layers::default()
        },
        size,
        faces: faces.clone(),
        ..Frame::default()
    })
}

fn square() -> Arc<Vec<MeshVertex>> {
    let corner = |x: f32, y: f32| MeshVertex {
        position: [x, y, 0.5],
        normal: [0.0, 0.0, 1.0],
        color: ORANGE,
        layer: 0.0,
    };
    let (a, b) = (corner(-0.5, -0.5), corner(0.5, -0.5));
    let (c, d) = (corner(0.5, 0.5), corner(-0.5, 0.5));
    Arc::new(vec![a, b, c, a, c, d])
}

/// The adapter the application would take. Every target gets memory of its
/// own, which brings the fault out in most changes instead of one in 200.
pub(super) fn state() -> egui_wgpu::RenderState {
    state_with(None)
}

/// The same, with room for only `most` bytes in one buffer.
fn state_with(most: Option<u64>) -> egui_wgpu::RenderState {
    let mut setup = egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    let usual = setup.device_descriptor.clone();
    setup.device_descriptor = Arc::new(move |adapter| {
        let mut wanted = usual(adapter);
        wanted.memory_hints = wgpu::MemoryHints::Manual {
            suballocated_device_memory_block_size: 8 << 20..8 << 20,
        };
        if let Some(most) = most {
            wanted.required_limits.max_buffer_size = most;
        }
        wanted
    });
    let mut setup = egui_wgpu::WgpuSetup::CreateNew(setup);
    adapter::prefer_platform_interface(&mut setup);
    egui_kittest::wgpu::create_render_state(setup, egui_wgpu::RendererOptions::default())
}

/// Draws one frame without waiting for the GPU, as the window does.
pub(super) fn draw(rs: &egui_wgpu::RenderState, frame: Arc<Frame>) {
    let screen = ScreenDescriptor {
        size_in_pixels: frame.size,
        pixels_per_point: 1.0,
    };
    let mut encoder = rs.device.create_command_encoder(&Default::default());
    let mut renderer = rs.renderer.write();
    ViewCallback(frame).prepare(
        &rs.device,
        &rs.queue,
        &screen,
        &mut encoder,
        &mut renderer.callback_resources,
    );
    rs.queue.submit([encoder.finish()]);
}

/// The pixels of the picture, row by row.
pub(super) fn picture(rs: &egui_wgpu::RenderState, size: [u32; 2]) -> Vec<[u8; 4]> {
    let row = (size[0] * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = rs.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: (row * size[1]) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = rs.device.create_command_encoder(&Default::default());
    {
        let renderer = rs.renderer.read();
        let res: &Resources = renderer.callback_resources.get().expect("the GPU objects");
        let target = res.slots[0].target.as_ref().expect("a drawn target");
        encoder.copy_texture_to_buffer(
            target.resolve.texture().as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
        );
    }
    rs.queue.submit([encoder.finish()]);
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, |r| r.expect("mapped"));
    rs.device
        .poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        })
        .expect("poll");
    let bytes = buffer.slice(..).get_mapped_range().expect("the picture");
    // Without what fills each row up to the length the copy asks for.
    (bytes.chunks(row as usize))
        .flat_map(|r| r[..size[0] as usize * 4].chunks(4))
        .map(|p| [p[0], p[1], p[2], p[3]])
        .collect()
}

/// Share of the picture that is drawn on.
fn covered(rs: &egui_wgpu::RenderState, size: [u32; 2]) -> f64 {
    let drawn = picture(rs, size).iter().filter(|p| p[3] > 0).count();
    drawn as f64 / (size[0] * size[1]) as f64
}

/// A mesh larger than one buffer of the device is drawn whole; it once
/// closed the program.
#[test]
fn a_mesh_larger_than_a_buffer_is_drawn() {
    let most = 1 << 20;
    let rs = state_with(Some(most));
    init(&rs, &Health::default()).expect("the GPU objects");
    let square = square();
    let point = MeshVertex {
        position: [0.0; 3],
        ..square[0]
    };
    // Triangles without an area, and the visible ones at the very end.
    let mut faces = vec![point; 90_000];
    faces.extend(square.iter());
    assert!(std::mem::size_of_val(&faces[..]) as u64 > 2 * most);
    let size = [400, 300];
    draw(&rs, frame(size, &Arc::new(faces)));
    let share = covered(&rs, size);
    assert!((share - 0.25).abs() < 0.01, "{share}");
}

/// What the card refuses (here a target larger than it can make) leaves the
/// frame empty and is told, so that the painter takes over; the window stays,
/// and the next frame that fits is drawn.
#[test]
fn a_frame_the_card_has_no_room_for_is_told() {
    let rs = state();
    let health = Health::default();
    init(&rs, &health).expect("the GPU objects");
    let most = rs.device.limits().max_texture_dimension_2d;
    let set = |max: u32| {
        let mut renderer = rs.renderer.write();
        let res: &mut Resources = renderer.callback_resources.get_mut().expect("objects");
        res.max_size = max;
        res.slots.len()
    };
    set(u32::MAX);
    let faces = square();
    draw(&rs, frame([most + 8, 8], &faces));
    assert_eq!(health.take_failure(), Some("note_gpu_error"));
    assert_eq!(set(most), 0, "what was refused is still there");
    let size = [400, 300];
    draw(&rs, frame(size, &faces));
    assert!((covered(&rs, size) - 0.25).abs() < 0.01);
    assert_eq!(health.take_failure(), None);
}

/// Lines come anew in every frame; their buffer stays while they fit.
#[test]
fn the_buffer_of_the_lines_stays_while_they_fit() {
    let rs = state();
    init(&rs, &Health::default()).expect("the GPU objects");
    let one = LineVertex {
        position: [0.0, 0.0, 0.5],
        color: ORANGE,
    };
    let room_for = |count: usize| {
        let mut f = Arc::into_inner(frame([64, 64], &Arc::default())).expect("one owner");
        f.lines = vec![one; count];
        draw(&rs, Arc::new(f));
        let renderer = rs.renderer.read();
        let res: &Resources = renderer.callback_resources.get().expect("objects");
        let room = res.slots[0].lines.as_ref().map(|b| b.size());
        room.expect("a buffer") / std::mem::size_of::<LineVertex>() as u64
    };
    assert_eq!(
        [100, 150, 2, 200, 300].map(room_for),
        [150, 150, 150, 300, 300]
    );
}

/// A section takes the same part of a preview away as of the model, of a
/// body preview and of a tool's.
#[test]
fn a_section_cuts_the_preview() {
    let rs = state();
    init(&rs, &Health::default()).expect("the GPU objects");
    let size = [400, 300];
    for through in [false, true] {
        for caps in [false, true] {
            for (cut, share) in [(false, 0.25), (true, 0.125)] {
                let mut f = Arc::into_inner(frame(size, &Arc::default())).expect("one owner");
                f.preview = square();
                f.preview_through = through;
                f.layers.cut = cut;
                f.layers.caps = caps;
                if cut {
                    f.uniforms.cuts[0] = [1.0, 0.0, 0.0, 0.0];
                    f.uniforms.cut = [1.0, 0.0, 0.0, 0.0];
                }
                draw(&rs, Arc::new(f));
                let seen = covered(&rs, size);
                assert!(
                    (seen - share).abs() < 0.01,
                    "through {through}, caps {caps}, cut {cut}: {seen}"
                );
            }
        }
    }
}

/// The window changes size again and again while frames are under way.
/// `WGPU_BACKEND=vulkan` tries another interface than the application's.
#[test]
#[ignore = "needs a real GPU; run explicitly"]
fn the_picture_survives_size_changes() {
    let rs = state();
    init(&rs, &Health::default()).expect("the GPU objects");
    let info = rs.adapter.get_info();
    println!("on {} {:?} {}", info.name, info.backend, info.driver_info);
    let faces = square();
    for (part, seconds) in [(1, 20), (4, 10)] {
        let (mut checked, mut lost) = (0u32, 0u32);
        let end = std::time::Instant::now() + std::time::Duration::from_secs(seconds);
        while std::time::Instant::now() < end {
            checked += 1;
            let k = checked;
            let sizes = [
                [1910, 1130],
                [1884, 1100 + k % 50],
                [1500 + k % 97, 900],
                [1384 + k % 3, 860 + k % 2],
            ]
            .map(|s| s.map(|v| v / part));
            for (i, size) in sizes.into_iter().enumerate() {
                for _ in 0..1 + (k as usize + i) % 3 {
                    draw(&rs, frame(size, &faces));
                }
            }
            if (covered(&rs, sizes[3]) - 0.25).abs() > 0.01 {
                lost += 1;
            }
        }
        println!("on sizes / {part}: {checked} size changes checked, {lost} lost");
        assert_eq!(lost, 0, "pictures lost at sizes / {part}");
    }
}

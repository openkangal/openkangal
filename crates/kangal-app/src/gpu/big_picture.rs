// SPDX-License-Identifier: AGPL-3.0-or-later
//! A frame of the 3D view drawn once more as large as wanted, in tiles the
//! device can hold, and read back (docs/design/small-helps.md, "Pictures of
//! any size").

use super::*;
use eframe::egui_wgpu::{CallbackTrait as _, ScreenDescriptor};
use glam::{Mat4, Vec4};

/// The target the tiles are drawn into: one no view of the window uses.
const SLOT: usize = 15;
/// The longest side of a tile.
const TILE: u32 = 2048;

/// The scale and the shift that make the stretch from `from` to `to` of a side
/// `whole` long fill -1 to 1, where the whole side did so before.
fn stretch(whole: u32, from: u32, to: u32) -> [f64; 2] {
    let (whole, from, to) = (f64::from(whole), f64::from(from), f64::from(to));
    let scale = whole / (to - from);
    [scale, (1.0 - (from + to) / whole) * scale]
}

/// The stretches of a side of `whole` pixels.
fn tiles(whole: u32, longest: u32) -> Vec<[u32; 2]> {
    (0..whole.div_ceil(longest))
        .map(|k| [k * longest, ((k + 1) * longest).min(whole)])
        .collect()
}

/// `frame` as one tile of a picture of `size` pixels. The height of what is
/// seen stays; lines and points keep their share of the height.
fn tile_of(frame: &Frame, size: [u32; 2], x: [u32; 2], y: [u32; 2]) -> Frame {
    let mut uniforms = frame.uniforms;
    let [width, height] = frame.size.map(f64::from);
    let shape = (width / height) / (f64::from(size[0]) / f64::from(size[1]));
    let [sx, tx] = stretch(size[0], x[0], x[1]);
    // Pixels run down, the picture's own direction up.
    let [sy, ty] = stretch(size[1], y[0], y[1]);
    let place = Mat4::from_cols(
        Vec4::new((shape * sx) as f32, 0.0, 0.0, 0.0),
        Vec4::new(0.0, sy as f32, 0.0, 0.0),
        Vec4::new(0.0, 0.0, 1.0, 0.0),
        Vec4::new(tx as f32, -ty as f32, 0.0, 1.0),
    );
    let seen = Mat4::from_cols_array_2d(&uniforms.view_proj);
    uniforms.view_proj = (place * seen).to_cols_array_2d();
    let thicker = f64::from(size[1]) / height;
    let part = [x[1] - x[0], y[1] - y[0]];
    let [_, _, line, point] = uniforms.screen;
    uniforms.screen = [
        part[0] as f32,
        part[1] as f32,
        (f64::from(line) * thicker) as f32,
        (f64::from(point) * thicker) as f32,
    ];
    // Fading goes to the ground behind this tile.
    let [top, bottom] = [uniforms.fog_top, uniforms.fog_bottom];
    let ground = |at: u32| {
        let t = at as f32 / size[1] as f32;
        std::array::from_fn(|k| top[k] + (bottom[k] - top[k]) * t)
    };
    (uniforms.fog_top, uniforms.fog_bottom) = (ground(y[0]), ground(y[1]));
    Frame {
        slot: SLOT,
        rough: frame.rough,
        uniforms,
        layers: frame.layers,
        size: part,
        faces: frame.faces.clone(),
        sheets: frame.sheets.clone(),
        clear: frame.clear.clone(),
        edges: frame.edges.clone(),
        curves: frame.curves.clone(),
        preview: frame.preview.clone(),
        preview_edges: frame.preview_edges.clone(),
        preview_through: frame.preview_through,
        points: frame.points.clone(),
        outline: frame.outline.clone(),
        fills: frame.fills.clone(),
        contours: frame.contours.clone(),
        lines: frame.lines.clone(),
        // A saved picture has everything, also one asked for in a turn.
        runs: None,
    }
}

/// Draws `frame` into its target.
fn draw(rs: &egui_wgpu::RenderState, frame: Frame) {
    let screen = ScreenDescriptor {
        size_in_pixels: frame.size,
        pixels_per_point: 1.0,
    };
    let mut encoder = rs.device.create_command_encoder(&Default::default());
    let mut renderer = rs.renderer.write();
    ViewCallback(Arc::new(frame)).prepare(
        &rs.device,
        &rs.queue,
        &screen,
        &mut encoder,
        &mut renderer.callback_resources,
    );
    rs.queue.submit([encoder.finish()]);
}

/// The pixels of the target, row after row, premultiplied.
fn read(rs: &egui_wgpu::RenderState, size: [u32; 2]) -> Option<Vec<u8>> {
    let row = (size[0] * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = rs.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("kangal_picture"),
        size: u64::from(row) * u64::from(size[1]),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = rs.device.create_command_encoder(&Default::default());
    {
        let renderer = rs.renderer.read();
        let res: &Resources = renderer.callback_resources.get()?;
        let target = res.slots.get(SLOT)?.target.as_ref()?;
        if target.size != size {
            return None;
        }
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
    let (send, receive) = std::sync::mpsc::channel();
    buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
        let _ = send.send(r.is_ok());
    });
    let wait = wgpu::PollType::Wait {
        submission_index: None,
        timeout: None,
    };
    rs.device.poll(wait).ok()?;
    if !receive.try_recv().ok()? {
        return None;
    }
    let bytes = buffer.slice(..).get_mapped_range().ok()?;
    let line = size[0] as usize * 4;
    let rows = bytes.chunks(row as usize).flat_map(|r| &r[..line]);
    Some(rows.copied().collect())
}

/// `frame` as a picture of `size` pixels, red, green, blue and alpha, not
/// premultiplied. `ground`: the colours behind it, top and bottom; `None`
/// leaves it clear. `None` when the device could not do it.
pub fn picture(
    rs: &egui_wgpu::RenderState,
    frame: &Frame,
    size: [u32; 2],
    ground: Option<[[u8; 3]; 2]>,
) -> Option<Vec<u8>> {
    if frame.size.contains(&0) || size.contains(&0) {
        return None;
    }
    let longest = TILE.min(rs.device.limits().max_texture_dimension_2d);
    let wide = size[0] as usize * 4;
    let mut out = vec![0; wide * size[1] as usize];
    for y in tiles(size[1], longest) {
        for x in tiles(size[0], longest) {
            let part = tile_of(frame, size, x, y);
            let of = part.size;
            draw(rs, part);
            let got = read(rs, of)?;
            for (k, row) in got.chunks(of[0] as usize * 4).enumerate() {
                let at = (y[0] as usize + k) * wide + x[0] as usize * 4;
                out[at..at + row.len()].copy_from_slice(row);
            }
        }
    }
    // The target is as large as a tile: not kept.
    let mut renderer = rs.renderer.write();
    if let Some(res) = renderer.callback_resources.get_mut::<Resources>() {
        if let Some(slot) = res.slots.get_mut(SLOT) {
            slot.target = None;
        }
    }
    drop(renderer);
    for (k, row) in out.chunks_mut(wide).enumerate() {
        let t = k as f32 / size[1] as f32;
        let behind = ground.map(|[top, bottom]| {
            std::array::from_fn(|c| f32::from(top[c]) * (1.0 - t) + f32::from(bottom[c]) * t)
        });
        for p in row.chunks_mut(4) {
            laid_on(p, behind);
        }
    }
    Some(out)
}

/// A premultiplied pixel over the ground, or as a colour with its alpha.
fn laid_on(p: &mut [u8], ground: Option<[f32; 3]>) {
    let alpha = f32::from(p[3]) / 255.0;
    for c in 0..3 {
        let own = f32::from(p[c]);
        let v = match ground {
            Some(behind) => own + behind[c] * (1.0 - alpha),
            None if alpha > 0.0 => own / alpha,
            None => 0.0,
        };
        p[c] = v.round().clamp(0.0, 255.0) as u8;
    }
    if ground.is_some() {
        p[3] = 255;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tile_fills_the_target() {
        for (from, to, scale, shift) in [
            (0, 2048, 1.953125, 0.953125),
            (2048, 4000, 2.049_180_328, -1.049_180_328),
        ] {
            let [s, t] = stretch(4000, from, to);
            assert!((s - scale).abs() < 1e-9 && (t - shift).abs() < 1e-9);
            let at = |x: u32| s * (2.0 * f64::from(x) / 4000.0 - 1.0) + t;
            assert!((at(from) + 1.0).abs() < 1e-9 && (at(to) - 1.0).abs() < 1e-9);
        }
        assert_eq!(tiles(4000, 2048), [[0, 2048], [2048, 4000]]);
    }

    /// Red 0.8, green 0.4, blue 0.2 that lets three quarters through.
    #[test]
    fn a_clear_ground_gives_the_colour_back() {
        let mut p = [51, 26, 13, 64];
        laid_on(&mut p, None);
        for (got, want) in p.iter().zip([204, 102, 51, 64]) {
            assert!((i32::from(*got) - want).abs() <= 2, "{p:?}");
        }
        let mut p = [51, 26, 13, 64];
        laid_on(&mut p, Some([255.0; 3]));
        assert_eq!(p[3], 255);
        assert!((i32::from(p[0]) - 242).abs() <= 1);
    }
}

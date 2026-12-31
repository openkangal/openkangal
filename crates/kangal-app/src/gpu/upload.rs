// SPDX-License-Identifier: AGPL-3.0-or-later
//! Buffers of the 3D view and what happens when the graphics card has no room
//! for them (docs/design/renderer.md, "When the GPU fails").

use super::*;

/// A buffer of vertices with `data` in it.
///
/// Decision: it is not mapped as it is made (`create_buffer_init`), but
/// filled through the queue. When the card refuses the memory a mapped one
/// panics inside wgpu and takes the window with it; this one is an error that
/// [`all_made`] hears of. It is no slower: wgpu goes through memory of its
/// own on the way to the card in both cases, and copies once.
pub(super) fn vertex_buffer<T: Pod>(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    data: &[T],
    label: &str,
) -> wgpu::Buffer {
    let bytes: &[u8] = bytemuck::cast_slice(data);
    let buffer = empty(device, bytes.len() as u64, label);
    queue.write_buffer(&buffer, 0, bytes);
    buffer
}

fn empty(device: &wgpu::Device, size: u64, label: &str) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// Writes the lines of this frame into `buffer`; they fit into what the
/// device allows for one.
///
/// Decision: the buffer stays while the lines fit, and a new one is half as
/// large again as they are. Lines come anew in every frame, and with a sketch
/// that grows a buffer of just their size would be made anew in each. The old
/// one goes first: the card need not hold both.
pub(super) fn write_lines(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    buffer: &mut Option<wgpu::Buffer>,
    lines: &[LineVertex],
) {
    let bytes: &[u8] = bytemuck::cast_slice(lines);
    let size = bytes.len() as u64;
    if buffer.as_ref().is_some_and(|b| b.size() < size) {
        *buffer = None;
    }
    let most = device.limits().max_buffer_size;
    let room = (size + size / 2).next_multiple_of(4).min(most);
    let larger = || empty(device, room, "kangal_lines");
    queue.write_buffer(buffer.get_or_insert_with(larger), 0, bytes);
}

/// Runs `make`; `false` when the card refused something of it, which `health`
/// is told: the view draws less, or goes over to the painter. What was refused must not be
/// drawn with, or the whole frame of the window is lost. On the web the answer
/// comes later and by the handler of the device alone.
pub(super) fn all_made(device: &wgpu::Device, health: &Health, make: impl FnOnce()) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (device, health);
        make();
        true
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        // Scopes nest: popped innermost first.
        let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
        let memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        make();
        let validation = ready(validation.pop()).flatten();
        let memory = ready(memory.pop()).flatten();
        let internal = ready(internal.pop()).flatten();
        // The memory first: what is wrong otherwise mostly follows from it.
        let wrong = memory.or(internal).or(validation);
        if let Some(e) = &wrong {
            health.report(e);
        }
        wrong.is_none()
    }
}

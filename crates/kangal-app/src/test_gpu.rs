// SPDX-License-Identifier: AGPL-3.0-or-later
//! One wgpu device for every test of the process (feature `snapshots`).
//!
//! One wgpu device for all test harnesses of the process, made the first time a
//! harness renders and never dropped: the software adapter (WARP on Windows)
//! crashes now and then with an access violation in a worker thread while
//! devices are created and destroyed around it. Every harness gets its own egui
//! renderer (textures, the 3D view's GPU objects) on that device, and rendering
//! is done one harness at a time.

use eframe::egui;
use eframe::egui_wgpu::{self, wgpu, RenderState};
use egui_kittest::wgpu::WgpuTestRenderer;
use egui_kittest::TestRenderer;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

/// The parts of a render state that are shared: everything but the egui
/// renderer, which holds one harness's textures.
struct Shared {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    available_adapters: Vec<wgpu::Adapter>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    target_format: wgpu::TextureFormat,
}

fn shared() -> &'static Shared {
    static SHARED: OnceLock<Shared> = OnceLock::new();
    SHARED.get_or_init(|| {
        let rs = egui_kittest::wgpu::create_render_state(
            egui_kittest::wgpu::default_wgpu_setup(),
            egui_wgpu::RendererOptions::PREDICTABLE,
        );
        Shared {
            instance: rs.instance,
            adapter: rs.adapter,
            available_adapters: rs.available_adapters,
            device: rs.device,
            queue: rs.queue,
            target_format: rs.target_format,
        }
    })
}

/// Rendering is done one harness at a time.
fn render_lock() -> MutexGuard<'static, ()> {
    static RENDER: Mutex<()> = Mutex::new(());
    RENDER
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A fresh render state on the shared device: its own egui renderer.
fn render_state() -> RenderState {
    let s = shared();
    let renderer = egui_wgpu::Renderer::new(
        &s.device,
        s.target_format,
        egui_wgpu::RendererOptions::PREDICTABLE,
    );
    RenderState {
        adapter: s.adapter.clone(),
        available_adapters: s.available_adapters.clone(),
        instance: s.instance.clone(),
        device: s.device.clone(),
        queue: s.queue.clone(),
        target_format: s.target_format,
        renderer: Arc::new(egui::mutex::RwLock::new(renderer)),
    }
}

/// A harness renderer on the shared device (see the module comment).
pub struct SharedRenderer(WgpuTestRenderer);

/// The renderer of a test harness.
pub fn renderer() -> SharedRenderer {
    SharedRenderer(WgpuTestRenderer::from_render_state(render_state()))
}

impl TestRenderer for SharedRenderer {
    fn setup_eframe(&self, cc: &mut eframe::CreationContext<'_>, frame: &mut eframe::Frame) {
        self.0.setup_eframe(cc, frame);
    }

    fn handle_delta(&mut self, delta: &mut egui::TexturesDelta) {
        let _render = render_lock();
        self.0.handle_delta(delta);
    }

    fn render(
        &mut self,
        ctx: &egui::Context,
        output: &egui::FullOutput,
    ) -> Result<image::RgbaImage, String> {
        let _render = render_lock();
        self.0.render(ctx, output)
    }
}

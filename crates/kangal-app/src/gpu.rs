// SPDX-License-Identifier: AGPL-3.0-or-later
//! GPU drawing of the 3D view (see docs/design/renderer.md).
//!
//! The scene is rendered into our own multisampled offscreen target with a depth
//! buffer during egui's `prepare` step, then composited into egui's frame with a
//! single textured quad in the `paint` step.

use bytemuck::{Pod, Zeroable};
use eframe::egui_wgpu::{self, wgpu};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// What went wrong on the GPU, as wgpu reports it (from any thread); the
/// application reads it every frame (`take_failure`), switches the 3D view
/// to the painter and says so in the status bar. Clones share the state.
#[derive(Clone, Default)]
pub struct Health(Arc<HealthState>);

#[derive(Default)]
struct HealthState {
    error: AtomicBool,
    /// The card refused memory.
    full: AtomicBool,
    lost: AtomicBool,
    /// Errors logged so far: a broken frame repeats its error every frame.
    logged: AtomicUsize,
    /// Woken on a report, so the application sees it without input.
    ctx: Mutex<Option<eframe::egui::Context>>,
}

/// How many GPU errors are written to the log.
const LOGGED_ERRORS: usize = 20;

impl Health {
    pub fn new(ctx: &eframe::egui::Context) -> Self {
        let health = Health::default();
        if let Ok(mut slot) = health.0.ctx.lock() {
            *slot = Some(ctx.clone());
        }
        health
    }

    fn wake(&self) {
        if let Ok(ctx) = self.0.ctx.lock() {
            if let Some(ctx) = ctx.as_ref() {
                ctx.request_repaint();
            }
        }
    }

    /// A wgpu error nothing captured (validation, out of memory, internal).
    pub fn report_error(&self, message: &str) {
        self.tell(message);
        self.0.error.store(true, Ordering::Relaxed);
        self.wake();
    }

    /// The card has no memory left for what was asked of it.
    pub fn report_full(&self, message: &str) {
        self.tell(message);
        self.0.full.store(true, Ordering::Relaxed);
        self.wake();
    }

    /// An error of wgpu as what it is.
    fn report(&self, e: &wgpu::Error) {
        match e {
            wgpu::Error::OutOfMemory { .. } => self.report_full(&init_error(e)),
            _ => self.report_error(&init_error(e)),
        }
    }

    fn tell(&self, message: &str) {
        let n = self.0.logged.fetch_add(1, Ordering::Relaxed);
        if n < LOGGED_ERRORS {
            log::error!("GPU error: {message}");
        } else if n == LOGGED_ERRORS {
            log::error!("GPU error: further errors are not logged");
        }
    }

    /// The device is gone (a driver reset, a removed GPU).
    pub fn report_lost(&self, message: &str) {
        log::error!("GPU device lost: {message}");
        self.0.lost.store(true, Ordering::Relaxed);
        self.wake();
    }

    /// Whether a loss was reported that [`Health::take_failure`] has not
    /// given yet.
    pub fn is_lost(&self) -> bool {
        self.0.lost.load(Ordering::Relaxed)
    }

    /// The i18n key of the note for a failure reported since the last call,
    /// if any: a lost device first, then a full card, since other errors
    /// mostly follow from it, then an error.
    pub fn take_failure(&self) -> Option<&'static str> {
        let lost = self.0.lost.swap(false, Ordering::Relaxed);
        let error = self.0.error.swap(false, Ordering::Relaxed);
        let full = self.0.full.swap(false, Ordering::Relaxed);
        if lost {
            Some("note_gpu_lost")
        } else if full {
            Some("note_gpu_full")
        } else if error {
            Some("note_gpu_error")
        } else {
            None
        }
    }
}

/// Polls a future once; wgpu's native error scopes are ready at once.
#[cfg(not(target_arch = "wasm32"))]
fn ready<T>(future: impl std::future::Future<Output = T>) -> Option<T> {
    let mut future = std::pin::pin!(future);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    match future.as_mut().poll(&mut cx) {
        std::task::Poll::Ready(value) => Some(value),
        std::task::Poll::Pending => None,
    }
}

const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// The depth of a picture; where a section cuts it has a stencil too, in which
/// the walls of a body are counted ([`fill`]).
fn depth_format(cut: bool) -> wgpu::TextureFormat {
    match cut {
        // Every device has it, the browser too.
        true => wgpu::TextureFormat::Depth24PlusStencil8,
        false => wgpu::TextureFormat::Depth32Float,
    }
}
const SAMPLES: u32 = 4;

/// Extra use of the drawn picture: a picture of any size and tests read it
/// back.
const READ_BACK: wgpu::TextureUsages = wgpu::TextureUsages::COPY_SRC;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct MeshVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 4],
    /// Of faces that coincide the one with the lowest number is seen
    /// (`kangal_core::face_layers`).
    pub layer: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct LineVertex {
    pub position: [f32; 3],
    pub color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Uniforms {
    pub view_proj: [[f32; 4]; 4],
    pub view_rot: [[f32; 4]; 4],
    pub light: [f32; 4],
    /// Zebra analysis: `[on (0 or 1), stripes, direction (radians), 0]`.
    pub zebra: [f32; 4],
    /// xyz: the offset (world units, toward the viewer) a preview is drawn
    /// with, so that it wins over the faces it lies on.
    pub pull: [f32; 4],
    /// xyz: the eye in world space; w: 1 in a perspective view, where the
    /// zebra reflects the ray from the eye to each point, else 0.
    pub eye: [f32; 4],
    /// Light: `[even light, the lamp's share, shine, sky (0 or 1)]`.
    pub tone: [f32; 4],
    /// The second lamp: its direction in view space and its share.
    pub light2: [f32; 4],
    /// Fading with distance: `[how much, the depth (view z from the camera
    /// target) where it begins, where it is whole, 0]`; and the colours of
    /// the background at the top and the bottom of the view.
    pub fog: [f32; 4],
    pub fog_top: [f32; 4],
    pub fog_bottom: [f32; 4],
    /// xyz: the camera target.
    pub aim: [f32; 4],
    /// `[width, height, width of lines, size of points]` in pixels.
    pub screen: [f32; 4],
    /// rgb: the colour of hidden edges; w: 0 for the faint one of the edge.
    pub hidden: [f32; 4],
    /// The planes of a section: what has `dot(xyz, p) > w` is on the side
    /// a plane takes away.
    pub cuts: [[f32; 4]; 3],
    /// `[a section is on, only what every plane takes is taken, pixels
    /// between hatch lines (0: none), how far beyond a plane a point in it
    /// may come to lie]`.
    pub cut: [f32; 4],
    /// rgb: the colour of the cut; w: 0 for the colour of the body.
    pub cap: [f32; 4],
}

impl Default for Uniforms {
    /// The picture without settings; the camera is to be filled in.
    fn default() -> Self {
        Uniforms {
            tone: [0.35, 0.65, 0.0, 0.0],
            screen: [1.0, 1.0, 1.0, 1.0],
            ..Uniforms::zeroed()
        }
    }
}

/// What parts of the solids a frame draws (the render style).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Layers {
    /// Faces hide what is behind them.
    pub faces: bool,
    /// Faces are not seen themselves, they only hide.
    pub hiding: bool,
    pub edges: bool,
    /// Edges behind faces, drawn faintly.
    pub hidden_edges: bool,
    /// A section cuts the solids open.
    pub cut: bool,
    /// The cut is filled; else the inside of the faces is seen.
    pub caps: bool,
}

/// Everything one frame of the 3D view needs. Built by the viewport.
#[derive(Default)]
pub struct Frame {
    /// Which of the pictures drawn in one frame this is (several views, the
    /// magnifier); each has its own target and camera.
    pub slot: usize,
    /// Steps in lines and outlines are drawn as they are, not smoothed.
    pub rough: bool,
    pub uniforms: Uniforms,
    pub layers: Layers,
    /// Size of the offscreen target in physical pixels.
    pub size: [u32; 2],
    /// Opaque faces and their edges; shared between frames while unchanged.
    pub faces: Arc<Vec<MeshVertex>>,
    /// Opaque faces of sheets (open bodies): drawn from both sides, a back
    /// face lit with its normal turned to the viewer.
    pub sheets: Arc<Vec<MeshVertex>>,
    /// Transparent faces of the model (graphic properties), drawn after the
    /// opaque faces and the edges with blending and no depth write.
    pub clear: Arc<Vec<MeshVertex>>,
    pub edges: Arc<Vec<LineVertex>>,
    /// Curves of wire bodies: drawn in every view mode, as edges are where
    /// edges are drawn.
    pub curves: Arc<Vec<LineVertex>>,
    /// Translucent preview of the active command, and its edges.
    pub preview: Arc<Vec<MeshVertex>>,
    pub preview_edges: Arc<Vec<LineVertex>>,
    /// The preview is a tool, drawn through the model (`Visible::
    /// preview_through`): a pocket's volume shows inside the body.
    pub preview_through: bool,
    /// Vertices of the model, drawn as dots.
    pub points: Arc<Vec<LineVertex>>,
    /// Where a section cuts the faces.
    pub outline: Arc<Vec<LineVertex>>,
    /// The filled cut of every body a section goes through.
    pub fills: Fills,
    /// The outlines of round faces, drawn as the edges are.
    pub contours: Arc<Vec<LineVertex>>,
    /// Lines rebuilt every frame (plane symbols, inactive sketches).
    pub lines: Vec<LineVertex>,
    /// Only these stretches of the buffers are drawn; `None`: everything.
    pub runs: Option<Runs>,
}

/// Vertices that are only re-uploaded when their source changes. A device
/// takes only so many bytes in one buffer (often 256 MB, less than a fine
/// lattice needs), so they lie in as many as it takes, each with its count.
struct Cached<T> {
    source: Option<Arc<Vec<T>>>,
    buffers: Vec<(wgpu::Buffer, u32)>,
}

impl<T> Default for Cached<T> {
    fn default() -> Self {
        Cached {
            source: None,
            buffers: Vec::new(),
        }
    }
}

impl<T: Pod> Cached<T> {
    fn update(
        &mut self,
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        source: &Arc<Vec<T>>,
        label: &str,
    ) {
        if self.source.as_ref().is_some_and(|s| Arc::ptr_eq(s, source)) {
            return;
        }
        let vertices = whole_shapes(device.limits().max_buffer_size, std::mem::size_of::<T>());
        // The old ones go first: the device need not hold both.
        self.buffers.clear();
        self.buffers = source
            .chunks(vertices)
            .map(|part| {
                let buffer = upload::vertex_buffer(device, queue, part, label);
                (buffer, part.len() as u32)
            })
            .collect();
        self.source = Some(source.clone());
    }
}

/// How many vertices of `size` bytes fit into `most` bytes without cutting a
/// triangle or a line in two.
fn whole_shapes(most: u64, size: usize) -> usize {
    let fit = usize::try_from(most).unwrap_or(usize::MAX) / size;
    (fit / 6 * 6).max(6)
}

struct Target {
    size: [u32; 2],
    /// The smoothed picture before it is resolved; `None`: drawn as it is.
    msaa: Option<wgpu::TextureView>,
    depth: wgpu::TextureView,
    /// Made for a section ([`depth_format`]).
    cut: bool,
    blit_group: wgpu::BindGroup,
    resolve: wgpu::TextureView,
}

/// One picture of the frame: its camera, its lines and its target.
struct Slot {
    uniforms: wgpu::Buffer,
    uniform_group: wgpu::BindGroup,
    target: Option<Target>,
    /// Lines rebuilt every frame: written into this buffer while they fit,
    /// a new one only when they outgrow it.
    lines: Option<wgpu::Buffer>,
    line_count: u32,
}

/// GPU objects that live as long as the renderer; stored in egui's callback resources.
struct Resources {
    /// The pipelines of the scene, for the smoothing in use.
    pipelines: Pipelines,
    module: wgpu::ShaderModule,
    scene_layout: wgpu::PipelineLayout,
    uniform_layout: wgpu::BindGroupLayout,
    blit_pipeline: wgpu::RenderPipeline,
    blit_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    slots: Vec<Slot>,
    faces: Cached<MeshVertex>,
    sheets: Cached<MeshVertex>,
    edges: Cached<LineVertex>,
    curves: Cached<LineVertex>,
    preview: Cached<MeshVertex>,
    clear: Cached<MeshVertex>,
    preview_edges: Cached<LineVertex>,
    points: Cached<LineVertex>,
    outline: Cached<LineVertex>,
    fills: Cached<MeshVertex>,
    contours: Cached<LineVertex>,
    /// The largest offscreen target the device allows, in each direction.
    max_size: u32,
    /// Where a frame says that the card had no room for it.
    health: Health,
}

const PREMULTIPLIED: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
        operation: wgpu::BlendOperation::Add,
    },
    alpha: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
        operation: wgpu::BlendOperation::Add,
    },
};

/// Sends the device's uncaptured errors and its loss to `health` (instead
/// of wgpu's default, which panics), creates the GPU objects and registers
/// them with egui's renderer. An error while creating them is returned (the
/// view then draws with the painter); on the web, where it arrives later,
/// it is reported to `health`.
pub fn init(render_state: &egui_wgpu::RenderState, health: &Health) -> Result<(), String> {
    let device = &render_state.device;
    let errors = health.clone();
    device.on_uncaptured_error(Arc::new(move |e| errors.report(&e)));
    let lost = health.clone();
    device.set_device_lost_callback(move |reason, message| {
        // Destroyed: the device was dropped on purpose (closing the window).
        if reason != wgpu::DeviceLostReason::Destroyed {
            lost.report_lost(&format!("{reason:?}: {message}"));
        }
    });
    // Every kind of error the creation can raise is caught here, not only
    // a validation error: a device out of memory or an internal driver
    // error leaves the objects unusable as well. Scopes nest, so they are
    // popped innermost first.
    let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
    let memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let resources = create(render_state, health);
    let results = [validation.pop(), memory.pop(), internal.pop()];
    #[cfg(not(target_arch = "wasm32"))]
    for result in results {
        if let Some(Some(e)) = ready(result) {
            return Err(init_error(&e));
        }
    }
    #[cfg(target_arch = "wasm32")]
    for result in results {
        let health = health.clone();
        wasm_bindgen_futures::spawn_local(async move {
            if let Some(e) = result.await {
                health.report_error(&init_error(&e));
            }
        });
    }
    render_state
        .renderer
        .write()
        .callback_resources
        .insert(resources);
    Ok(())
}

/// The message of an error raised while GPU objects were made, saying
/// which kind it is.
fn init_error(e: &wgpu::Error) -> String {
    let kind = match e {
        wgpu::Error::OutOfMemory { .. } => "the graphics device is out of memory",
        wgpu::Error::Validation { .. } => "the graphics objects were refused",
        wgpu::Error::Internal { .. } => "the graphics driver failed",
    };
    format!("{kind}: {e}")
}

fn create(render_state: &egui_wgpu::RenderState, health: &Health) -> Resources {
    let device = &render_state.device;
    let scene = device.create_shader_module(wgpu::include_wgsl!("scene.wgsl"));
    let blit = device.create_shader_module(wgpu::include_wgsl!("blit.wgsl"));

    let uniform_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("kangal_uniform_layout"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });
    let scene_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("kangal_scene_layout"),
        bind_group_layouts: &[Some(&uniform_layout)],
        immediate_size: 0,
    });

    let blit_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("kangal_blit_layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    });
    let blit_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("kangal_blit_pipeline_layout"),
        bind_group_layouts: &[Some(&blit_layout)],
        immediate_size: 0,
    });
    let target_format = render_state.target_format;
    let blit_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("kangal_blit"),
        layout: Some(&blit_pipeline_layout),
        vertex: wgpu::VertexState {
            module: &blit,
            entry_point: Some("vs_blit"),
            buffers: &[],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            ..Default::default()
        },
        // egui's own pass: no depth buffer and no multisampling (eframe defaults,
        // set explicitly in main.rs).
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &blit,
            entry_point: Some(if target_format.is_srgb() {
                "fs_blit_linear"
            } else {
                "fs_blit_gamma"
            }),
            targets: &[Some(wgpu::ColorTargetState {
                format: target_format,
                blend: Some(PREMULTIPLIED),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        multiview_mask: None,
        cache: None,
    });
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("kangal_blit_sampler"),
        mag_filter: wgpu::FilterMode::Nearest,
        min_filter: wgpu::FilterMode::Nearest,
        ..Default::default()
    });

    Resources {
        pipelines: Pipelines::new(device, &scene, &scene_layout, SAMPLES, false),
        module: scene,
        scene_layout,
        uniform_layout,
        blit_pipeline,
        blit_layout,
        sampler,
        slots: Vec::new(),
        faces: Cached::default(),
        sheets: Cached::default(),
        edges: Cached::default(),
        curves: Cached::default(),
        preview: Cached::default(),
        clear: Cached::default(),
        preview_edges: Cached::default(),
        points: Cached::default(),
        outline: Cached::default(),
        fills: Cached::default(),
        contours: Cached::default(),
        max_size: device.limits().max_texture_dimension_2d,
        health: health.clone(),
    }
}

/// `size` within `max` in both directions, keeping its proportions.
fn clamp_size(size: [u32; 2], max: u32) -> [u32; 2] {
    let largest = size[0].max(size[1]);
    if largest <= max || max == 0 {
        return size;
    }
    let f = max as f64 / largest as f64;
    size.map(|v| ((v as f64 * f).floor() as u32).clamp(1, max))
}

#[cfg(not(target_arch = "wasm32"))]
mod big_picture;
#[cfg(not(target_arch = "wasm32"))]
pub use big_picture::picture;
mod fill;
pub use fill::{box_triangles, Fill, Fills};
mod pass;
pub use pass::ViewCallback;
mod pipelines;
use pipelines::Pipelines;
mod runs;
pub use runs::Runs;
mod upload;

#[cfg(not(target_arch = "wasm32"))]
pub mod adapter;
#[cfg(all(test, feature = "snapshots"))]
mod dark_tests;
#[cfg(all(test, feature = "snapshots"))]
mod fill_tests;
#[cfg(all(test, feature = "snapshots"))]
mod layer_tests;
#[cfg(all(test, feature = "snapshots"))]
mod resize_tests;
#[cfg(all(test, feature = "snapshots"))]
mod runs_tests;

#[cfg(all(test, feature = "snapshots"))]
mod bench;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod shader_tests;

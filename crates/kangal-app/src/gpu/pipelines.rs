// SPDX-License-Identifier: AGPL-3.0-or-later
//! The render pipelines of the 3D view (docs/design/renderer.md): faces,
//! lines and dots, whole and cut by a section, for one amount of smoothing.

use super::fill::COUNT;
use super::{depth_format, LineVertex, MeshVertex, COLOR_FORMAT, PREMULTIPLIED};
use eframe::egui_wgpu::wgpu;
use wgpu::{CompareFunction as Compare, Face, StencilFaceState, StencilOperation, StencilState};

const MESH_LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: std::mem::size_of::<MeshVertex>() as u64,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &wgpu::vertex_attr_array![
        0 => Float32x3, 1 => Float32x3, 2 => Float32x4, 3 => Float32
    ],
};

const LINE_LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: std::mem::size_of::<LineVertex>() as u64,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4],
};

/// The same lines, one instance for each: drawn as strips of any width.
const WIDE_LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: 2 * std::mem::size_of::<LineVertex>() as u64,
    step_mode: wgpu::VertexStepMode::Instance,
    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4, 2 => Float32x3],
};

/// Points, one instance for each.
const POINT_LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: std::mem::size_of::<LineVertex>() as u64,
    step_mode: wgpu::VertexStepMode::Instance,
    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4],
};

/// How a pipeline treats the depth of what it draws.
#[derive(Clone)]
struct Depth {
    write: bool,
    compare: Compare,
    /// Constant and slope bias: positive pushes away from the viewer.
    bias: (i32, f32),
    stencil: StencilState,
}

const NO_STENCIL: StencilState = both(StencilFaceState::IGNORE, 0);

/// The same for both sides of a face, writing the bits of `mask`.
const fn both(face: StencilFaceState, mask: u32) -> StencilState {
    StencilState {
        front: face,
        back: face,
        read_mask: 0xFF,
        write_mask: mask,
    }
}

const PLAIN: Depth = Depth {
    write: true,
    compare: Compare::LessEqual,
    bias: (0, 0.0),
    stencil: NO_STENCIL,
};
/// Pushes faces back so their edges, drawn at the same depth, stay visible.
/// What a slanted face needs beyond that the vertex shader adds: a slope bias
/// has no bound that holds for every depth range.
const FACE: Depth = Depth {
    bias: (2, 0.0),
    ..PLAIN
};
/// Drawn over the faces it lies on (a Control Points or a fillet preview on
/// its input), whatever their tessellation: pulled toward the viewer in the
/// vertex shader and here.
const OVER: Depth = Depth {
    write: false,
    bias: (-2, -1.0),
    ..PLAIN
};
/// A tool preview (Pad, Pocket, Hole...) is drawn whatever lies in front
/// of it: a pocket's volume is inside the body (features.md §11).
const THROUGH: Depth = Depth {
    write: false,
    compare: Compare::Always,
    ..PLAIN
};
/// Only where something nearer was drawn: the parts of edges behind faces.
const BEHIND: Depth = Depth {
    write: false,
    compare: Compare::Greater,
    ..PLAIN
};
/// One operation where the comparison holds, whatever the depth says.
const fn marks(compare: Compare, op: StencilOperation) -> StencilFaceState {
    StencilFaceState {
        compare,
        fail_op: StencilOperation::Keep,
        depth_fail_op: op,
        pass_op: op,
    }
}
/// Walls counted along a line of sight ([`super::fill`]).
const COUNTED: Depth = Depth {
    stencil: StencilState {
        front: marks(Compare::Always, StencilOperation::DecrementWrap),
        back: marks(Compare::Always, StencilOperation::IncrementWrap),
        read_mask: 0xFF,
        write_mask: COUNT,
    },
    ..THROUGH
};
/// Where more than `FREE` was counted; it is full then.
const FILLED: Depth = Depth {
    stencil: both(
        StencilFaceState {
            depth_fail_op: StencilOperation::Keep,
            ..marks(Compare::Less, StencilOperation::Zero)
        },
        0xFF,
    ),
    ..PLAIN
};
/// The count begins anew; what is full stays so.
const FORGOTTEN: Depth = Depth {
    stencil: both(marks(Compare::Always, StencilOperation::Replace), COUNT),
    ..THROUGH
};

/// How the cut is filled ([`super::fill`]).
pub(super) struct CutPipelines {
    pub count: wgpu::RenderPipeline,
    pub fill: wgpu::RenderPipeline,
    pub forget: wgpu::RenderPipeline,
}

pub(super) struct Pipelines {
    pub samples: u32,
    /// Opaque faces of solids (back faces culled) and of sheets (both
    /// sides), and the same where a section cuts.
    pub faces: wgpu::RenderPipeline,
    pub sheets: wgpu::RenderPipeline,
    pub faces_cut: wgpu::RenderPipeline,
    pub sheets_cut: wgpu::RenderPipeline,
    /// Faces that only hide what is behind them.
    pub hiding: wgpu::RenderPipeline,
    pub hiding_cut: wgpu::RenderPipeline,
    /// The filled cut; `None`: made for pictures without a section, whose
    /// target has no stencil.
    pub cut: Option<CutPipelines>,
    pub preview: wgpu::RenderPipeline,
    pub clear_cut: wgpu::RenderPipeline,
    pub preview_through: wgpu::RenderPipeline,
    pub preview_through_cut: wgpu::RenderPipeline,
    /// Lines a section leaves alone (planes, sketches).
    pub lines: wgpu::RenderPipeline,
    pub lines_through: wgpu::RenderPipeline,
    pub outline: wgpu::RenderPipeline,
    /// Lines of the model, a pixel wide and as strips.
    pub edges: wgpu::RenderPipeline,
    pub hidden_edges: wgpu::RenderPipeline,
    pub wide_edges: wgpu::RenderPipeline,
    pub wide_hidden_edges: wgpu::RenderPipeline,
    pub points: wgpu::RenderPipeline,
}

impl Pipelines {
    pub fn new(
        device: &wgpu::Device,
        module: &wgpu::ShaderModule,
        layout: &wgpu::PipelineLayout,
        samples: u32,
        cut: bool,
    ) -> Pipelines {
        let make = |label, vs, fs, buffer, topology, cull, depth: Depth| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some(vs),
                    buffers: &[Some(buffer)],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                primitive: wgpu::PrimitiveState {
                    topology,
                    front_face: wgpu::FrontFace::Ccw,
                    cull_mode: cull,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: depth_format(cut),
                    depth_write_enabled: Some(depth.write),
                    depth_compare: Some(depth.compare),
                    stencil: depth.stencil,
                    bias: wgpu::DepthBiasState {
                        constant: depth.bias.0,
                        slope_scale: depth.bias.1,
                        clamp: 0.0,
                    },
                }),
                multisample: wgpu::MultisampleState {
                    count: samples,
                    mask: !0,
                    alpha_to_coverage_enabled: false,
                },
                fragment: Some(wgpu::FragmentState {
                    module,
                    entry_point: Some(fs),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: COLOR_FORMAT,
                        blend: Some(PREMULTIPLIED),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let mesh = |label, vs, fs, cull, depth| {
            let list = wgpu::PrimitiveTopology::TriangleList;
            make(label, vs, fs, MESH_LAYOUT, list, cull, depth)
        };
        let line = |label, vs, fs, depth| {
            let list = wgpu::PrimitiveTopology::LineList;
            make(label, vs, fs, LINE_LAYOUT, list, None, depth)
        };
        let strip = |label, vs, fs, buffer, depth| {
            let strip = wgpu::PrimitiveTopology::TriangleStrip;
            make(label, vs, fs, buffer, strip, None, depth)
        };
        let back = Some(Face::Back);
        Pipelines {
            samples,
            faces: mesh("kangal_faces", "vs_mesh", "fs_mesh", back, FACE),
            sheets: mesh("kangal_sheets", "vs_mesh", "fs_mesh", None, FACE),
            faces_cut: mesh("kangal_faces_cut", "vs_mesh", "fs_mesh_cut", back, FACE),
            sheets_cut: mesh("kangal_sheets_cut", "vs_mesh", "fs_mesh_cut", None, FACE),
            hiding: mesh("kangal_hiding", "vs_mesh", "fs_nothing", None, FACE),
            hiding_cut: mesh("kangal_hiding_cut", "vs_mesh", "fs_nothing_cut", None, FACE),
            cut: cut.then(|| CutPipelines {
                count: mesh("kangal_count", "vs_mesh", "fs_count", None, COUNTED),
                fill: mesh("kangal_fill", "vs_fill", "fs_fill", back, FILLED),
                forget: mesh("kangal_forget", "vs_fill", "fs_nothing", None, FORGOTTEN),
            }),
            preview: mesh("kangal_preview", "vs_preview", "fs_mesh", back, OVER),
            clear_cut: mesh("kangal_clear_cut", "vs_preview", "fs_mesh_cut", back, OVER),
            preview_through: mesh(
                "kangal_preview_through",
                "vs_preview",
                "fs_mesh",
                back,
                THROUGH,
            ),
            preview_through_cut: mesh(
                "kangal_preview_through_cut",
                "vs_preview",
                "fs_mesh_cut",
                back,
                THROUGH,
            ),
            lines: line("kangal_lines", "vs_line", "fs_line", PLAIN),
            lines_through: line("kangal_lines_through", "vs_line", "fs_edge", THROUGH),
            outline: line("kangal_outline", "vs_outline", "fs_line", PLAIN),
            edges: line("kangal_edges", "vs_line", "fs_edge", PLAIN),
            hidden_edges: line("kangal_hidden_edges", "vs_line", "fs_hidden_edge", BEHIND),
            wide_edges: strip(
                "kangal_wide_edges",
                "vs_wide",
                "fs_edge",
                WIDE_LAYOUT,
                PLAIN,
            ),
            wide_hidden_edges: strip(
                "kangal_wide_hidden_edges",
                "vs_wide",
                "fs_hidden_edge",
                WIDE_LAYOUT,
                BEHIND,
            ),
            points: strip("kangal_points", "vs_point", "fs_point", POINT_LAYOUT, PLAIN),
        }
    }
}

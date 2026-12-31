// SPDX-License-Identifier: AGPL-3.0-or-later
//! The 3D view: camera, drawing and picking.
//!
//! It draws what the session holds and reports clicks and points back to it.
//! It contains no modelling behaviour.

use crate::gpu;
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Shape, Stroke};
use eframe::egui_wgpu;
use glam::{DMat3, DQuat, Mat4, Vec3, Vec4};
use kangal_core::build::Shape as Built;
use kangal_core::command::ViewRequest;
use kangal_core::command::{SelItem, TrapMode};
use kangal_core::constrain::{Drag, ElementStatus};
use kangal_core::doc::{FeatureId, FeatureKind};
use kangal_core::graphics::{FaceLook, LineType, LineWidth};
use kangal_core::kernel::brep::BodyKind;
use kangal_core::kernel::geom::{Mesh, Plane, Ray};
use kangal_core::naming::SubRef;
use kangal_core::session::Session;
use kangal_core::sketch::ElementRole;
use kangal_core::sketch::{ElementId, SketchEntity};
use kangal_core::workbench::WorkbenchId;
use kangal_core::{DVec2, DVec3};
use std::sync::Arc;

mod comb;
mod compass;
mod origin;

mod elements;
mod sketcher;
mod spline_frame;
pub use compass::Handle as CompassHandle;
use elements::element_segments;
use kangal_core::session_move::Grab;
use sketcher::SketchPick;

mod again;
mod analysis_symbols;
mod block;
mod camera;
mod carry;
mod coloured;
mod contour;
mod curves;
mod cut;
mod filled;
mod finer;
mod fly;
mod frame;
mod framing;
mod grips;
mod handles;
mod history;
mod ink;
mod isos;
mod legend;
mod line_styles;
mod lit;
mod navigation;
mod occlusion;
mod overlays;
mod paint;
mod paint_cpu;
mod paint_gpu;
mod panes;
mod part_notes;
mod picking;
mod plain;
mod sketch_plane;
mod small;
mod still;
mod trap;
mod trap_draw;
mod under_cursor;
mod unloaded;
use camera::{looking, try_looking};
use handles::sketch_grabs;
use ink::{
    background, edge_color, faces_hide, layers, outlines_round_faces, preselected_ink, selected_ink,
};
use lit::vertex_normals;
use occlusion::plane_slack;
use overlays::{axis_pattern, dashed, COMB_TOOTH};
use paint_cpu::{edge_paint, entity_segments, face_paint};
#[cfg(test)]
use paint_gpu::{push_line, rgba};
#[cfg(test)]
use picking::frontmost;
use picking::{dist_to_segment, segment_distance, selected_faces, selected_refs};
pub use still::paint_still;

const SELECTED: Color32 = Color32::from_rgb(255, 140, 0);
const SOLID: Color32 = Color32::from_rgb(150, 170, 215);
const EDGE: Color32 = Color32::from_rgb(20, 24, 34);
/// Free edges of sheets (edges of one face only: the boundary of an open
/// body), told apart from the edges shared by two faces.
const FREE_EDGE: Color32 = Color32::from_rgb(46, 168, 84);
/// Curves of wire bodies and point bodies' markers (open bodies that have
/// no faces): readable on the faces and on both backgrounds.
const WIRE: Color32 = Color32::from_rgb(214, 64, 128);

/// The colours of the view that depend on its background: the one table with a
/// dark and a light variant; `palette` picks it. Everything drawn on the
/// background itself (not on a face or a plate) is here.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Palette {
    /// Edges in wireframe, where no faces lie behind them.
    pub wire: Color32,
    /// Sketch lines (a free element in the Sketcher too).
    pub sketch: Color32,
    /// Origin planes: their fill, and their edges.
    pub plane: Color32,
    pub plane_edge: Color32,
    /// Reference elements without a colour of their own.
    pub element: Color32,
    /// Points of the sketch being edited.
    pub point: Color32,
    /// The Sketcher grid: its colour, and the alpha of major and minor lines.
    pub grid: [u8; 3],
    pub grid_alpha: (u8, u8),
    /// The sketch's H and V axes.
    pub sketch_axis: Color32,
    /// The compass.
    pub compass: Color32,
    /// Edges of a preview, and the part as designed beside a result.
    pub preview: Color32,
    /// Lines and points of a measure and of what a command marks.
    pub measure: Color32,
    /// The line along the ends of a curvature comb.
    pub comb: Color32,
    /// Text drawn straight on the view (the specification tree) on a light
    /// background; on a dark one the theme's text colour is kept.
    pub text: Option<Color32>,
}

pub(crate) static DARK: Palette = Palette {
    wire: Color32::from_rgb(205, 212, 228),
    sketch: Color32::from_rgb(235, 235, 235),
    plane: Color32::from_rgb(120, 150, 130),
    plane_edge: Color32::from_rgb(178, 208, 190),
    element: Color32::from_rgb(196, 214, 236),
    point: Color32::from_rgb(235, 235, 235),
    grid: [255, 255, 255],
    grid_alpha: (70, 28),
    sketch_axis: Color32::from_rgb(230, 200, 60),
    compass: Color32::from_rgb(170, 190, 230),
    preview: Color32::from_rgb(160, 220, 255),
    measure: MEASURE,
    comb: Color32::from_rgb(255, 210, 90),
    text: None,
};

pub(crate) static LIGHT: Palette = Palette {
    wire: Color32::from_rgb(52, 58, 74),
    sketch: Color32::from_rgb(28, 32, 44),
    plane: Color32::from_rgb(60, 110, 78),
    plane_edge: Color32::from_rgb(34, 82, 54),
    element: Color32::from_rgb(36, 70, 128),
    point: Color32::from_rgb(28, 32, 44),
    grid: [20, 30, 60],
    grid_alpha: (64, 24),
    sketch_axis: Color32::from_rgb(170, 125, 0),
    compass: Color32::from_rgb(64, 84, 128),
    preview: Color32::from_rgb(16, 74, 120),
    measure: Color32::from_rgb(146, 84, 0),
    comb: Color32::from_rgb(146, 84, 0),
    text: Some(Color32::from_rgb(20, 24, 34)),
};

/// Whether [`palette`] is the light one: the explicit flag the GPU cache key
/// holds (not the identity of a constant).
pub(crate) fn palette_is_light(session: &Session) -> bool {
    let o = session.options();
    !session.space_swapped() && o.background_is_light()
}

/// The palette of the view as the options and the space shown make it:
/// light on a light background, dark otherwise (the swapped space is dark).
pub(crate) fn palette(session: &Session) -> &'static Palette {
    if palette_is_light(session) {
        &LIGHT
    } else {
        &DARK
    }
}
/// Pre-highlight of the face, edge or vertex under the cursor.
#[cfg(test)]
const PRESELECTED: Color32 = Color32::from_rgb(120, 230, 255);
/// Points tested along a Measure line to find where a solid hides it.
const MEASURE_SAMPLES: usize = 24;
/// The plates behind the labels of a measure, under black text.
const MEASURE: Color32 = Color32::from_rgb(255, 214, 64);
/// The ring drawn around a point the running command takes clicks on.
const HANDLE_RADIUS: f32 = 7.0;
/// The cosmetic display of a Thread/Tap (thread_tap.md).
const THREAD: Color32 = Color32::from_rgb(150, 110, 255);
/// A corner is picked this many points farther than an edge.
const VERTEX_EXTRA: f32 = 1.0;
/// Screen points of depth by which a vertex or edge may lie behind the face hit
/// under the cursor and still count as visible.
const HIDDEN_SLACK: f64 = 10.0;
/// Half-size of an origin plane symbol and the pick radius, in screen points.
const PLANE_SIZE: f64 = 70.0;
/// Screen points of depth by which a face must lie in front of a wireframe
/// symbol (origin, axis system, reference element) to hide it: a symbol in
/// the face itself stays visible, as an edge does.
const SYMBOL_SLACK: f64 = 1.5;
/// How far (pixels) a command's preview is drawn toward the viewer, so that it
/// shows over the faces it lies on.
const PREVIEW_SLACK: f64 = 4.0;
/// Screen points between the samples that cut a symbol line drawn by the
/// painter into visible and hidden pieces.
const SYMBOL_STEP: f32 = 4.0;
/// Pixels from the cursor within which an edge or corner is drawn: how
/// near one in front of the face under the cursor must be to take the
/// click (`Viewport::pick`).
const DRAWN_RADIUS: f32 = 2.0;
const SNAP_RADIUS: f64 = 9.0;
/// How far, in points, the mouse may move between press and release while a
/// command runs and the press still counts as a click (egui's own click
/// distance is smaller; a hand on a mouse is not that still).
const SHAKY_CLICK: f32 = 12.0;
/// How far apart (points) the two presses of a double-click may be: a press in
/// the view this close to, and soon after, a press outside it is that
/// double-click's second half, not a click in the view.
const DOUBLE_CLICK_SPOT: f32 = 6.0;
/// Perspective: distance from the eye to the camera target, in screen points
/// (divided by the zoom scale). About a 35 degree view angle in a 900 point view.
const EYE_DISTANCE: f64 = 1400.0;

/// Whether a click of this frame adds to the selection (Ctrl, or Cmd on a Mac,
/// held with it), in the 3D view and in the tree. The modifiers carried by the
/// button events count: the frame's own modifier state is the one at its end,
/// and a Ctrl released in the same frame as the button (a quick click, a slow
/// frame) cleared it, so Ctrl+click replaced the selection.
pub(crate) fn adds_to_selection(i: &egui::InputState) -> bool {
    let held = |m: &egui::Modifiers| m.ctrl || m.command;
    let mut buttons = i.events.iter().filter_map(|e| match e {
        egui::Event::PointerButton {
            button: egui::PointerButton::Primary,
            modifiers,
            ..
        } => Some(held(modifiers)),
        _ => None,
    });
    match buttons.next() {
        Some(first) => first || buttons.any(|b| b),
        None => held(&i.modifiers),
    }
}

/// How near the cursor must be to pick an edge or a line (screen points).
fn pick_radius(session: &Session) -> f32 {
    session
        .options()
        .number(&kangal_core::selecting::settings::PICK_RADIUS) as f32
}

/// How near the cursor must be to pick a corner or a point.
fn vertex_radius(session: &Session) -> f32 {
    pick_radius(session) + VERTEX_EXTRA
}

#[derive(Clone, Copy, PartialEq)]
struct Camera {
    target: DVec3,
    /// World to view rotation. View space: x right, y up, z towards the viewer.
    rot: DQuat,
    /// Screen points per millimetre (at the target, in perspective).
    scale: f64,
    /// Perspective: the distance of the eye from the target, in screen
    /// points (it sets the view angle).
    eye: f64,
    perspective: bool,
}

enum Item {
    Tri([Pos2; 3], Color32),
    Line([Pos2; 2], Stroke),
}

pub struct Viewport {
    cam: Camera,
    /// The model as it was drawn last, for a picture of any size.
    last_frame: Option<Arc<gpu::Frame>>,
    goal: Option<Camera>,
    /// End the animation at once on the next frame (a screenshot asked).
    settle: bool,
    /// The 3D view to return to when leaving the Sketcher.
    saved: Option<Camera>,
    fitted: bool,
    navigating: bool,
    /// The view being worked in, of all of `whole`.
    rect: Rect,
    /// The whole area of the 3D view.
    whole: Rect,
    /// The other views of the model, when there are several.
    panes: panes::Panes,
    /// The views before and after this one.
    history: history::History,
    /// A floating window over the view (the tool settings), as of the last
    /// frame; a reframe on a chosen problem keeps clear of it.
    covered: Option<Rect>,
    /// The specification tree over the left of the view, as of the last
    /// frame.
    tree: Option<Rect>,
    /// The meshes made for drawing at the present zoom.
    finers: finer::Finers,
    /// How many vertices the card is given at the most, once it was full
    /// (plain.rs).
    most_on_card: Option<usize>,
    /// The same for the painter.
    painted: usize,
    /// Pixels per point of the window drawn into last.
    pixels: f32,
    /// Set when a wgpu device is available; holds GPU buffers between frames.
    gpu: Option<GpuCache>,
    /// The compass handle being dragged.
    compass_drag: Option<CompassHandle>,
    /// The compass placed on components, as the session has it this frame.
    placed: Option<kangal_core::compass::Placed>,
    /// Whether the compass shows its base (a product is active: there is
    /// something to drop it on).
    compass_base: bool,
    /// A drag of the placed compass that moves components (taken by
    /// `Session::move_start`).
    compass_move: bool,
    /// A drag of a component while Manipulation runs.
    model_move: bool,
    /// The kind of view rotation in progress, decided by the rotation disc.
    rotation: Option<Rotation>,
    /// The selection trap being dragged: where it started and the cursor.
    trap: Option<(Pos2, Pos2)>,
    /// Dragging something of the model onto the graph canvas (carry.rs).
    carry: carry::Carry,
    /// The corners of the polygon trap clicked so far, or the free-hand
    /// outline being drawn.
    outline: Vec<Pos2>,
    /// The open list of Select Other.
    chooser: Option<under_cursor::Chooser>,
    /// Where the cursor was last over the view itself (Select Other started
    /// from a menu lists what was there).
    last_cursor: Option<Pos2>,
    /// Sketch points being dragged, each with its offset from the cursor
    /// (sketch coordinates).
    sketch_drag: Option<Vec<(kangal_core::sketch::Ref, DVec2)>>,
    /// The dimension whose value is being dragged to a new place.
    label_drag: Option<kangal_core::sketch::ConstraintId>,
    /// The running command took a press-and-drag (Profile's tangent arc).
    command_drag: bool,
    /// An overlay handle of the running command being dragged (a control
    /// point of Control Points): its index, its point and the press.
    handle_drag: Option<(usize, DVec3, Pos2)>,
    /// What the handle had moved when Shift was last pressed or let go, and
    /// whether it is held: the drag is then ten times slower.
    handle_base: DVec3,
    handle_slow: bool,
    /// How far a handle that follows the cursor was moved so far.
    handle_live: DVec3,
    /// The arrows of the running command that pull a value (grips.rs).
    grips: grips::Grips,
    /// Where a drag no command took began while a command runs: if it ends
    /// close by, it was a shaky click.
    untaken_press: Option<Pos2>,
    /// When and where the last primary press outside the view was (egui
    /// time, s).
    press_elsewhere: Option<(f64, Pos2)>,
    /// What was double-clicked in this frame, until the window opens it.
    opened: Option<kangal_core::doc::FeatureId>,
    /// The current press is the second half of a double-click begun outside
    /// the view (a menu row, a dialog button that closed): its click is not a
    /// click in the view.
    second_of_outside: bool,
    /// The dimension under the cursor when the contextual menu of the
    /// Sketcher was opened (Definition, Edit formula).
    menu_dimension: Option<kangal_core::sketch::ConstraintId>,
    /// The feature whose face, edge or vertex was under the cursor when the
    /// contextual menu of Part Design was opened.
    menu_feature: Option<FeatureId>,
    /// What was under the cursor when that menu opened, if it has a flat
    /// outline.
    menu_outline: Option<SelItem>,
    /// This frame's response of the view while that menu can be open: the
    /// window draws the feature's menu on it.
    menu_response: Option<egui::Response>,
    /// Where the colour scale was drawn this frame (legend.rs).
    #[cfg_attr(not(test), allow(dead_code))]
    legend_rect: Option<Rect>,
    /// The curvature comb lines of the last frame (computed again only when
    /// the model, the selection or the scale changed).
    comb: comb::CombCache,
    /// What the solids leave visible of the symbols, kept between frames.
    veil: std::cell::RefCell<occlusion::Veil>,
}

/// What the scene buffers were built from: generation, selection, items a
/// dialog holds, feature being redefined, the look.
/// The flags: the light palette (the colour of edges in wireframe), and the
/// zebra view (the vertices carry exact surface normals).
type SceneKey = (
    u64,
    Vec<SelItem>,
    Vec<SelItem>,
    Option<FeatureId>,
    Look,
    bool,
    bool,
);

/// The settings the scene buffers depend on: the style, the colour of the
/// selection, and which of the finer meshes are there (finer/mod.rs).
type Look = (kangal_core::view_settings::RenderStyle, [u8; 3], u64);

/// Scene buffers kept between frames while the model and selection are unchanged.
#[derive(Default)]
struct GpuCache {
    key: Option<SceneKey>,
    faces: Arc<Vec<gpu::MeshVertex>>,
    /// Opaque faces of sheets, drawn from both sides.
    sheets: Arc<Vec<gpu::MeshVertex>>,
    /// Transparent faces, drawn after the opaque ones.
    clear: Arc<Vec<gpu::MeshVertex>>,
    edges: Arc<Vec<gpu::LineVertex>>,
    /// Curves of wire bodies.
    curves: Arc<Vec<gpu::LineVertex>>,
    preview: Arc<Vec<gpu::MeshVertex>>,
    preview_edges: Arc<Vec<gpu::LineVertex>>,
    preview_through: bool,
    /// The vertices of the model, where the style shows them.
    points: Arc<Vec<gpu::LineVertex>>,
    /// The outline of the cut, and the section it is of.
    outline: Arc<Vec<gpu::LineVertex>>,
    outlined: Option<kangal_core::view_settings::Section>,
    /// The bodies a section fills, and their fills in that one.
    closed: Vec<filled::Closed>,
    fills: gpu::Fills,
    /// The outlines of the round faces, and the camera they are seen from.
    contours: Arc<Vec<gpu::LineVertex>>,
    seen_from: Option<Camera>,
    bounds: Option<(DVec3, DVec3)>,
    /// The bodies that may be left out while the view moves.
    pieces: Vec<small::Piece>,
    /// The vertex normals of the shown solids. They depend on the shapes
    /// only: a new selection, or a change of another body, rebuilds the
    /// colours of the buffers, never these.
    normals: Vec<LitShape>,
    /// Where each body lies in the buffers, and what it looked like.
    again: again::Again,
}

/// The normals a shown solid is lit with: exact ones for the zebra view
/// (`tess::exact_vertex_normals`), else `shading::shading_normals`.
#[derive(Clone)]
struct LitShape {
    shape: Built,
    exact: bool,
    /// The finer mesh it is drawn with, in the place of its base, and in
    /// its own; without one it is drawn with the mesh it has.
    finer: Option<Arc<finer::Finer>>,
    placed: Option<Arc<finer::Placement>>,
    /// It stands as a plain block until its finer mesh is there; until then
    /// `placed` is that block.
    boxed: bool,
    /// The curves on its round faces.
    isos: (u8, Arc<Vec<[DVec3; 2]>>),
    normals: Arc<Vec<[DVec3; 3]>>,
    /// Where the outlines of its round faces can run, in a style that
    /// draws them.
    bends: Option<Arc<Vec<contour::Bend>>>,
}

/// A view rotation: free inside the rotation disc, a roll about the view axis
/// when it starts outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rotation {
    Free,
    Roll,
}

/// What the cursor points at in the 3D view.
#[derive(Clone, Debug, PartialEq)]
enum Pick {
    Feature(FeatureId),
    Sub(FeatureId, SubRef),
    /// An element of a sketch that is not being edited, while a command
    /// waits for one (Shaft's Axis).
    Element(FeatureId, ElementId),
    /// A part of an axis system, or an arrow of the part origin
    /// (features.md §18).
    Frame(kangal_core::reference::FrameRef),
}

/// The vertex buffers of the scene, built while the model is unchanged.
#[derive(Default)]
struct SceneBuffers {
    /// Opaque faces of solids (back faces culled).
    faces: Vec<gpu::MeshVertex>,
    /// Opaque faces of sheets (drawn from both sides).
    sheets: Vec<gpu::MeshVertex>,
    /// Transparent faces, drawn after the opaque ones with blending. A
    /// sheet's are pushed with both windings (that pipeline culls).
    clear: Vec<gpu::MeshVertex>,
    edges: Vec<gpu::LineVertex>,
    /// Curves of wires: drawn in every view mode.
    curves: Vec<gpu::LineVertex>,
    /// The colour of selected faces (`SELECTED` unless set).
    ink: Option<Color32>,
    /// Faces only hide: a selected one is tinted over them.
    hiding: bool,
    /// The layer of the body pushed next (`kangal_core::face_layers`).
    layer: u8,
}

impl Default for Viewport {
    fn default() -> Self {
        let cam = Camera {
            target: DVec3::ZERO,
            rot: looking(DVec3::new(-1.0, 1.0, 0.0), DVec3::new(-1.0, -1.0, 2.0)),
            scale: 3.0,
            eye: EYE_DISTANCE,
            perspective: false,
        };
        Viewport {
            cam,
            last_frame: None,
            goal: None,
            settle: false,
            saved: None,
            fitted: false,
            navigating: false,
            rect: Rect::ZERO,
            whole: Rect::ZERO,
            panes: Default::default(),
            history: Default::default(),
            covered: None,
            tree: None,
            finers: finer::Finers::default(),
            most_on_card: None,
            painted: plain::PAINTED,
            pixels: 1.0,
            gpu: None,
            compass_drag: None,
            placed: None,
            compass_base: false,
            compass_move: false,
            model_move: false,
            rotation: None,
            trap: None,
            carry: Default::default(),
            outline: Vec::new(),
            chooser: None,
            last_cursor: None,
            sketch_drag: None,
            comb: Default::default(),
            veil: Default::default(),
            label_drag: None,
            command_drag: false,
            handle_drag: None,
            grips: Default::default(),
            handle_base: DVec3::ZERO,
            handle_slow: false,
            handle_live: DVec3::ZERO,
            untaken_press: None,
            opened: None,
            press_elsewhere: None,
            second_of_outside: false,
            menu_dimension: None,
            menu_feature: None,
            menu_outline: None,
            menu_response: None,
            legend_rect: None,
        }
    }
}

/// The camera of a document that is not shown (docs/design/workspace.md):
/// it comes back when the document is active again.
#[derive(Clone, Copy)]
pub struct ViewMemory {
    cam: Camera,
    saved: Option<Camera>,
    fitted: bool,
}

impl Viewport {
    #[cfg(all(test, feature = "snapshots"))]
    pub fn gpu_enabled(&self) -> bool {
        self.gpu.is_some()
    }

    /// Draw with wgpu from now on (call once the GPU objects are registered).
    pub fn enable_gpu(&mut self) {
        self.gpu = Some(GpuCache::default());
        // A test looks at the frame it asked for.
        self.finers.at_once = cfg!(test);
    }

    /// Draw with the egui painter from now on (the GPU failed).
    pub fn disable_gpu(&mut self) {
        self.gpu = None;
    }

    /// The view goes on in another window, on another device and by another
    /// clock.
    pub fn leave_window(&mut self) {
        self.disable_gpu();
        self.press_elsewhere = None;
        self.history.rest();
    }

    /// Documents closed: the bodies and pictures of what is shown no more go.
    pub fn let_go_of_closed(&mut self, another: bool) {
        self.finers.let_go(another);
        self.draw_all_again();
        if another {
            self.last_frame = None;
            if let Some(cache) = &mut self.gpu {
                *cache = GpuCache::default();
            }
        }
    }

    /// What the status line says of the view, a key of the texts.
    pub fn word(&self) -> Option<&'static str> {
        self.finers.word().filter(|_| self.gpu.is_some())
    }

    /// How many bodies are held for drawing.
    #[cfg(test)]
    pub fn held_bodies(&self) -> usize {
        self.finers.held()
    }

    /// How many face and preview vertices the cached GPU scene holds, if
    /// the GPU path is on.
    #[cfg(test)]
    pub fn cached_scene(&self) -> Option<(usize, usize)> {
        self.gpu.as_ref().map(|c| {
            (
                c.faces.len() + c.sheets.len() + c.clear.len(),
                c.preview.len(),
            )
        })
    }

    /// The direction the camera looks in (world space).
    #[cfg(test)]
    pub fn view_direction(&self) -> DVec3 {
        self.cam.rot.inverse() * DVec3::NEG_Z
    }

    /// Tells the view which parts of it a floating window and the
    /// specification tree cover.
    pub fn set_covered(&mut self, window: Option<Rect>, tree: Option<Rect>) {
        self.covered = window.filter(|w| w.is_positive());
        self.tree = tree.filter(|t| t.is_positive());
    }

    /// The part of `rect` a reframe should use: the larger free strip left of
    /// or below the covering window, or all of `rect` when nothing covers it.
    fn free_rect(&self, rect: Rect) -> Rect {
        let Some(w) = self.covered.filter(|w| w.intersects(rect)) else {
            return rect;
        };
        let left = Rect::from_min_max(rect.min, egui::pos2(w.min.x.max(rect.min.x), rect.max.y));
        let below = Rect::from_min_max(egui::pos2(rect.min.x, w.max.y.min(rect.max.y)), rect.max);
        let area = |r: Rect| r.width().max(0.0) * r.height().max(0.0);
        let best = if area(left) >= area(below) {
            left
        } else {
            below
        };
        // A sliver is no place for a sketch: keep the whole view then.
        if best.width() < 0.25 * rect.width() || best.height() < 0.25 * rect.height() {
            rect
        } else {
            best
        }
    }

    /// The screen area of the 3D view (as of the last frame).
    pub fn rect(&self) -> Rect {
        self.whole
    }

    /// The area of the central view while something else fills it (the
    /// sheet canvas of a drawing), so the overlays keep their place.
    pub fn set_rect(&mut self, rect: Rect) {
        self.whole = rect;
        self.rect = rect;
    }

    /// The view's response and the feature of the contextual menu opened
    /// on the part, while it can be open (see `menu_feature`).
    pub fn feature_menu(&self) -> Option<(egui::Response, FeatureId)> {
        Some((self.menu_response.clone()?, self.menu_feature?))
    }

    /// The flat face the contextual menu was opened on.
    pub fn outline_menu(&self) -> Option<SelItem> {
        self.menu_outline.clone()
    }

    /// Where the colour scale is, while one is shown (GUI tests).
    #[cfg(test)]
    pub fn legend_rect(&self) -> Option<Rect> {
        self.legend_rect
    }

    /// What a click at `pos` would pick, as text (GUI tests).
    #[cfg(test)]
    pub fn pick_text(&self, session: &Session, pos: Pos2) -> String {
        format!("{:?}", self.pick(session, self.rect.center(), pos))
    }

    /// Zooms the camera by `k` about the view's centre (GUI tests).
    #[cfg(test)]
    pub fn zoom_for_tests(&mut self, k: f64) {
        self.cam.scale *= k;
        self.goal = None;
    }

    /// Where a world point currently appears on screen.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn screen_of(&self, p: DVec3) -> Pos2 {
        self.cam.project(self.rect.center(), p).0
    }
}

#[cfg(test)]
pub(crate) mod tests;

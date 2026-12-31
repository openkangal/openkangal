// SPDX-License-Identifier: AGPL-3.0-or-later
//! View modes, display and grid settings, and what a command draws over the
//! view.

use glam::DVec2;

/// How solids are drawn (the view modes).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ViewMode {
    /// Shaded faces, no edges.
    Shading,
    /// Shaded faces with their edges.
    #[default]
    ShadingWithEdges,
    /// Shaded faces with edges; edges behind faces drawn faintly.
    HiddenEdges,
    /// Edges only, all of them visible.
    Wireframe,
    /// Shaded faces, no edges, in the colours of their materials
    /// (Shading with Material): a face without a graphic colour of
    /// its own takes its body's material colour, else the part's.
    ShadingWithMaterial,
    /// Shaded faces with the edges where they meet at an angle only.
    ShadingSharpEdges,
    /// Edges only; those behind faces are not drawn.
    HiddenLinesRemoved,
    /// Shaded faces in the colours of their materials, with edges.
    MaterialWithEdges,
    /// The user's own style (`ViewSettings::custom`).
    Custom,
}

/// How the 3D view shows the model. Part of the session, not the document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Display {
    pub mode: ViewMode,
    /// Perspective projection instead of parallel (the render style).
    pub perspective: bool,
    /// The specification tree is shown (View > Specifications, F3).
    pub tree: bool,
    /// Swap Visible Space: the view shows the hidden elements (the no-show
    /// space) instead of the shown ones. Session state, never stored; the
    /// one rule that uses it is `Session::is_shown`.
    pub swapped: bool,
    /// Zebra stripes on the faces (the reflection-line analysis); a view
    /// setting, never stored.
    pub zebra: bool,
    /// Curvature combs on the selected curves, sketch elements and edges.
    pub curvature_comb: bool,
    /// The mouse and the arrow keys move the viewer through the model
    /// (command `view_fly`); a view setting, never stored.
    pub fly: bool,
}

impl Default for Display {
    fn default() -> Self {
        Display {
            mode: ViewMode::default(),
            perspective: false,
            tree: true,
            swapped: false,
            zebra: false,
            curvature_comb: false,
            fly: false,
        }
    }
}

impl Display {
    const MODES: [(&'static str, ViewMode); 9] = [
        ("view_shading", ViewMode::Shading),
        ("view_shading_edges", ViewMode::ShadingWithEdges),
        ("view_hidden_edges", ViewMode::HiddenEdges),
        ("view_wireframe", ViewMode::Wireframe),
        ("view_shading_material", ViewMode::ShadingWithMaterial),
        ("view_shading_sharp", ViewMode::ShadingSharpEdges),
        ("view_hidden_removed", ViewMode::HiddenLinesRemoved),
        ("view_material_edges", ViewMode::MaterialWithEdges),
        ("view_custom", ViewMode::Custom),
    ];

    /// Is the display command `id` the current choice? `None` if `id` is not a
    /// display command.
    pub fn checked(&self, id: &str) -> Option<bool> {
        match id {
            "view_perspective" => Some(self.perspective),
            "view_parallel" => Some(!self.perspective),
            "view_specifications" => Some(self.tree),
            "swap_visible_space" => Some(self.swapped),
            "view_zebra" => Some(self.zebra),
            "view_curvature_comb" => Some(self.curvature_comb),
            "view_fly" => Some(self.fly),
            _ => Self::MODES
                .iter()
                .find(|(key, _)| *key == id)
                .map(|(_, mode)| *mode == self.mode),
        }
    }

    /// Carries out the display command `id`; returns false if it is not one.
    pub fn apply(&mut self, id: &str) -> bool {
        match id {
            "view_perspective" => self.perspective = true,
            "view_parallel" => self.perspective = false,
            "view_specifications" => self.tree = !self.tree,
            "swap_visible_space" => self.swapped = !self.swapped,
            "view_zebra" => self.zebra = !self.zebra,
            "view_curvature_comb" => self.curvature_comb = !self.curvature_comb,
            "view_fly" => {
                self.fly = !self.fly;
                // Between parallel sight lines nothing comes nearer.
                self.perspective |= self.fly;
            }
            _ => match Self::MODES.iter().find(|(key, _)| *key == id) {
                Some((_, mode)) => self.mode = *mode,
                None => return false,
            },
        }
        true
    }
}

/// How the bodies around the sketch being edited are drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BodiesInSketch {
    #[default]
    Full,
    /// See-through, so that the lines of the sketch stand out.
    Pale,
    Hidden,
}

impl BodiesInSketch {
    /// What is left of the opacity of a pale body, percent.
    pub const PALE: u8 = 25;

    /// `to`, or back to full where it is on already.
    fn switched(self, to: BodiesInSketch) -> BodiesInSketch {
        match self == to {
            true => BodiesInSketch::Full,
            false => to,
        }
    }
}

/// Sketcher grid and snapping settings (the Sketcher options and the
/// Sketch Tools toolbar). Part of the session, not the document.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridSettings {
    /// The grid is drawn (command `grid_display`).
    pub display: bool,
    /// Indicated points snap to grid intersections as well as to existing points
    /// (command `snap_to_point`).
    pub snap: bool,
    /// Indicated points snap to the edges and corners of the solid that lie
    /// in the sketch plane; the snap only places the point (command
    /// `snap_3d`, sketch-projection.md, auto-constraints.md).
    pub snap_3d: bool,
    /// The Geometrical Constraints toggle: the creation tools make the
    /// geometric constraints they detect or that hold a shape together. Off,
    /// they make none (command `geometrical_constraints`).
    pub geometric: bool,
    /// The Dimensional Constraints toggle: a value typed in a
    /// creation tool's value fields becomes a dimension. Off, the geometry
    /// takes the value with no dimension (command
    /// `dimensional_constraints`).
    pub dimensional: bool,
    /// The symbols of the geometric constraints are drawn (command
    /// `show_geometrical`).
    pub show_geometric: bool,
    /// The dimensions are drawn (command `show_dimensional`).
    pub show_dimensional: bool,
    /// What lies in front of the sketch plane is cut away from the picture
    /// (command `cut_part_by_sketch`).
    pub cut_part: bool,
    /// How the bodies look while a sketch is edited (commands
    /// `pale_part_in_sketch` and `hide_part_in_sketch`); never stored.
    pub bodies: BodiesInSketch,
    /// Distance between the main lines, mm.
    pub primary: f64,
    /// Divisions of the primary spacing; `primary / graduations` is the snap step.
    pub graduations: u32,
}

impl Default for GridSettings {
    fn default() -> Self {
        GridSettings {
            display: true,
            snap: true,
            // SmartPick finds the sketch's own elements only; snapping
            // to the solid is an option.
            snap_3d: false,
            geometric: true,
            dimensional: true,
            show_geometric: true,
            show_dimensional: true,
            cut_part: false,
            bodies: BodiesInSketch::Full,
            primary: 100.0,
            graduations: 10,
        }
    }
}

impl GridSettings {
    /// Thinnest spacing, in pixels, at which grid lines are still drawn.
    pub const MIN_PIXELS: f64 = 7.0;

    /// The snap step, mm.
    pub fn step(&self) -> f64 {
        self.primary / f64::from(self.graduations.max(1))
    }

    /// The distance between drawn lines at `scale` pixels per mm: the snap step,
    /// or, when that would be denser than [`Self::MIN_PIXELS`], the next coarser
    /// multiple (every graduations-th line, then every one of those, ...).
    /// Snapping keeps using [`Self::step`].
    pub fn drawn_step(&self, scale: f64) -> f64 {
        let factor = if self.graduations > 1 {
            f64::from(self.graduations)
        } else {
            10.0
        };
        let mut step = self.step();
        while step * scale < Self::MIN_PIXELS && step < 1.0e9 {
            step *= factor;
        }
        step
    }

    /// The grid intersection nearest to `p`.
    pub fn nearest(&self, p: DVec2) -> DVec2 {
        let step = self.step();
        DVec2::new((p.x / step).round() * step, (p.y / step).round() * step)
    }

    /// Is the settings command `id` on? `None` if it is not one.
    pub fn checked(&self, id: &str) -> Option<bool> {
        match id {
            "snap_to_point" => Some(self.snap),
            "grid_display" => Some(self.display),
            "snap_3d" => Some(self.snap_3d),
            "geometrical_constraints" => Some(self.geometric),
            "dimensional_constraints" => Some(self.dimensional),
            "show_geometrical" => Some(self.show_geometric),
            "show_dimensional" => Some(self.show_dimensional),
            "cut_part_by_sketch" => Some(self.cut_part),
            "pale_part_in_sketch" => Some(self.bodies == BodiesInSketch::Pale),
            "hide_part_in_sketch" => Some(self.bodies == BodiesInSketch::Hidden),
            _ => None,
        }
    }

    /// Carries out the settings command `id`; returns false if it is not one.
    pub fn apply(&mut self, id: &str) -> bool {
        match id {
            "snap_to_point" => self.snap = !self.snap,
            "grid_display" => self.display = !self.display,
            "snap_3d" => self.snap_3d = !self.snap_3d,
            "geometrical_constraints" => self.geometric = !self.geometric,
            "dimensional_constraints" => self.dimensional = !self.dimensional,
            "show_geometrical" => self.show_geometric = !self.show_geometric,
            "show_dimensional" => self.show_dimensional = !self.show_dimensional,
            "cut_part_by_sketch" => self.cut_part = !self.cut_part,
            "pale_part_in_sketch" => self.bodies = self.bodies.switched(BodiesInSketch::Pale),
            "hide_part_in_sketch" => self.bodies = self.bodies.switched(BodiesInSketch::Hidden),
            _ => return false,
        }
        true
    }
}

/// A constraint a Sketcher creation tool will add if the point is indicated
/// where the cursor is now (SmartPick): its symbol is shown beside the
/// cursor while drawing. Front ends draw the symbol the way they draw the
/// constraint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hint {
    Horizontal,
    Vertical,
    Parallel,
    Perpendicular,
    Tangent,
}

/// A triangle with a colour at each corner.
pub type Shaded = ([glam::DVec3; 3], [[u8; 3]; 3]);

/// Temporary drawing in the 3D view while a command runs (the closest points
/// and the distance of Measure Between): points, segments and text labels in
/// model coordinates. The core describes it; front ends draw it on top of the
/// model and never compute it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overlay {
    pub points: Vec<glam::DVec3>,
    pub lines: Vec<[glam::DVec3; 2]>,
    /// Text drawn beside a point.
    pub labels: Vec<(glam::DVec3, String)>,
    /// Segments of a cosmetic curve (the helix of a Thread/Tap): drawn as
    /// plain thin lines, without the end ticks of `lines`.
    pub curves: Vec<[glam::DVec3; 2]>,
    /// Points the user can click in the view (a pattern's instances, to
    /// remove or restore one): drawn as rings; a click goes to
    /// `Session::click_handle` with the index into this list.
    pub handles: Vec<glam::DVec3>,
    /// Triangles shaded by a colour per corner (a surface analysis: draft,
    /// curvature), drawn over the model as they are, translucent; those of
    /// a preview that stands for its body are the surface of that body.
    /// Shared: a front end asks for the overlay several times a frame.
    pub shaded: std::sync::Arc<Vec<Shaded>>,
    /// Segments in their own colour (a porcupine of curvature, the gaps of
    /// a connection check), without end ticks.
    pub coloured: Vec<([glam::DVec3; 2], [u8; 3])>,
    /// Symbols on the faces of an analysed part, drawn as the kept ones
    /// are (`Session::analysis_symbols`).
    pub symbols: Vec<Symbol>,
    /// What the colours of `shaded` stand for. It belongs to the view, not
    /// to the model: front ends draw it at the view's edge and keep the
    /// model clear of it.
    pub legend: Option<Legend>,
}

/// Shapes a command draws instead of the document's (`Command::scene`): two
/// revisions over each other.
#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub shapes: Vec<crate::build::Shape>,
    /// For every shape the looks of its faces, in order; one for a mesh.
    pub looks: Vec<Vec<crate::graphics::FaceLook>>,
    /// The looks of the curves of each shape.
    pub lines: Vec<crate::graphics::LineLook>,
}

/// A colour scale.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Legend {
    /// What it measures and the unit: `Von Mises stress (MPa)`.
    pub title: String,
    /// The colours, from the smallest value up.
    pub bands: Vec<[u8; 3]>,
    /// The value at each border of a band, from the smallest up: one more
    /// than there are bands.
    pub labels: Vec<String>,
}

/// What a symbol stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SymbolKind {
    Restraint,
    Load,
}

/// A restraint or load drawn on its faces.
#[derive(Clone, Debug, PartialEq)]
pub struct Symbol {
    /// What a click on it selects; `None` while it is being made.
    pub item: Option<crate::doc::FeatureId>,
    pub kind: SymbolKind,
    pub lines: Vec<[glam::DVec3; 2]>,
}

impl Overlay {
    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
            && self.lines.is_empty()
            && self.labels.is_empty()
            && self.curves.is_empty()
            && self.handles.is_empty()
            && self.shaded.is_empty()
            && self.coloured.is_empty()
            && self.symbols.is_empty()
            && self.legend.is_none()
    }
}

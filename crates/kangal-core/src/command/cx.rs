// SPDX-License-Identifier: AGPL-3.0-or-later
//! The context of a command: the document, its build, the selection and the
//! settings it may read and change.

use super::{Display, FileRequest, GridSettings, SelItem, SelectionFilter, TrapMode, ViewRequest};
use crate::build::{self, Build};
use crate::doc::{Document, FeatureId};
use crate::naming::{FaceName, SubName};
use crate::sketch::{ConstraintId, ElementId, Ref, Support};
use crate::workbench::WorkbenchId;
use glam::DVec2;
use kangal_kernel::geom::Plane;

/// Everything a command may read and change.
pub struct Cx {
    /// No document is open: `doc` is empty and stands in for one.
    pub without_document: bool,
    pub doc: Document,
    /// Why this document refuses edits (an i18n key such as
    /// `read_only_file`), or `None` when it is editable
    /// (docs/design/file-management.md, "Read-only documents").
    pub read_only: Option<&'static str>,
    /// What the file management dialogs list and ask for (the workspace
    /// fills and empties it, docs/design/file-management.md).
    pub files: crate::file_management::Bridge,
    /// What the Data dialogs list and ask for (docs/design/vault.md).
    pub vault: crate::vault_bridge::Bridge,
    /// What the dialogs that compare shapes list and ask for
    /// (docs/design/shape-compare.md).
    pub compare: crate::compare_bridge::Bridge,
    /// What File > All Drawings lists, asks for and gets
    /// (docs/design/hand-over.md).
    pub drawings_out: crate::drawings_out::Bridge,
    /// The STEP file of a product a dialog works on, and what it asks for
    /// (product_file.rs).
    pub product_file: crate::product_file::Bridge,
    /// The sizes Tolerance Chain asks the workspace to try, and what came of them
    /// (chain_bridge.rs).
    pub chain: crate::chain_bridge::Bridge,
    /// What Files for the Cutter lists, asks for and gets
    /// (docs/design/sheet-order.md).
    pub sheet_order: crate::sheet_order::Bridge,
    /// The result of the last update of `doc`.
    pub build: Build,
    pub selection: Vec<SelItem>,
    /// What the running command's dialog holds in its selection boxes, drawn
    /// highlighted like a selection (`Command::held`); the session keeps it
    /// current.
    pub held: Vec<SelItem>,
    pub workbench: WorkbenchId,
    /// The sketch being edited while in the Sketcher workbench.
    pub active_sketch: Option<FeatureId>,
    /// The workbench the Sketcher was entered from, which Exit Workbench
    /// returns to. Runtime only.
    pub sketch_caller: Option<WorkbenchId>,
    /// A sketch to open once the update has made its plane (`enter_sketch`).
    pub sketch_to_enter: Option<FeatureId>,
    /// Camera changes for the front end, oldest first; it applies them in
    /// order and empties the list (`Cx::request_view`). A list, so that two
    /// requests made before the front end draws again (entering a sketch and
    /// fitting to it, opening a document and entering a sketch) are both kept.
    pub view_requests: Vec<ViewRequest>,
    pub file_request: Option<FileRequest>,
    /// The script of a plugin's command, to run once its dialog has closed
    /// (docs/design/plugins.md): the program runs it, never a replay, for the
    /// journal has what it did.
    pub script: Option<crate::plugin_script::ScriptCall>,
    pub filter: SelectionFilter,
    /// While a command handles an indicated point: the sketch point it snapped
    /// to, if any (for auto-constraints).
    pub snapped: Option<Ref>,
    /// While a command handles an indicated point: what the user aimed the
    /// segment at (`Command::run_from`); the point is where that puts it.
    pub aim: Option<super::Aim>,
    /// While a command handles an indicated point: how far (sketch units) a
    /// click still counts as being on a curve. Zero for exact coordinates.
    pub pick_tol: f64,
    /// While a command handles a pick from the 3D view: the model point
    /// under the cursor on the picked object, when the front end gave one
    /// (`Session::click_at`, `Session::click_sub_at`). Hole places itself
    /// there.
    pub pick_at: Option<glam::DVec3>,
    /// The role new sketch elements get (Sketch Tools: standard, construction,
    /// axis).
    pub element_mode: crate::sketch::ElementRole,
    pub trap: TrapMode,
    /// How the user selects: the trap's outline, the scope, what is
    /// isolated, and the values the settings window shows (selecting/).
    pub selecting: crate::selecting::Selecting,
    pub display: Display,
    /// How the view looks and behaves (docs/design/view-display.md): the
    /// user's, carried by the active session like the options.
    pub view: crate::view_settings::ViewSettings,
    /// Where the view looks from now, as the front end reports it every
    /// frame; `None` without one (an agent, a test of the core).
    pub camera: Option<crate::view_settings::CameraState>,
    /// The note on the part whose window is open: the window draws it.
    pub noting: Option<u32>,
    /// Sketcher grid and point snapping.
    pub grid: GridSettings,
    /// The front end should scroll the specification tree to this feature and
    /// expand the branches above it (Center Graph). Taken by the front end.
    pub tree_focus: Option<FeatureId>,
    /// A command asks the session to start another one as soon as it has
    /// finished (Pad's "Analyse sketch" starts Sketch Analysis).
    pub follow_up: Option<&'static str>,
    /// The name of the file the document was opened from or saved to (File >
    /// Properties shows it); `None` while it has none.
    pub file_name: Option<String>,
    /// What tools remember between runs while the session lives (the last
    /// settings the user chose).
    pub memory: ToolMemory,
    /// The user's options (Tools > Options); the session applies a change.
    pub options: crate::options::Options,
    /// What Copy took (features.md §15): the workspace's, carried by the
    /// active session (docs/design/workspace.md); New and Open keep it. Not
    /// the system clipboard.
    pub clipboard: crate::tree_ops::Clipboard,
    /// The dialog row the front end should put the keyboard focus in once
    /// (Rename opens Properties on its Name row). Taken by the front end.
    pub field_focus: Option<&'static str>,
    /// The dialog row whose formula line the front end opens once (Edit
    /// formula on a dimension's menu). Taken by the front end.
    pub formula_open: Option<&'static str>,
    /// The feature the last OK of a feature dialog wrote (`feature::
    /// commit`): the formulas typed into its rows go onto its numbers
    /// (parameters.md §4).
    pub committed: Option<FeatureId>,
    /// A live field is being passed on with Tab (`Session::set_live_held`):
    /// the value locks, but the point is not placed even when the locked
    /// values determine it; Enter (or a click) places it.
    pub live_hold: bool,
    /// The compass placed on components (compass.rs); `None` while it is
    /// in the corner of the view.
    pub compass: Option<crate::compass::Placed>,
    /// A product's constraints as they stand (asm_constraint.rs).
    pub constraints: crate::asm_constraint::Live,
    /// The 3D documents a drawing's views show (drawing_source.rs); the
    /// workspace keeps it current while a drawing is open.
    pub drawing: crate::drawing_source::Sources,
    /// A DXF or SVG file read for Insert DXF or SVG, which takes it: its
    /// name and its curves.
    pub sketch_file: Option<(String, crate::import::drawn::Drawn)>,
    /// The part of an analysis and its last result (analysis_source.rs);
    /// the workspace keeps the part current.
    pub analysis: crate::analysis_source::Sources,
    /// The analyses a design graph names (graph_source.rs); the workspace
    /// keeps them current.
    pub graph: crate::graph_source::Sources,
    /// The computations that go on beside the work (runs/): one list for all
    /// open documents.
    pub runs: crate::runs::Runs,
    /// A note a command leaves for the status bar when it finishes: the
    /// i18n key of a text with one `{}`, and what fills it (the mesh bodies
    /// a STEP export left out). The session shows it (`status_text`).
    pub note: Option<(&'static str, String)>,
    /// File > Export in a product: the workspace writes the whole assembly
    /// with these options (`Workspace::take_file_request`).
    pub assembly_export: Option<super::AssemblyExport>,
    /// The user's material library (materials.md): the workspace's, carried
    /// by the active session like the clipboard; the front end loads and
    /// stores it (`Session::take_material_library_change`).
    pub library: crate::material::Library,
    /// What is known of design tables' linked files and violated checks.
    pub knowledge: super::KnowledgeState,
}

/// A first click carried over a switch of mode: where, what it stands for
/// ("corner", "center", "start", ...) and the sketch point it snapped to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Carried {
    pub role: &'static str,
    pub p: DVec2,
    pub snap: Option<Ref>,
}

/// The last settings of tools that keep them from one run to the next
/// (`Command::remember` writes, `command::create` reads).
#[derive(Clone, Debug, PartialEq)]
pub struct ToolMemory {
    /// Polygon: the number of sides.
    pub polygon_sides: usize,
    /// Polygon: the second click is the middle of a side, not a corner.
    pub polygon_circumscribed: bool,
    /// Hole: the values of the last confirmed hole (no positioning sketch,
    /// no reference), the next Hole dialog starts with them.
    pub hole: Option<crate::doc::Hole>,
    /// Measure Between: the selection modes used last (first, second).
    pub measure_selection: [crate::measure::Selection; 2],
    /// Chamfer (sketch): the mode used last (`corner::CHAMFER_MODES`).
    pub chamfer_mode: usize,
    /// Chamfer (sketch): the trim mode used last (`corner::TRIM_MODES`).
    pub chamfer_trim: usize,
    /// Corner: the trim mode used last (`corner::TRIM_MODES`).
    pub corner_trim: usize,
    /// Trim: the mode used last (`trim::TRIM_MODES`).
    pub trim_mode: usize,
    /// Quick Trim: the mode used last (`trim::QUICK_MODES`).
    pub quick_trim_mode: usize,
    /// Infinite Line: the kind used last (horizontal, vertical, two points).
    pub infinite_line_kind: usize,
    /// Spline: control points instead of points on the curve, and their
    /// degree.
    pub spline_control: bool,
    pub spline_degree: u32,
    /// Corner and Chamfer (sketch): go on with the same size.
    pub corner_repeat: bool,
    /// The tools of rectangles: the radius of their corners; 0: sharp.
    pub rectangle_radius: f64,
    /// Line: its first point is its middle.
    pub line_symmetric: bool,
    /// Constraint: circles are measured from their centre, near or far side.
    pub circle_side: usize,
    /// Sketch: what the plane is taken from, whether the view turns to the
    /// sketch.
    pub sketch_opening: SketchOpening,
    /// Multi Instantiation: the values Fast Multi Instantiation uses
    /// (Define Multi Instantiation's "Define as default").
    pub multi_instantiation: crate::asm_requests::MultiSettings,
    /// Export: the settings of the last file written.
    pub export: Option<crate::export::ExportSettings>,
    /// Drafting: how the last dimensions and views were dressed.
    pub drafting: crate::drawing_view_look::DraftingMemory,
    /// The templates saved or read from a file since the program started:
    /// they can be inserted in every open part.
    pub templates: Vec<crate::template::TemplateSource>,
    /// The study templates saved or read from a file since the program
    /// started: every open analysis is offered them.
    pub study_templates: Vec<crate::analysis::StudyTemplate>,
    /// The user's own part files, as last read from their folder.
    pub own_parts: crate::own_parts::OwnParts,
    /// The user's own blocks of graphs, as last read from their folder.
    pub block_library: crate::block_library::Library,
    /// The More section as the user left it, by command.
    pub more: std::collections::BTreeMap<&'static str, bool>,
    /// The dialog rows commands keep, by command: key, value and text.
    pub rows:
        std::collections::BTreeMap<&'static str, Vec<(&'static str, super::FieldValue, String)>>,
}

/// How the Sketch command opens a sketch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SketchOpening {
    /// `sketch::PLANES`: a plane or face, two lines, ...
    pub plane: usize,
    pub turn_view: bool,
}

impl Default for SketchOpening {
    fn default() -> Self {
        SketchOpening {
            plane: 0,
            turn_view: true,
        }
    }
}

impl Default for ToolMemory {
    fn default() -> Self {
        ToolMemory {
            polygon_sides: 6,
            polygon_circumscribed: false,
            hole: None,
            templates: Vec::new(),
            study_templates: Vec::new(),
            own_parts: Default::default(),
            block_library: Default::default(),
            measure_selection: [crate::measure::Selection::Any; 2],
            chamfer_mode: 0,
            chamfer_trim: 0,
            corner_trim: 0,
            trim_mode: 0,
            quick_trim_mode: 0,
            infinite_line_kind: 0,
            spline_control: false,
            spline_degree: 3,
            corner_repeat: false,
            rectangle_radius: 0.0,
            line_symmetric: false,
            circle_side: 0,
            sketch_opening: SketchOpening::default(),
            multi_instantiation: Default::default(),
            export: None,
            drafting: Default::default(),
            more: Default::default(),
            rows: Default::default(),
        }
    }
}

impl super::ModelCx for Cx {
    fn doc(&self) -> &Document {
        &self.doc
    }

    fn build(&self) -> &Build {
        &self.build
    }

    fn active_sketch(&self) -> Option<FeatureId> {
        self.active_sketch
    }

    fn constraints(&self) -> &crate::asm_constraint::Live {
        &self.constraints
    }
}

impl Cx {
    /// What of the solids is drawn: the style of the view mode.
    pub fn render_style(&self) -> crate::view_settings::RenderStyle {
        crate::view_settings::RenderStyle::of(self.display.mode, self.view.custom)
    }

    /// The plane of a sketch, as of the last update.
    pub fn sketch_plane(&self, sketch: FeatureId) -> Option<Plane> {
        build::sketch_plane(&self.doc, &self.build, sketch).ok()
    }

    /// The plane of a face, if the face exists and is planar.
    pub fn face_plane(&self, face: &FaceName) -> Option<Plane> {
        build::support_plane(&self.doc, &self.build, &Support::Face(*face)).ok()
    }

    /// The plane a selected object stands for: a plane, a sketch's plane or a
    /// planar face.
    pub fn plane_of(&self, item: &SelItem) -> Option<Plane> {
        match item {
            SelItem::Feature(id) => crate::reference::plane_feature(&self.doc, &self.build, *id)
                .ok()
                .or_else(|| self.sketch_plane(*id)),
            SelItem::Sub {
                name: SubName::Face(face),
                ..
            } => self.face_plane(face),
            SelItem::Frame(frame) => {
                crate::reference::frame_plane(&self.doc, &self.build, *frame).ok()
            }
            _ => None,
        }
    }

    /// Features that are selected, directly or through one of their faces,
    /// edges or vertices; each once, in selection order.
    pub fn selected_features(&self) -> impl Iterator<Item = FeatureId> + '_ {
        let mut seen = Vec::new();
        self.selection
            .iter()
            .filter_map(|s| match s {
                SelItem::Feature(id) | SelItem::Sub { feature: id, .. } => Some(*id),
                SelItem::Element { .. }
                | SelItem::Point { .. }
                | SelItem::Constraint { .. }
                | SelItem::Frame(_) => None,
            })
            .filter(move |id| {
                let new = !seen.contains(id);
                seen.push(*id);
                new
            })
    }

    /// The selected faces, edges and vertices of `feature`.
    pub fn selected_subs(&self, feature: FeatureId) -> Vec<&SubName> {
        self.selection
            .iter()
            .filter_map(|s| match s {
                SelItem::Sub { feature: f, name } if *f == feature => Some(name),
                _ => None,
            })
            .collect()
    }

    /// What is drawn highlighted: the selection and what the dialog holds.
    pub fn lit(&self) -> impl Iterator<Item = &SelItem> {
        self.selection.iter().chain(&self.held)
    }

    /// The selected faces, edges and vertices that lie on `shape` (whatever
    /// feature they belong to), as they are now.
    pub fn selected_on(&self, shape: &build::Shape) -> Vec<crate::naming::SubRef> {
        self.lit()
            .filter_map(|s| match s {
                SelItem::Sub { feature, name }
                    if self
                        .build
                        .shape(*feature)
                        .is_some_and(|sh| sh.feature == shape.feature) =>
                {
                    shape.resolve(name).ok()
                }
                _ => None,
            })
            .collect()
    }

    /// Faces of `shape` drawn highlighted: the selected faces and every face
    /// of a selected pad or pocket (the tree highlights a feature that way).
    pub fn highlighted_faces(&self, shape: &build::Shape) -> Vec<usize> {
        let mut faces: Vec<usize> = self
            .selected_on(shape)
            .into_iter()
            .filter_map(|sub| match sub {
                crate::naming::SubRef::Face(f) => Some(f),
                _ => None,
            })
            .collect();
        for item in self.lit() {
            if let SelItem::Feature(id) = item {
                if *id != shape.feature {
                    faces.extend(shape.faces_of(*id));
                }
            }
        }
        faces.sort_unstable();
        faces.dedup();
        faces
    }

    /// Is the feature, or a face, edge or vertex of it, selected?
    pub fn involves(&self, id: FeatureId) -> bool {
        self.selected_features().any(|f| f == id)
    }

    /// The selected elements of `sketch`.
    pub fn selected_elements(&self, sketch: FeatureId) -> Vec<ElementId> {
        self.lit()
            .filter_map(|s| match s {
                SelItem::Element { sketch: s, id } if *s == sketch => Some(*id),
                _ => None,
            })
            .collect()
    }

    /// The selected curves and points of `sketch` as constraint references, in
    /// selection order.
    pub fn selected_refs(&self, sketch: FeatureId) -> Vec<Ref> {
        self.selection
            .iter()
            .filter_map(|s| match s {
                SelItem::Element { sketch: s, id } if *s == sketch => Some(Ref::curve(*id)),
                SelItem::Point { sketch: s, at } if *s == sketch => Some(*at),
                _ => None,
            })
            .collect()
    }

    /// The selected constraints of `sketch`.
    pub fn selected_constraints(&self, sketch: FeatureId) -> Vec<ConstraintId> {
        self.selection
            .iter()
            .filter_map(|s| match s {
                SelItem::Constraint { sketch: s, id } if *s == sketch => Some(*id),
                _ => None,
            })
            .collect()
    }

    /// Is the feature itself (not one of its faces, edges or vertices) selected?
    pub fn is_selected(&self, id: FeatureId) -> bool {
        self.selection.contains(&SelItem::Feature(id))
    }

    pub fn select_only(&mut self, id: FeatureId) {
        self.selection = vec![SelItem::Feature(id)];
    }

    pub fn select_only_item(&mut self, item: SelItem) {
        self.selection = vec![item];
    }

    /// Switches to the Sketcher workbench on `sketch`, looking normal to its plane.
    pub fn enter_sketch(&mut self, sketch: FeatureId) {
        self.sketch_to_enter = None;
        let Some(plane) = self.sketch_plane(sketch) else {
            // Its plane was made just now: the update opens the sketch.
            self.sketch_to_enter = Some(sketch);
            return;
        };
        // The 3D view to come back to; switching from one sketch to another
        // keeps the one from before the first.
        if self.active_sketch.is_none() {
            self.request_view(ViewRequest::Save);
            if self.workbench != WorkbenchId::Sketcher {
                self.sketch_caller = Some(self.workbench);
            }
        }
        self.active_sketch = Some(sketch);
        self.workbench = WorkbenchId::Sketcher;
        self.selection.clear();
        if self.memory.sketch_opening.turn_view {
            self.request_view(ViewRequest::NormalTo(plane));
        }
    }

    /// Asks the front end for a camera change (after the ones asked before).
    pub fn request_view(&mut self, request: ViewRequest) {
        self.view_requests.push(request);
    }

    /// The last camera change asked for and not yet carried out.
    pub fn last_view_request(&self) -> Option<ViewRequest> {
        self.view_requests.last().copied()
    }

    /// Back to the workbench the sketch was entered from (Part Design
    /// when none is known); the sketch stays selected, ready for Pad.
    pub fn exit_sketch(&mut self) {
        if let Some(sketch) = self.active_sketch.take() {
            self.select_only(sketch);
            self.request_view(ViewRequest::Restore);
        }
        self.workbench = self.sketch_caller.take().unwrap_or(WorkbenchId::PartDesign);
    }
}

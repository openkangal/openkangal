// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Generative Texture dialogs (docs/design/implicit-core.md §11):
//! Shell Field, TPMS Fill, Lattice Fill, Field Boolean and Implicit Graph
//! make an implicit body ([`ImplicitBody`]); Convert to Mesh meshes one for export
//! ([`MeshConversion`]); Bake copies a result into a static mesh.
//!
//! Every dialog opens at once with its pick boxes; a click in the view or
//! the tree fills the active box, a second click on the same object takes
//! it out. An empty box is never an error: the note says what is missing
//! and OK refuses with it. Every implicit dialog has an Expression row: the
//! expression as JSON, its parameters under `"params"`. Typing one there
//! makes the feature a Graph; a document that does not read is refused
//! with the reader's words in the note.
//!
//! The fills have a Grading section (§12): the wall (or strut radius)
//! constant, linear along a direction (its box: a plane, a line, an axis;
//! empty: the part's Z) or by the distance from faces of the input body
//! (its box), and a TPMS's cell constant or linear.

use super::feature::{self, Outcome};
use crate::body::{Detail, Failure};
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem,
};
use crate::commands::graph_text::{graph_text, read_graph_text};
use crate::doc::{FeatureId, FeatureKind};
use crate::i18n::Lang;
use crate::implicit::{
    FieldOp, Generator, Grade, ImplicitBody, Lattice, MeshConversion, MeshMethod, Param,
    SurfacePattern, TextureMap, Tpms,
};
use crate::naming::SubName;
use crate::surface_texture::IMAGE_ROW;
use kangal_kernel::geom::Mesh;

#[path = "gen_texture_grid.rs"]
mod grid;
#[path = "gen_texture_infill.rs"]
pub mod infill;
#[path = "gen_texture_placement.rs"]
mod placement;
#[path = "gen_texture_rule.rs"]
pub mod rule;
#[path = "gen_texture_surface.rs"]
mod surface;

/// The first input box (the body filled, shelled or combined).
pub const INPUT: &str = "f_gt_input";
/// The second input of a Field Boolean or a Graph.
pub const INPUT2: &str = "f_gt_input2";
pub const TYPE: &str = "f_gt_type";
pub const THICKNESS: &str = "f_gt_thickness";
pub const OFFSET: &str = "f_gt_offset";
pub const CELL: &str = "f_gt_cell";
pub const WALL: &str = "f_gt_wall";
pub const SKIN: &str = "f_gt_skin";
pub const BLEND: &str = "f_gt_blend";
pub const PREVIEW_CELL: &str = "f_gt_preview_cell";
/// The expression as JSON text (an Edit row).
pub const GRAPH: &str = "f_gt_graph";
pub const SOURCE: &str = "f_gt_source";
pub const TOLERANCE: &str = "f_gt_tolerance";
pub const METHOD: &str = "f_gt_method";
pub const TRIANGLES: &str = "f_gt_triangles";
pub const VOLUME: &str = "f_gt_volume";
pub const CLOSED: &str = "f_gt_closed";
const NOTE: &str = "f_gt_state";
/// The strut radius of a lattice.
pub const RADIUS: &str = "f_gt_radius";
/// The Grading section.
pub const GRADING: &str = "f_gt_grading";
/// How the wall or strut radius changes ([`GRADES`]).
pub const GRADE: &str = "f_gt_grade";
/// How a TPMS's cell changes ([`CELL_GRADES`]).
pub const CELL_GRADE: &str = "f_gt_cell_grade";
/// The grading direction box (empty: the part's Z).
pub const DIRECTION: &str = "f_gt_direction";
/// The faces box of a grading by faces.
pub const FACES: &str = "f_gt_faces";
pub const WALL_END: &str = "f_gt_wall_end";
pub const WALL_FAR: &str = "f_gt_wall_far";
pub const RADIUS_END: &str = "f_gt_radius_end";
pub const RADIUS_FAR: &str = "f_gt_radius_far";
pub const RANGE: &str = "f_gt_range";
/// The most a wall or strut radius read from a kept field may be.
pub const WALL_MOST: &str = "f_gt_wall_most";
pub const RADIUS_MOST: &str = "f_gt_radius_most";
pub const CELL_END: &str = "f_gt_cell_end";
/// The Keep solid section of a fill.
pub const KEEP_HEADING: &str = "f_gt_keep_heading";
/// The keep-out box: faces of the filled body and other bodies.
pub const KEEP: &str = "f_gt_keep_out";
/// The sleeve kept solid around them.
pub const SLEEVE: &str = "f_gt_sleeve";
/// Surface Texture: the depth of the pattern.
pub const DEPTH: &str = "f_gt_depth";
/// The pattern's feature size as a part of the cell (a ratio).
pub const SIZE: &str = "f_gt_size";
/// The width over which a texture fades in from its faces' borders.
pub const FALLOFF: &str = "f_gt_falloff";
/// The seed of Voronoi points (a whole number).
pub const SEED: &str = "f_gt_seed";
/// How the faces get their texture coordinates ([`MAPPINGS`]).
pub const MAPPING: &str = "f_gt_mapping";
/// The texture section heading.
pub const TEXTURE_HEADING: &str = "f_gt_texture_heading";
/// Image Texture: the image's width on the faces.
pub const IMAGE_WIDTH: &str = "f_gt_image_width";
/// Image Texture: Load Image... (asks the front end for a PNG file).
pub const IMAGE_LOAD: &str = "f_gt_image_load";

pub const SHELL_TYPES: &[&str] = &["gt_type_shell", "gt_type_offset"];
pub const TPMS_TYPES: &[&str] = &[
    "gt_tpms_gyroid",
    "gt_tpms_schwarz_p",
    "gt_tpms_diamond",
    "gt_tpms_iwp",
    "gt_tpms_neovius",
    "gt_tpms_frd",
];
pub const OPERATIONS: &[&str] = &["gt_op_union", "gt_op_subtract", "gt_op_intersect"];
pub const METHODS: &[&str] = &["gt_method_dual_contouring", "gt_method_surface_nets"];
pub const LATTICE_TYPES: &[&str] = &[
    "gt_lattice_cubic",
    "gt_lattice_bcc",
    "gt_lattice_fcc",
    "gt_lattice_octet",
    "gt_lattice_kelvin",
];
pub const GRADES: &[&str] = &["gt_grade_constant", "gt_grade_linear", "gt_grade_faces"];
/// [`GRADES`] of a fill that keeps a field of sizes.
pub const GRADES_STORED: &[&str] = &[
    "gt_grade_constant",
    "gt_grade_linear",
    "gt_grade_faces",
    "gt_grade_stored",
];
pub const CELL_GRADES: &[&str] = &["gt_grade_constant", "gt_grade_linear"];
/// The patterns of Surface Texture ([`SurfacePattern::ALL`]).
pub const SURFACE_TYPES: &[&str] = &[
    "gt_tex_knurl_diamond",
    "gt_tex_knurl_straight",
    "gt_tex_dimples",
    "gt_tex_bumps",
    "gt_tex_grooves",
    "gt_tex_ribs",
    "gt_tex_voronoi",
];
pub const MAPPINGS: &[&str] = &["gt_map_face_uv", "gt_map_planar", "gt_map_cylindrical"];

/// The boxes of the dialogs: the inputs, then a fill's grading boxes.
const BOX_DIRECTION: usize = 2;
const BOX_FACES: usize = 3;
const BOX_KEEP: usize = 4;
const BOX_OPEN: usize = 5;

/// Which dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GtTool {
    ShellField,
    TpmsFill,
    LatticeFill,
    FieldBoolean,
    Graph,
    SurfaceTexture,
    ImageTexture,
    VoronoiFill,
    VoxelGrid,
    Infill,
}

impl GtTool {
    pub fn id(self) -> &'static str {
        match self {
            GtTool::ShellField => "gt_shell_field",
            GtTool::TpmsFill => "gt_tpms_fill",
            GtTool::LatticeFill => "gt_lattice_fill",
            GtTool::FieldBoolean => "gt_field_boolean",
            GtTool::Graph => "gt_graph",
            GtTool::SurfaceTexture => "gt_surface_texture",
            GtTool::ImageTexture => "gt_image_texture",
            GtTool::VoronoiFill => "gt_voronoi_fill",
            GtTool::VoxelGrid => "gt_voxel_grid",
            GtTool::Infill => "gt_infill",
        }
    }

    fn of(data: &ImplicitBody) -> GtTool {
        match data.generator {
            Generator::Shell | Generator::Offset => GtTool::ShellField,
            Generator::TpmsFill(_) => GtTool::TpmsFill,
            Generator::LatticeFill(_) => GtTool::LatticeFill,
            Generator::Boolean(_) => GtTool::FieldBoolean,
            Generator::Graph if data.infill_pattern().is_some() => GtTool::Infill,
            Generator::Graph => GtTool::Graph,
            Generator::SurfaceTexture(SurfacePattern::Image) => GtTool::ImageTexture,
            Generator::SurfaceTexture(_) => GtTool::SurfaceTexture,
            Generator::VoronoiFill => GtTool::VoronoiFill,
            Generator::VoxelGrid => GtTool::VoxelGrid,
        }
    }

    fn boxes(self) -> usize {
        match self {
            GtTool::FieldBoolean | GtTool::Graph => 2,
            _ => 1,
        }
    }

    /// Does the dialog have the Grading section?
    fn grades(self) -> bool {
        matches!(self, GtTool::TpmsFill | GtTool::LatticeFill)
    }

    /// Does the dialog have the Keep solid section (the fills)?
    fn keeps(self) -> bool {
        self.grades() || matches!(self, GtTool::VoronoiFill | GtTool::Infill)
    }

    /// Is it a surface texture (faces, mapping)?
    pub fn textures(self) -> bool {
        matches!(self, GtTool::SurfaceTexture | GtTool::ImageTexture)
    }
}

/// The feature an object picked for an input stands for: a part body (its
/// node, a feature in it, a face of its solid) or a Generative Texture
/// result.
pub fn input_of_item(cx: &Cx, item: &SelItem) -> Option<FeatureId> {
    let id = match item {
        SelItem::Feature(id) => *id,
        SelItem::Sub { feature, .. } => cx.build.home(*feature),
        _ => return None,
    };
    // A texture result, or a classic feature made on one.
    if cx.doc.is_texture(id) {
        return Some(id);
    }
    cx.body_of_item(item)
}

/// What a dialog's values make: the preview mesh and its readings.
#[derive(Clone, Debug)]
struct Preview {
    mesh: Mesh,
    triangles: usize,
    volume: f64,
    /// A closed 2-manifold as written (an STL welded by its bytes).
    closed: bool,
    /// A quick preview on a coarser cell than the result's: its readings
    /// are approximate and Closed is checked on OK.
    draft: bool,
    note: Option<Failure>,
    /// How much a fill leaves, when it was asked for.
    share: Option<crate::implicit::FillShare>,
    /// The wall, or the radius, it was made with.
    size: Option<f64>,
    /// What became of the struts, when a rule picks them.
    struts: Option<std::sync::Arc<crate::implicit::KeptStruts>>,
}

impl Preview {
    fn of(made: &crate::implicit::Made, note: Option<Failure>, draft: bool) -> Preview {
        Preview {
            mesh: made.display(),
            triangles: made.mesh.triangles.len(),
            volume: made.volume(),
            closed: made.topology.is_manifold(),
            draft,
            note,
            share: None,
            size: (made.params.iter())
                .find(|p| p.name == "Wall" || p.name == "Radius")
                .map(|p| p.value),
            struts: None,
        }
    }
}

fn reading_rows(p: Option<&Preview>) -> Vec<Field> {
    let Some(p) = p else { return Vec::new() };
    vec![
        Field {
            key: TRIANGLES,
            value: FieldValue::Count(p.triangles),
        },
        Field {
            key: VOLUME,
            value: FieldValue::Reading {
                value: p.volume,
                unit: crate::command::Unit::Volume,
                approx: true,
            },
        },
        Field {
            key: CLOSED,
            value: FieldValue::Info(if p.draft {
                "gt_closed_on_ok"
            } else if p.closed {
                "gt_closed_yes"
            } else {
                "gt_closed_no"
            }),
        },
    ]
}

fn number(key: &'static str, v: f64) -> Field {
    Field {
        key,
        value: FieldValue::Number(v),
    }
}

fn length(key: &'static str, v: f64) -> Field {
    Field {
        key,
        value: FieldValue::Length(v),
    }
}

/// Is `f` the feature being edited or one after it (a loop)?
fn upstream_refused(cx: &Cx, editing: Option<FeatureId>, inputs: &[FeatureId]) -> bool {
    inputs
        .iter()
        .any(|&f| editing.is_some_and(|me| f == me || cx.doc.is_downstream(f, me)))
}

/// The Shell Field, TPMS Fill, Field Boolean and Implicit Graph dialogs.
pub struct GenTextureCommand {
    pub tool: GtTool,
    editing: Option<FeatureId>,
    pub data: ImplicitBody,
    /// The input boxes (`None`: empty).
    inputs: [Option<FeatureId>; 2],
    active: usize,
    /// A refused pick or expression: said until the next change.
    refused: Option<Failure>,
    computed: Option<(ImplicitBody, Outcome<Preview>)>,
    /// What the direction box shows.
    direction_shown: Option<Pick>,
    /// Voxel Grid: OK puts the grid itself into the part.
    keep_grid: bool,
    /// Voxel Grid: the mesh it samples, if it does.
    mesh: grid::MeshRows,
}

impl GenTextureCommand {
    pub fn new(tool: GtTool) -> Self {
        let data = match tool {
            GtTool::ShellField => ImplicitBody::shell(None, 2.0),
            GtTool::TpmsFill => ImplicitBody::tpms_fill(Tpms::Gyroid, None, 10.0, 1.0, 2.0),
            GtTool::LatticeFill => {
                ImplicitBody::lattice_fill(Lattice::Octet, None, 10.0, 1.0, 0.0, 2.0)
            }
            GtTool::FieldBoolean => ImplicitBody::boolean(FieldOp::Union, None, None, 0.0),
            GtTool::Graph => ImplicitBody::graph(
                r#"{"format":"kangal-implicit","version":1,"root":0,"nodes":[{"op":"sphere@1","radius":{"param":"Radius"}}]}"#
                    .into(),
                Vec::new(),
                vec![Param {
                    name: "Radius".into(),
                    value: 10.0,
                }],
            ),
            GtTool::SurfaceTexture => {
                ImplicitBody::surface_texture(SurfacePattern::KnurlDiamond, None)
            }
            GtTool::ImageTexture => {
                let mut b = ImplicitBody::surface_texture(SurfacePattern::Image, None);
                b.set_param("Cell", 20.0);
                b.set_param("Depth", 0.5);
                b
            }
            GtTool::VoronoiFill => ImplicitBody::voronoi_fill(None, 10.0, 1.0, 1.0, 2.0),
            GtTool::VoxelGrid => ImplicitBody::voxel_grid(None, 1.0),
            GtTool::Infill => infill::started(),
        };
        GenTextureCommand {
            tool,
            editing: None,
            data,
            inputs: [None; 2],
            // A texture's faces come first: a face picked fills the body
            // box too.
            active: if tool.textures() { BOX_FACES } else { 0 },
            refused: None,
            computed: None,
            direction_shown: None,
            keep_grid: false,
            mesh: grid::MeshRows::default(),
        }
    }

    pub fn edit(id: FeatureId, data: &ImplicitBody) -> Self {
        let mut c = Self::new(GtTool::of(data));
        c.editing = Some(id);
        c.data = data.clone();
        c.keep_grid = c.tool == GtTool::VoxelGrid && !data.grids.is_empty();
        for (slot, f) in c.inputs.iter_mut().zip(&data.inputs) {
            *slot = Some(*f);
        }
        c
    }

    pub fn show_selection(&self, cx: &mut Cx) {
        let g = &self.data.grading;
        cx.selection = self
            .inputs
            .iter()
            .flatten()
            .map(|&f| SelItem::Feature(f))
            .chain(
                g.direction
                    .as_ref()
                    .and_then(crate::transformation::item_of),
            )
            .chain(
                g.faces
                    .iter()
                    .chain(&self.data.keep_out.faces)
                    .chain(&self.data.keep_out.open)
                    .map(|f| SelItem::Sub {
                        feature: f.feature,
                        name: SubName::Face(*f),
                    }),
            )
            .chain(
                self.data
                    .keep_out
                    .bodies
                    .iter()
                    .map(|&b| SelItem::Feature(b)),
            )
            .collect();
    }

    /// The grading boxes shown: the direction while a grade is linear, the
    /// faces while the wall is graded by faces.
    fn shows_box(&self, i: usize) -> bool {
        let g = &self.data.grading;
        match i {
            BOX_DIRECTION if self.tool.textures() => self.data.surface.map != TextureMap::FaceUv,
            BOX_FACES if self.tool.textures() => true,
            BOX_DIRECTION if self.tool == GtTool::Infill => true,
            BOX_DIRECTION => self.tool.grades() && g.is_linear() || self.rules_direct(),
            BOX_FACES => {
                (self.tool.grades() || self.tool == GtTool::Infill) && g.thickness == Grade::Faces
            }
            BOX_KEEP => self.tool.keeps(),
            BOX_OPEN => self.opens(),
            i => i < self.tool.boxes(),
        }
    }

    /// A pick into a grading box: a direction, or a face of the input
    /// body (the body is taken as the input when that box is empty).
    fn pick_grading(&mut self, cx: &Cx, item: &SelItem) -> Result<(), Failure> {
        if self.active == BOX_DIRECTION {
            let gives = crate::transformation::item_geometry(cx, item)
                .and_then(|g| g.direction())
                .is_some();
            let r = crate::transformation::reference_of(item)
                .filter(|_| gives)
                .ok_or_else(|| Failure::from("err_gt_direction"))?;
            let d = &mut self.data.grading.direction;
            *d = if d.as_ref() == Some(&r) {
                None
            } else {
                Some(r)
            };
            return Ok(());
        }
        let SelItem::Sub {
            name: SubName::Face(face),
            ..
        } = item
        else {
            return Err("err_gt_face".into());
        };
        let body = input_of_item(cx, item).ok_or_else(|| Failure::from("err_gt_face"))?;
        match self.inputs[0] {
            None => self.inputs[0] = Some(body),
            // The body selected before the command was only a guess until a
            // face is chosen.
            Some(b) if b != body && self.tool.textures() && self.data.grading.faces.is_empty() => {
                self.inputs[0] = Some(body);
            }
            Some(b) if b != body => return Err("err_other_body".into()),
            Some(_) => {}
        }
        let faces = &mut self.data.grading.faces;
        match faces.iter().position(|f| f == face) {
            Some(i) => {
                faces.remove(i);
            }
            None => faces.push(*face),
        }
        Ok(())
    }

    /// A pick into the keep-out box: a face of the filled body (taken as
    /// the input when that box is empty), or another solid body (a face of
    /// it stands for it). A second pick takes it out again.
    fn pick_keep(&mut self, cx: &Cx, item: &SelItem) -> Result<(), Failure> {
        let body = cx
            .body_of_item(item)
            .ok_or_else(|| Failure::from("err_gt_keep"))?;
        let mut keep = self.data.keep_out.clone();
        let face = match item {
            SelItem::Sub {
                name: SubName::Face(face),
                ..
            } if self.inputs[0].is_none_or(|b| b == body) => Some(*face),
            _ => None,
        };
        match face {
            Some(face) => {
                self.inputs[0] = Some(body);
                match keep.faces.iter().position(|f| *f == face) {
                    Some(i) => {
                        keep.faces.remove(i);
                    }
                    None => keep.faces.push(face),
                }
            }
            None if self.inputs[0] == Some(body) => return Err("err_gt_keep_input".into()),
            None => match keep.bodies.iter().position(|&b| b == body) {
                Some(i) => {
                    keep.bodies.remove(i);
                }
                None => keep.bodies.push(body),
            },
        }
        self.data.set_keep_out(keep);
        Ok(())
    }

    /// What a grading or keep-out box shows (the direction as
    /// [`Self::sync`] last found it).
    fn grading_pick(&self, i: usize) -> Option<Pick> {
        let g = &self.data.grading;
        if i == BOX_DIRECTION {
            return g.direction.as_ref().and(self.direction_shown);
        }
        if i == BOX_KEEP {
            let k = &self.data.keep_out;
            return match (k.faces.as_slice(), k.bodies.as_slice()) {
                ([], []) => None,
                ([face], []) => Some(Pick::Face(*face)),
                ([], [body]) => Some(Pick::Feature(*body)),
                (f, b) => Some(Pick::Several(f.len() + b.len())),
            };
        }
        let faces = if i == BOX_OPEN {
            &self.data.keep_out.open
        } else {
            &g.faces
        };
        match faces.as_slice() {
            [] => None,
            [face] => Some(Pick::Face(*face)),
            faces => Some(Pick::Several(faces.len())),
        }
    }

    /// The feature the dialog makes, from its boxes.
    fn made_data(&self) -> ImplicitBody {
        let mut d = self.data.clone();
        d.inputs = self.inputs[..self.tool.boxes()]
            .iter()
            .flatten()
            .copied()
            .collect();
        // A Graph reads its inputs by position: an empty first box with a
        // filled second one keeps the second as in1 only when both are set.
        if self.tool == GtTool::Graph && self.inputs[0].is_none() {
            d.inputs.clear();
        }
        self.settle_grid(&mut d);
        d.regenerate();
        d
    }

    fn outcome(&self) -> Option<&Outcome<Preview>> {
        self.computed.as_ref().map(|c| &c.1)
    }

    fn note(&self) -> Option<&Failure> {
        self.refused
            .as_ref()
            .or(self.outcome().and_then(|o| o.failure()))
            .or(self
                .outcome()
                .and_then(|o| o.made())
                .and_then(|p| p.note.as_ref()))
    }

    fn update(&mut self, cx: &Cx) {
        let data = self.made_data();
        if self.computed.as_ref().is_some_and(|c| c.0 == data)
            || kangal_kernel::interrupt::stopped()
        {
            return;
        }
        let outcome = if self.inputs[..self.tool.boxes()]
            .iter()
            .take(data.needed_inputs())
            .any(|i| i.is_none())
        {
            Outcome::Missing("err_gt_missing")
        } else if upstream_refused(cx, self.editing, &data.inputs) {
            Outcome::Failed("err_ref_later".into())
        } else {
            // A quick preview while the values change; the full mesh is
            // made by the update on OK.
            let body = |f: FeatureId| cx.build.body(cx.build.home(f));
            Outcome::of(
                crate::implicit::draft(&cx.doc, &cx.build, &data, &body).map(|(m, note, draft)| {
                    Preview {
                        share: self.share_of(cx, &data),
                        struts: crate::implicit::strut_counts(&cx.doc, &cx.build, &data, &body),
                        ..Preview::of(&m, note, draft)
                    }
                }),
            )
        };
        // Stopped: no result, the last one stays until it is made again.
        if kangal_kernel::interrupt::stopped() {
            return;
        }
        self.computed = Some((data, outcome));
        self.look_at_mesh(cx);
    }

    fn choice(&self) -> Option<Field> {
        let (options, selected) = match self.data.generator {
            Generator::Shell => (SHELL_TYPES, 0),
            Generator::Offset => (SHELL_TYPES, 1),
            Generator::TpmsFill(t) => (
                TPMS_TYPES,
                Tpms::ALL.iter().position(|x| *x == t).unwrap_or(0),
            ),
            Generator::LatticeFill(l) => (
                LATTICE_TYPES,
                Lattice::ALL.iter().position(|x| *x == l).unwrap_or(0),
            ),
            Generator::Boolean(op) => (
                OPERATIONS,
                FieldOp::ALL.iter().position(|x| *x == op).unwrap_or(0),
            ),
            Generator::SurfaceTexture(SurfacePattern::Image) => return None,
            Generator::SurfaceTexture(t) => (
                SURFACE_TYPES,
                SurfacePattern::ALL
                    .iter()
                    .position(|x| *x == t)
                    .unwrap_or(0),
            ),
            Generator::Graph | Generator::VoronoiFill | Generator::VoxelGrid => return None,
        };
        Some(Field {
            key: TYPE,
            value: FieldValue::Choice { options, selected },
        })
    }

    /// The generator a Type choice gives, keeping the parameters that
    /// carry over.
    fn choose(&mut self, selected: usize) {
        let get = |n: &str, d: f64| self.data.param(n).unwrap_or(d);
        let next = match self.tool {
            GtTool::ShellField if selected == 1 => ImplicitBody::offset(None, get("Offset", 1.0)),
            GtTool::ShellField => {
                let mut b = ImplicitBody::shell(None, get("Thickness", 2.0));
                b.set_param("Offset", get("Offset", 0.0));
                b
            }
            GtTool::TpmsFill => ImplicitBody::tpms_fill(
                Tpms::ALL[selected.min(Tpms::ALL.len() - 1)],
                None,
                get("Cell", 10.0),
                get("Wall", 1.0),
                get("Skin", 2.0),
            ),
            GtTool::LatticeFill => ImplicitBody::lattice_fill(
                Lattice::ALL[selected.min(Lattice::ALL.len() - 1)],
                None,
                get("Cell", 10.0),
                get("Radius", 1.0),
                get("Blend", 0.0),
                get("Skin", 2.0),
            ),
            GtTool::FieldBoolean => {
                ImplicitBody::boolean(FieldOp::ALL[selected.min(2)], None, None, get("Blend", 0.0))
            }
            GtTool::SurfaceTexture => {
                let all = SurfacePattern::ALL;
                self.data.generator = Generator::SurfaceTexture(all[selected.min(all.len() - 1)]);
                self.data.regenerate();
                return;
            }
            GtTool::Graph
            | GtTool::ImageTexture
            | GtTool::VoronoiFill
            | GtTool::VoxelGrid
            | GtTool::Infill => return,
        };
        let cell = self.data.cell;
        let mut next = ImplicitBody { cell, ..next };
        // A fill keeps its grading and the values of its other ends.
        if self.tool.grades() {
            for p in &self.data.params {
                if next.param(&p.name).is_none() {
                    next.params.push(p.clone());
                }
            }
            next.keep_out = self.data.keep_out.clone();
            next.grids = self.data.grids.clone();
            next.origin = self.data.origin.clone();
            next.set_grading(self.data.grading.clone());
        }
        self.data = next;
        self.settle_ends();
    }

    /// The Grading section of a fill.
    fn grading_rows(&self) -> Vec<Field> {
        if !self.tool.keeps() || self.tool == GtTool::Infill {
            return Vec::new();
        }
        if !self.tool.grades() {
            return self.keep_rows();
        }
        let p = |n: &str| self.data.param(n).unwrap_or(0.0);
        let g = &self.data.grading;
        let lattice = self.tool == GtTool::LatticeFill;
        let mut rows = vec![
            Field {
                key: GRADING,
                value: FieldValue::Heading,
            },
            Field {
                key: GRADE,
                value: FieldValue::Choice {
                    options: if self.data.has_stored_sizes() {
                        GRADES_STORED
                    } else {
                        GRADES
                    },
                    selected: Grade::ALL
                        .iter()
                        .position(|x| *x == g.thickness)
                        .unwrap_or(0),
                },
            },
        ];
        let (end, far) = if lattice {
            (RADIUS_END, RADIUS_FAR)
        } else {
            (WALL_END, WALL_FAR)
        };
        let first = self.data.first_name();
        match g.thickness {
            Grade::Constant => {}
            Grade::Stored => {
                let most = if lattice { RADIUS_MOST } else { WALL_MOST };
                rows.push(length(most, p(&format!("{first}Most"))));
            }
            Grade::Linear => rows.push(length(end, p(&format!("{first}End")))),
            Grade::Faces => {
                rows.push(self.box_row(FACES, BOX_FACES));
                rows.push(length(far, p(&format!("{first}Far"))));
                rows.push(length(RANGE, p("Range")));
            }
        }
        if self.grades_cell() {
            rows.push(Field {
                key: CELL_GRADE,
                value: FieldValue::Choice {
                    options: CELL_GRADES,
                    selected: usize::from(g.cell == Grade::Linear),
                },
            });
            if g.cell == Grade::Linear {
                rows.push(length(CELL_END, p("CellEnd")));
            }
        }
        if g.is_linear() {
            rows.push(self.box_row(DIRECTION, BOX_DIRECTION));
        }
        rows.extend(self.keep_rows());
        rows
    }

    /// The Keep solid section of a fill.
    fn keep_rows(&self) -> Vec<Field> {
        let mut rows = Vec::new();
        rows.push(Field {
            key: KEEP_HEADING,
            value: FieldValue::Heading,
        });
        rows.push(self.box_row(KEEP, BOX_KEEP));
        rows.push(length(
            SLEEVE,
            self.data
                .param("Sleeve")
                .unwrap_or(crate::implicit::DEFAULT_SLEEVE),
        ));
        rows
    }

    pub fn box_row(&self, key: &'static str, i: usize) -> Field {
        Field {
            key,
            value: FieldValue::Slot {
                filled: self.grading_pick(i),
                active: self.active == i,
            },
        }
    }

    fn param_rows(&self) -> Vec<Field> {
        let p = |n: &str| self.data.param(n).unwrap_or(0.0);
        match self.data.generator {
            Generator::Shell => vec![
                length(THICKNESS, p("Thickness")),
                length(OFFSET, p("Offset")),
            ],
            Generator::Offset => vec![length(OFFSET, p("Offset"))],
            Generator::TpmsFill(_) => vec![
                length(CELL, p("Cell")),
                length(WALL, p("Wall")),
                length(SKIN, p("Skin")),
            ],
            Generator::LatticeFill(_) => vec![
                length(CELL, p("Cell")),
                length(RADIUS, p("Radius")),
                length(BLEND, p("Blend")),
                length(SKIN, p("Skin")),
            ],
            Generator::Boolean(_) => vec![length(BLEND, p("Blend"))],
            Generator::Graph if self.tool == GtTool::Infill => self.infill_rows(),
            Generator::Graph => Vec::new(),
            Generator::SurfaceTexture(pattern) => {
                let mut rows = vec![length(DEPTH, p("Depth"))];
                if pattern == SurfacePattern::Image {
                    rows.push(length(IMAGE_WIDTH, p("Cell")));
                } else {
                    rows.push(length(CELL, p("Cell")));
                    rows.push(number(SIZE, p("Size")));
                }
                rows.push(length(FALLOFF, p("Falloff")));
                if pattern == SurfacePattern::Voronoi {
                    rows.push(number(SEED, p("Seed")));
                }
                rows
            }
            Generator::VoronoiFill => vec![
                length(CELL, p("Cell")),
                length(WALL, p("Wall")),
                number(SEED, p("Seed")),
                length(SKIN, p("Skin")),
            ],
            Generator::VoxelGrid => self.grid_rows(),
        }
    }

    fn param_of_key(key: &str) -> Option<&'static str> {
        Some(match key {
            THICKNESS => "Thickness",
            OFFSET => "Offset",
            CELL => "Cell",
            WALL => "Wall",
            SKIN => "Skin",
            BLEND => "Blend",
            RADIUS => "Radius",
            WALL_END => "WallEnd",
            WALL_FAR => "WallFar",
            RADIUS_END => "RadiusEnd",
            RADIUS_FAR => "RadiusFar",
            RANGE => "Range",
            WALL_MOST => "WallMost",
            RADIUS_MOST => "RadiusMost",
            grid::VOXEL => "Voxel",
            grid::BAND => "Band",
            grid::SMOOTH => crate::implicit::SMOOTH,
            grid::HOLES => crate::implicit::HOLES,
            grid::PIECES => crate::implicit::PIECES,
            CELL_END => "CellEnd",
            SLEEVE => "Sleeve",
            DEPTH => "Depth",
            SIZE => "Size",
            FALLOFF => "Falloff",
            SEED => "Seed",
            IMAGE_WIDTH => "Cell",
            _ => {
                return placement::name(key)
                    .or_else(|| infill::name(key))
                    .or_else(|| rule::name(key))
            }
        })
    }
}

impl Command for GenTextureCommand {
    fn id(&self) -> &'static str {
        self.tool.id()
    }

    fn prompt(&self) -> &'static str {
        match (self.tool, self.active) {
            (GtTool::Infill, BOX_DIRECTION) => "prompt_gt_build",
            (_, BOX_DIRECTION) if self.rules_direct() => "prompt_gt_axis",
            (_, BOX_OPEN) => "prompt_gt_open",
            (_, BOX_DIRECTION) => "prompt_gt_direction",
            (GtTool::SurfaceTexture | GtTool::ImageTexture, BOX_FACES) => "prompt_gt_texture_faces",
            (_, BOX_FACES) => "prompt_gt_faces",
            (_, BOX_KEEP) => "prompt_gt_keep_out",
            (GtTool::FieldBoolean | GtTool::Graph, 1) => "prompt_gt_input2",
            _ => "prompt_gt_input",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(match self.active {
                BOX_DIRECTION => SelFilter::Direction,
                // A body picked is textured all over.
                BOX_FACES if self.tool.textures() => SelFilter::FaceOrBody,
                BOX_FACES | BOX_OPEN => SelFilter::Face,
                BOX_KEEP => SelFilter::BodyNode,
                _ => SelFilter::Body,
            }),
            point: false,
            dialog: true,
        }
    }

    fn refined(&self) -> bool {
        self.tool.grades() && (placement::placed(&self.data) || self.is_bent())
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = Vec::new();
        for (i, key) in [INPUT, INPUT2].iter().enumerate().take(self.tool.boxes()) {
            rows.push(Field {
                key,
                value: FieldValue::Slot {
                    filled: self.inputs[i].map(Pick::Feature),
                    active: self.active == i,
                },
            });
        }
        rows.extend(self.choice());
        rows.extend(self.texture_rows());
        rows.extend(self.with_share(self.param_rows()));
        rows.extend(self.grading_rows());
        rows.push(length(PREVIEW_CELL, self.data.cell));
        rows.push(Field {
            key: GRAPH,
            value: FieldValue::Edit,
        });
        rows.extend(self.share_rows());
        rows.extend(reading_rows(self.outcome().and_then(|o| o.made())));
        rows.extend(feature::note_row(NOTE, self.note()));
        if self.tool.grades() {
            rows.push(more_heading());
            rows.extend(self.rule_rows());
        }
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        if key == GRAPH {
            return graph_text(&self.made_data());
        }
        if key == IMAGE_ROW {
            return self
                .data
                .surface
                .image
                .as_ref()
                .map(|i| i.name.clone())
                .unwrap_or_default();
        }
        feature::note_text(key, NOTE, self.note(), lang)
    }

    fn set_text(&mut self, cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == IMAGE_ROW && self.tool == GtTool::ImageTexture {
            self.refused = self.set_image(text).err();
            return match &self.refused {
                Some(f) => Err(f.key),
                None => Ok(()),
            };
        }
        if key != GRAPH {
            return Ok(());
        }
        self.refused = None;
        let (graph, params) = match read_graph_text(text) {
            Ok(x) => x,
            Err(e) => {
                self.refused = Some(Failure {
                    key: "err_gt_graph",
                    detail: Some(Detail::raw(e)),
                });
                return Err("err_gt_graph");
            }
        };
        let mut data = ImplicitBody::graph(graph, Vec::new(), params).by_hand();
        data.cell = self.data.cell;
        data.grids = self.data.grids.clone();
        data.origin = self.data.origin.clone();
        // Checked against the inputs as they are: a document that does not
        // read is refused, the row keeps the last one that did.
        let mut probe = data.clone();
        probe.inputs = self.inputs.iter().flatten().copied().collect();
        let body = |f: FeatureId| cx.build.body(cx.build.home(f));
        if let Err(e) = crate::implicit::expression(&cx.doc, &cx.build, &probe, &body) {
            if e.key == "err_gt_graph" {
                self.refused = Some(e);
                return Err("err_gt_graph");
            }
        }
        self.tool = GtTool::Graph;
        self.data = data;
        Ok(())
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.direction_shown = self
            .data
            .grading
            .direction
            .as_ref()
            .map(|r| crate::transformation::pick_of(cx, r));
        // A grading box that is gone hands the picks back to the input.
        if !self.shows_box(self.active) {
            self.active = 0;
        }
        self.update(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.refused = None;
        self.grid_field(key);
        if self.set_infill_field(key, &value) || self.set_rule_field(key, &value) {
            return;
        }
        match (key, value) {
            (INPUT | INPUT2, FieldValue::Slot { filled, active }) => {
                let i = usize::from(key == INPUT2);
                if filled.is_none() {
                    self.inputs[i] = None;
                }
                if active {
                    self.active = i;
                }
            }
            (DIRECTION | FACES, FieldValue::Slot { filled, active }) => {
                let i = if key == DIRECTION {
                    BOX_DIRECTION
                } else {
                    BOX_FACES
                };
                if filled.is_none() {
                    if i == BOX_DIRECTION {
                        self.data.grading.direction = None;
                    } else {
                        self.data.grading.faces.clear();
                    }
                }
                if active {
                    self.active = i;
                }
            }
            (GRADE, FieldValue::Choice { selected, .. }) => {
                let mut g = self.data.grading.clone();
                g.thickness = Grade::ALL[selected.min(Grade::ALL.len() - 1)];
                if g.thickness == Grade::Stored && !self.data.has_stored_sizes() {
                    return;
                }
                self.data.set_grading(g);
                // The faces come next, as their box opens.
                if self.data.grading.thickness == Grade::Faces {
                    self.active = BOX_FACES;
                }
            }
            (CELL_GRADE, FieldValue::Choice { selected, .. }) => {
                let mut g = self.data.grading.clone();
                g.cell = if selected == 1 {
                    Grade::Linear
                } else {
                    Grade::Constant
                };
                self.data.set_grading(g);
            }
            (TYPE, FieldValue::Choice { selected, .. }) => self.choose(selected),
            (grid::KEEP_GRID, FieldValue::Bool(on)) => self.keep_grid = on,
            (MAPPING, FieldValue::Choice { selected, .. }) => {
                self.data.surface.map = TextureMap::ALL[selected.min(TextureMap::ALL.len() - 1)];
            }
            (k, FieldValue::Number(v)) => {
                if let Some(name) = Self::param_of_key(k) {
                    let v = if k == SEED { v.round().max(0.0) } else { v };
                    self.data.set_param(name, v);
                }
            }
            (PREVIEW_CELL, FieldValue::Length(v)) => self.data.cell = v.max(0.0),
            (KEEP, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.data.set_keep_out(Default::default());
                }
                if active {
                    self.active = BOX_KEEP;
                }
            }
            (SLEEVE, FieldValue::Length(v)) => {
                // Set before any zone is picked: the parameter is made.
                if !self.data.set_param("Sleeve", v.max(0.0)) {
                    self.data.params.push(Param {
                        name: "Sleeve".into(),
                        value: v.max(0.0),
                    });
                }
            }
            (k, FieldValue::Length(v) | FieldValue::Angle(v)) if placement::name(k).is_some() => {
                if let Some(name) = placement::name(k).filter(|_| self.tool.grades()) {
                    self.data.set_placement(name, v);
                }
            }
            (k, FieldValue::Length(v)) => {
                if let Some(name) = Self::param_of_key(k) {
                    self.data.set_param(name, v);
                }
            }
            _ => {}
        }
    }

    fn param_target(&self, key: &str) -> Option<crate::params::ParamRef> {
        let id = self.editing?;
        let path = if key == PREVIEW_CELL {
            "PreviewCell"
        } else {
            Self::param_of_key(key)?
        };
        Some(crate::params::ParamRef::feature(id, path.to_string()))
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = None;
        if self.active == BOX_KEEP {
            self.refused = self.pick_keep(cx, item).err();
            self.show_selection(cx);
            return Flow::Continue;
        }
        if self.active == BOX_OPEN {
            self.refused = self.pick_open(cx, item).err();
            self.show_selection(cx);
            return Flow::Continue;
        }
        // A texture's faces box takes a body too: it fills the body box.
        let face = matches!(
            item,
            SelItem::Sub {
                name: SubName::Face(_),
                ..
            }
        );
        if self.active >= BOX_DIRECTION
            && !(self.tool.textures() && self.active == BOX_FACES && !face)
        {
            self.refused = self.pick_grading(cx, item).err();
            self.show_selection(cx);
            return Flow::Continue;
        }
        match input_of_item(cx, item) {
            Some(f)
                if self.tool != GtTool::VoxelGrid
                    && matches!(
                        cx.doc.feature(f).map(|x| &x.kind),
                        Some(FeatureKind::MeshConversion(_) | FeatureKind::Mesh(_))
                    ) =>
            {
                self.refused = Some("err_gt_mesh_input".into());
            }
            Some(f) if self.active >= BOX_DIRECTION => {
                // A body for a texture: its faces chosen so far belonged
                // to the body before.
                if self.inputs[0] != Some(f) {
                    self.data.grading.faces.clear();
                }
                self.inputs[0] = Some(f);
            }
            Some(f) => {
                let slot = &mut self.inputs[self.active];
                *slot = if *slot == Some(f) { None } else { Some(f) };
                let filled = slot.is_some();
                // The next box after a filled one.
                if filled && self.active + 1 < self.tool.boxes() {
                    self.active += 1;
                }
                self.start_mesh(cx);
            }
            None => self.refused = Some("err_gt_not_solid".into()),
        }
        self.show_selection(cx);
        Flow::Continue
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        Some(self.outcome()?.made()?.mesh.clone())
    }

    fn preview_replaces(&self, _cx: &Cx) -> Option<FeatureId> {
        self.editing
    }

    fn holds_pick(&self) -> bool {
        self.inputs.iter().any(Option::is_some)
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == IMAGE_LOAD {
            // The front end answers with the file's bytes
            // (`Session::import_file`, which hands them to the Image row).
            cx.file_request = Some(crate::command::FileRequest::Import);
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update(cx);
        self.outcome().ok_or("err_gt_missing")?.ready()?;
        let mut data = self.made_data();
        self.keep_in_part(cx, &mut data)?;
        let base = data.base_name();
        feature::commit(cx, self.editing, base, FeatureKind::Implicit(data));
        Ok(Flow::Finish)
    }

    fn reads_textures(&self) -> bool {
        true
    }
}

/// The source a Convert to Mesh or Bake takes: a Generative Texture
/// result.
fn source_of_item(cx: &Cx, item: &SelItem) -> Option<FeatureId> {
    input_of_item(cx, item).filter(|&f| {
        matches!(
            cx.doc.feature(f).map(|x| &x.kind),
            Some(FeatureKind::Implicit(_) | FeatureKind::MeshConversion(_))
        ) || cx.doc.on_texture(f)
    })
}

/// Convert to Mesh (`bake: false`) and Bake (`bake: true`).
pub struct MeshConvertCommand {
    bake: bool,
    editing: Option<FeatureId>,
    data: MeshConversion,
    refused: Option<Failure>,
    computed: Option<(MeshConversion, Outcome<Preview>)>,
}

impl MeshConvertCommand {
    pub fn new(bake: bool) -> Self {
        MeshConvertCommand {
            bake,
            editing: None,
            data: MeshConversion::default(),
            refused: None,
            computed: None,
        }
    }

    pub fn edit(id: FeatureId, data: &MeshConversion) -> Self {
        MeshConvertCommand {
            editing: Some(id),
            data: data.clone(),
            ..Self::new(false)
        }
    }

    pub fn show_selection(&self, cx: &mut Cx) {
        cx.selection = self.data.source.map(SelItem::Feature).into_iter().collect();
    }

    fn outcome(&self) -> Option<&Outcome<Preview>> {
        self.computed.as_ref().map(|c| &c.1)
    }

    fn note(&self) -> Option<&Failure> {
        self.refused
            .as_ref()
            .or(self.outcome().and_then(|o| o.failure()))
            .or(self
                .outcome()
                .and_then(|o| o.made())
                .and_then(|p| p.note.as_ref()))
    }

    fn update(&mut self, cx: &Cx) {
        if self.computed.as_ref().is_some_and(|c| c.0 == self.data)
            || kangal_kernel::interrupt::stopped()
        {
            return;
        }
        let outcome = match self.data.source {
            None => Outcome::Missing("err_gt_missing"),
            Some(s) if upstream_refused(cx, self.editing, &[s]) => {
                Outcome::Failed("err_ref_later".into())
            }
            // Bake shows what it copies: the result as it is.
            Some(s) if self.bake => match crate::implicit::made_of(&cx.build, s) {
                Some(m) => Outcome::Made(Preview::of(&m, None, false)),
                None => Outcome::Failed("err_gt_not_implicit".into()),
            },
            // A quick preview while the values change (the conversion
            // itself when it is small); the conversion is made on OK.
            Some(_) => Outcome::of(
                crate::implicit::convert_draft(&cx.build, &self.data)
                    .map(|(m, n, draft)| Preview::of(&m, n, draft)),
            ),
        };
        // Stopped: no result, the last one stays until it is made again.
        if kangal_kernel::interrupt::stopped() {
            return;
        }
        self.computed = Some((self.data.clone(), outcome));
    }
}

impl Command for MeshConvertCommand {
    fn id(&self) -> &'static str {
        if self.bake {
            "gt_bake"
        } else {
            "gt_convert_mesh"
        }
    }

    fn prompt(&self) -> &'static str {
        "prompt_gt_source"
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Body),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = vec![Field {
            key: SOURCE,
            value: FieldValue::Slot {
                filled: self.data.source.map(Pick::Feature),
                active: true,
            },
        }];
        if !self.bake {
            rows.push(length(TOLERANCE, self.data.tolerance));
            rows.push(Field {
                key: METHOD,
                value: FieldValue::Choice {
                    options: METHODS,
                    selected: usize::from(self.data.method == MeshMethod::SurfaceNets),
                },
            });
        }
        rows.extend(reading_rows(self.outcome().and_then(|o| o.made())));
        rows.extend(feature::note_row(NOTE, self.note()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, NOTE, self.note(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.update(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.refused = None;
        match (key, value) {
            (SOURCE, FieldValue::Slot { filled: None, .. }) => self.data.source = None,
            (TOLERANCE, FieldValue::Length(v)) => self.data.tolerance = v,
            (METHOD, FieldValue::Choice { selected, .. }) => {
                self.data.method = if selected == 1 {
                    MeshMethod::SurfaceNets
                } else {
                    MeshMethod::DualContouring
                }
            }
            _ => {}
        }
    }

    fn param_target(&self, key: &str) -> Option<crate::params::ParamRef> {
        (key == TOLERANCE).then_some(())?;
        Some(crate::params::ParamRef::feature(
            self.editing?,
            "Tolerance".to_string(),
        ))
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = None;
        match source_of_item(cx, item) {
            Some(f) => {
                self.data.source = if self.data.source == Some(f) {
                    None
                } else {
                    Some(f)
                };
            }
            None => self.refused = Some("err_gt_not_implicit".into()),
        }
        self.show_selection(cx);
        Flow::Continue
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        Some(self.outcome()?.made()?.mesh.clone())
    }

    fn preview_replaces(&self, _cx: &Cx) -> Option<FeatureId> {
        self.editing
    }

    fn holds_pick(&self) -> bool {
        self.data.source.is_some()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update(cx);
        self.outcome().ok_or("err_gt_missing")?.ready()?;
        if self.bake {
            let source = self.data.source.ok_or("err_gt_missing")?;
            let made = crate::implicit::made_of(&cx.build, source).ok_or("err_gt_not_implicit")?;
            let name = cx
                .doc
                .feature(source)
                .map(|f| f.name.clone())
                .unwrap_or_default();
            let mesh = crate::implicit::bake(&made.mesh, &name);
            feature::commit(cx, None, "Mesh", FeatureKind::Mesh(mesh));
        } else {
            // The conversion itself: a tolerance too fine for the limits is
            // refused here, the dialog kept. The update takes this result
            // (`implicit::convert` remembers it).
            if self
                .outcome()
                .and_then(|o| o.made())
                .is_some_and(|p| p.draft)
            {
                let full = Outcome::of(
                    crate::implicit::convert(&cx.build, &self.data)
                        .map(|(m, n)| Preview::of(&m, n, false)),
                );
                let failed = full.ready().err();
                self.computed = Some((self.data.clone(), full));
                if let Some(e) = failed {
                    return Err(e);
                }
            }
            feature::commit(
                cx,
                self.editing,
                "Mesh Conversion",
                FeatureKind::MeshConversion(self.data.clone()),
            );
        }
        Ok(Flow::Finish)
    }

    fn reads_textures(&self) -> bool {
        !self.bake
    }
}

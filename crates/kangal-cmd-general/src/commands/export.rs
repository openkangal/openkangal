// SPDX-License-Identifier: AGPL-3.0-or-later
//! File > Export: the part (or one body) as STL, OBJ or 3MF meshes, or as
//! IGES or STEP (the exact B-rep); a product as one STEP assembly file
//! (docs/design/step-export.md).
//!
//! The dialog has the format, a selection box for bodies (empty: every
//! visible body), the tessellation tolerances with named qualities that set
//! both and, as information, the number of triangles the file will hold;
//! under More the unit, scale and placement of a mesh file and the hidden
//! bodies (docs/design/general-options.md). It starts with the settings of
//! the last file written. For IGES it has the format, the body and
//! the linear tolerance only (what curves that have no exact IGES form are
//! fitted within); IGES also takes the sheets, wires and points of the part,
//! not its imported meshes. STEP takes everything IGES takes, with the
//! colours, the part number and the description, and the meshes as faceted
//! B-rep up to a budget (the meshes past it are named in the status bar).
//! The light copy (glTF) takes what a mesh file takes, with colours, names
//! and, of a product, the tree (docs/design/light-copy.md).
//! With a viewer round it that copy is a page that turns in a browser.
//! In a product there is no body to pick: the whole goes into one file, or as
//! a mesh file for each part (docs/design/hand-over.md).
//! OK builds the file and hands its bytes to the front end with
//! `FileRequest::Export`; in a product it asks the workspace to write
//! the whole assembly (`Cx::assembly_export`).

use crate::command::{
    more_heading, AssemblyExport, Command, Cx, Field, FieldValue, FileRequest, Flow, Pick, Request,
    SelFilter, SelItem,
};
use crate::doc::FeatureId;
use crate::export::{self, appearance, step_body, Body, ExportSettings, Format, Quality, STEP_FIT};
use crate::i18n::Lang;
use crate::import::LengthUnit;
use crate::workspace::hand_over;
use kangal_kernel::brep::Solid;
use std::cell::RefCell;

mod left_out;

/// A solid of the part. Every command that works on bodies reads them through
/// this one function, the narrowest view of the build result
/// (`cx.build.shapes`).
#[derive(Clone, Debug)]
pub struct PartBody {
    pub feature: FeatureId,
    pub name: String,
    pub solid: Solid,
    /// An imported mesh (no B-rep): its own triangles, written as they are.
    pub mesh: Option<kangal_kernel::geom::Mesh>,
    pub hidden: bool,
    /// Its colour and material for the formats that carry them.
    pub appearance: export::Appearance,
}

pub fn part_bodies(cx: &Cx) -> Vec<PartBody> {
    cx.build
        .shapes
        .iter()
        // Sheets, wires and points are not solids to export; the other
        // components of a part edited in context are not the part's
        // (in-context.md).
        .filter(|shape| {
            shape.solid.kind() == Some(kangal_kernel::brep::BodyKind::Solid) || shape.is_mesh()
        })
        .filter(|shape| !crate::product::is_context_item(shape.feature))
        .map(|shape| {
            let feature = cx.doc.feature(shape.feature);
            PartBody {
                feature: shape.feature,
                name: feature.map_or_else(String::new, |f| f.name.clone()),
                solid: shape.solid.clone(),
                mesh: shape.is_mesh().then(|| shape.mesh.clone()),
                hidden: feature.is_some_and(|f| f.hidden),
                appearance: appearance(&cx.doc, shape.feature),
            }
        })
        .collect()
}

/// The sheets, wires and points of the part (a mesh file takes the sheets,
/// an exact one all of them), shaped as [`part_bodies`].
fn part_open_bodies(cx: &Cx) -> Vec<PartBody> {
    use kangal_kernel::brep::BodyKind;
    cx.build
        .shapes
        .iter()
        .filter(|shape| {
            !shape.is_mesh()
                && matches!(
                    shape.solid.kind(),
                    Some(BodyKind::Sheet | BodyKind::Wire | BodyKind::Point)
                )
        })
        .filter(|shape| !crate::product::is_context_item(shape.feature))
        .map(|shape| {
            let feature = cx.doc.feature(shape.feature);
            PartBody {
                feature: shape.feature,
                name: feature.map_or_else(String::new, |f| f.name.clone()),
                solid: shape.solid.clone(),
                mesh: None,
                hidden: feature.is_some_and(|f| f.hidden),
                appearance: appearance(&cx.doc, shape.feature),
            }
        })
        .collect()
}

/// Smallest tolerances the dialog accepts: finer ones only make huge files.
const MIN_LINEAR: f64 = 1e-4;
const MIN_ANGULAR: f64 = 0.5 * std::f64::consts::PI / 180.0;

const FORMAT_KEYS: [&str; 10] = [
    "fmt_stl_binary",
    "fmt_stl_ascii",
    "fmt_obj",
    "fmt_3mf",
    "fmt_iges",
    "fmt_iges_brep",
    "fmt_step",
    "fmt_step_ap242",
    "fmt_glb",
    "fmt_page",
];

const QUALITY_KEYS: [&str; 5] = [
    "export_coarse",
    "export_normal",
    "export_fine",
    "export_very_fine",
    "export_own",
];
/// What a mesh file of a product holds.
const FILES_KEYS: [&str; 2] = ["export_whole", "export_each"];
const UNIT_KEYS: [&str; 4] = ["unit_mm", "unit_m", "unit_inch", "unit_cm"];

/// What a triangle count was computed for: the bodies, whether hidden ones
/// count, linear and angular tolerance bits.
type CountKey = (Vec<FeatureId>, bool, u64, u64);

/// A body meshed coarser than asked, and how far off it may be (mm).
type Coarser = (String, f64);

/// The meshes made for some settings.
type Meshed = (CountKey, Vec<Body>, Vec<Coarser>);

pub struct ExportCommand {
    set: ExportSettings,
    /// The bodies to export; none is every visible body.
    picked: Vec<FeatureId>,
    /// The bodies selected before the command, still to be offered to it.
    offered: Vec<FeatureId>,
    /// A body was picked in the dialog: the first such pick takes the place
    /// of what was selected before, the next ones add to it.
    chose: bool,
    /// The bodies of the part when the dialog opened (and after each pick).
    bodies: Vec<PartBody>,
    /// Its sheets, wires and points.
    open: Vec<PartBody>,
    document: String,
    /// The document is a product, written as a whole.
    product: bool,
    /// A mesh file for each part of it.
    each: bool,
    /// The meshes for the current settings, and which bodies are coarser than
    /// asked: what is counted is what is written.
    meshed: RefCell<Option<Meshed>>,
}

impl ExportCommand {
    pub fn new(format: Format) -> Self {
        ExportCommand {
            set: ExportSettings::new(format),
            picked: Vec::new(),
            offered: Vec::new(),
            chose: false,
            bodies: Vec::new(),
            open: Vec::new(),
            document: String::new(),
            product: false,
            each: false,
            meshed: RefCell::new(None),
        }
    }

    /// The bodies the file will hold: for IGES the B-rep bodies of every
    /// kind (no meshes), for STEP those and the meshes, else the solids,
    /// surfaces and meshes.
    fn chosen(&self) -> Vec<&PartBody> {
        self.bodies
            .iter()
            .chain(&self.open)
            .filter(|b| self.cannot_hold(b).is_none())
            .filter(|b| match self.picked.as_slice() {
                [] => self.set.hidden || !b.hidden,
                picked => picked.contains(&b.feature),
            })
            .collect()
    }

    fn meshes(&self) -> (Vec<Body>, Vec<Coarser>) {
        let mut coarser = Vec::new();
        let bodies = self.chosen().into_iter().map(|b| Body {
            name: b.name.clone(),
            mesh: match &b.mesh {
                Some(m) => m.clone(),
                None => {
                    let (mesh, off) = export::budget::mesh_within(&b.solid, self.set.tolerance);
                    coarser.extend(off.map(|off| (b.name.clone(), off)));
                    mesh
                }
            },
            beams: None,
            appearance: Some(b.appearance.clone()).filter(|a| !a.is_empty()),
        });
        let bodies = bodies.collect();
        (bodies, coarser)
    }

    /// Whether the format takes unit, scale, ground and axis: a light copy
    /// says itself what it is in.
    fn is_placed(&self) -> bool {
        !self.set.format.is_brep() && !self.set.format.is_light()
    }

    /// The file's name: the one body's when one was picked, else the
    /// document's.
    fn file_name(&self) -> String {
        match (self.picked.as_slice(), self.chosen().as_slice()) {
            ([_], [one]) if !one.name.is_empty() => one.name.clone(),
            _ => self.document.clone(),
        }
    }

    /// Meshes the bodies, unless they are for these settings already.
    fn mesh(&self) {
        let key = (
            self.picked.clone(),
            self.set.hidden,
            self.set.tolerance.linear.to_bits(),
            self.set.tolerance.angular.to_bits(),
        );
        if self.meshed.borrow().as_ref().is_some_and(|m| m.0 == key) {
            return;
        }
        let (bodies, coarser) = self.meshes();
        *self.meshed.borrow_mut() = Some((key, bodies, coarser));
    }

    fn triangle_count(&self) -> usize {
        self.mesh();
        let known = self.meshed.borrow();
        let bodies = known.iter().flat_map(|m| &m.1);
        bodies.map(|b| b.mesh.tris.len()).sum()
    }
}

impl Command for ExportCommand {
    fn id(&self) -> &'static str {
        "export"
    }

    fn prompt(&self) -> &'static str {
        "prompt_export"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Body),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.product = cx.doc.is_product();
        if !self.product {
            self.bodies = part_bodies(cx);
            self.open = part_open_bodies(cx);
        }
        self.document = cx.doc.state.name.clone();
        let selected = cx.selection.iter().filter_map(|item| match item {
            SelItem::Feature(id) | SelItem::Sub { feature: id, .. } => Some(*id),
            _ => None,
        });
        self.offered = selected
            .map(|id| cx.build.shape(id).map_or(id, |s| s.feature))
            .collect();
        if let Some(last) = cx.memory.export {
            self.set = last;
        }
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let mut fields = vec![Field {
            key: "f_format",
            value: FieldValue::Choice {
                selected: Format::ALL
                    .iter()
                    .position(|f| *f == self.set.format)
                    .unwrap_or(0),
                options: &FORMAT_KEYS,
            },
        }];
        if !self.product {
            fields.push(Field {
                key: "f_export_body",
                value: FieldValue::Slot {
                    filled: match self.picked.as_slice() {
                        [] => None,
                        [one] => Some(Pick::Feature(*one)),
                        several => Some(Pick::Several(several.len())),
                    },
                    active: true,
                },
            });
        } else if self.is_placed() {
            fields.push(Field {
                key: "f_export_files",
                value: FieldValue::Choice {
                    options: &FILES_KEYS,
                    selected: usize::from(self.each),
                },
            });
        }
        if !self.set.format.is_brep() {
            fields.push(Field {
                key: "f_export_quality",
                value: FieldValue::Choice {
                    options: &QUALITY_KEYS,
                    selected: Quality::of(self.set.tolerance)
                        .and_then(|q| Quality::ALL.iter().position(|x| *x == q))
                        .unwrap_or(Quality::ALL.len()),
                },
            });
        }
        fields.push(Field {
            key: "f_linear_tolerance",
            value: FieldValue::Length(self.set.tolerance.linear),
        });
        if !self.set.format.is_brep() {
            fields.push(Field {
                key: "f_angular_tolerance",
                value: FieldValue::Angle(self.set.tolerance.angular),
            });
        }
        if !self.set.format.is_brep() && !self.product {
            fields.push(Field {
                key: "f_triangles",
                value: FieldValue::Count(self.triangle_count()),
            });
        }
        if !self.set.format.is_brep() && !self.coarser().is_empty() {
            fields.push(Field {
                key: "f_export_coarser",
                value: FieldValue::Text,
            });
        }
        if !self.left_out().is_empty() {
            fields.push(Field {
                key: "f_export_without",
                value: FieldValue::Text,
            });
        }
        fields.push(more_heading());
        if self.is_placed() {
            fields.extend([
                Field {
                    key: "f_export_unit",
                    value: FieldValue::Choice {
                        options: &UNIT_KEYS,
                        selected: LengthUnit::ALL
                            .iter()
                            .position(|u| *u == self.set.unit)
                            .unwrap_or(0),
                    },
                },
                Field {
                    key: "f_export_scale",
                    value: FieldValue::Number(self.set.scale),
                },
                Field {
                    key: "f_export_grounded",
                    value: FieldValue::Bool(self.set.grounded),
                },
                Field {
                    key: "f_export_y_up",
                    value: FieldValue::Bool(self.set.y_up),
                },
            ]);
        }
        fields.push(Field {
            key: "f_export_hidden",
            value: FieldValue::Bool(self.set.hidden),
        });
        fields
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            "f_export_without" => self.left_out_text(lang, &[]),
            "f_export_coarser" => left_out::coarser_text(&self.coarser()),
            _ => String::new(),
        }
    }

    /// A 3MF is in millimetres; with bodies picked, those are what is
    /// written, hidden or not.
    fn field_enabled(&self, key: &str) -> bool {
        match key {
            "f_export_unit" => self.set.format != Format::ThreeMf,
            "f_export_hidden" => self.picked.is_empty(),
            _ => true,
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (
                "f_format",
                FieldValue::Choice {
                    selected: index, ..
                },
            ) => {
                if let Some(f) = Format::ALL.get(index) {
                    self.set.format = *f;
                }
            }
            ("f_export_files", FieldValue::Choice { selected, .. }) => self.each = selected == 1,
            ("f_linear_tolerance", FieldValue::Length(v)) if v.is_finite() => {
                self.set.tolerance.linear = v.max(MIN_LINEAR)
            }
            ("f_angular_tolerance", FieldValue::Angle(v)) if v.is_finite() => {
                self.set.tolerance.angular = v.max(MIN_ANGULAR)
            }
            ("f_export_body", FieldValue::Slot { filled, .. }) => match filled {
                Some(Pick::Feature(id)) => self.picked = vec![id],
                Some(_) => {}
                None => {
                    self.picked.clear();
                    self.chose = true;
                }
            },
            ("f_export_quality", FieldValue::Choice { selected, .. }) => {
                // The last one, the user's own, keeps the tolerances.
                if let Some(q) = Quality::ALL.get(selected) {
                    self.set.tolerance = q.tolerance();
                }
            }
            ("f_export_unit", FieldValue::Choice { selected, .. }) => {
                if let Some(u) = LengthUnit::ALL.get(selected) {
                    self.set.unit = *u;
                }
            }
            ("f_export_scale", FieldValue::Number(v)) if v.is_finite() && v > 0.0 => {
                self.set.scale = v
            }
            ("f_export_grounded", FieldValue::Bool(b)) => self.set.grounded = b,
            ("f_export_y_up", FieldValue::Bool(b)) => self.set.y_up = b,
            ("f_export_hidden", FieldValue::Bool(b)) => self.set.hidden = b,
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if self.product {
            return Flow::Continue;
        }
        if let SelItem::Feature(id) = item {
            // A pad or pocket stands for the body whose solid holds it; a
            // second pick takes a body out again.
            let body = cx.build.shape(*id).map_or(*id, |s| s.feature);
            if !self.chose {
                if let Some(at) = self.offered.iter().position(|b| *b == body) {
                    self.offered.remove(at);
                    if !self.picked.contains(&body) {
                        self.picked.push(body);
                    }
                    return Flow::Continue;
                }
                self.chose = true;
                self.picked.clear();
            }
            match self.picked.iter().position(|b| *b == body) {
                Some(at) => {
                    self.picked.remove(at);
                }
                None => self.picked.push(body),
            }
        }
        Flow::Continue
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.product {
            if self.set.format.is_brep() && self.set.format.step_schema().is_none() {
                return Err("err_export_iges_product");
            }
            cx.memory.export = Some(self.set);
            cx.assembly_export = Some(AssemblyExport {
                settings: self.set,
                each: self.each && self.is_placed(),
            });
            return Ok(Flow::Finish);
        }
        if let Some(schema) = self.set.format.step_schema() {
            return self.ok_step(cx, schema);
        }
        if self.set.format.is_light() {
            return self.ok_light(cx);
        }
        if self.chosen().is_empty() {
            return Err(self.nothing());
        }
        if self.set.format.is_brep() {
            let items: Vec<(String, Solid)> = self
                .chosen()
                .into_iter()
                .map(|b| (b.name.clone(), b.solid.clone()))
                .collect();
            let name = self.file_name();
            let style = if self.set.format == Format::IgesBrep {
                export::iges::Style::Brep
            } else {
                export::iges::Style::Trimmed
            };
            let file = format!("{name}.{}", self.set.format.extension());
            // Colours where the body has one, named after its material.
            let colours: Vec<_> = self
                .chosen()
                .into_iter()
                .map(|b| {
                    let a = &b.appearance;
                    a.colour.map(|c| (c, a.material.clone()))
                })
                .collect();
            let bytes = export::iges::write_coloured(
                &items,
                &colours,
                style,
                &file,
                self.set.tolerance.linear,
            )
            .map_err(|_| "err_export_iges")?;
            cx.note = self.left_out_note(&[]);
            cx.memory.export = Some(self.set);
            cx.file_request = Some(FileRequest::Export {
                name,
                extension: self.set.format.extension(),
                bytes,
            });
            return Ok(Flow::Finish);
        }
        if self.triangle_count() == 0 {
            return Err(self.nothing());
        }
        let meshed = self.meshed.take();
        let (_, mut bodies, coarser) = meshed.ok_or("err_nothing_to_export")?;
        // 3MF writes a lattice result as beams (its Beam Lattice
        // extension), clipped to the body, and its skin as triangles.
        if self.set.format == Format::ThreeMf {
            for (body, part) in bodies.iter_mut().zip(self.chosen()) {
                body.beams = crate::implicit::made_of(&cx.build, part.feature)
                    .and_then(|m| crate::implicit::beams(&m))
                    .map(std::sync::Arc::new);
            }
        }
        self.set.place(&mut bodies);
        let name = self.file_name();
        cx.note = self.mesh_note(&coarser);
        cx.memory.export = Some(self.set);
        cx.file_request = Some(FileRequest::Export {
            name,
            extension: self.set.format.extension(),
            bytes: export::encode(self.set.format, &bodies),
        });
        Ok(Flow::Finish)
    }

    fn reads_textures(&self) -> bool {
        self.set.format == Format::ThreeMf
    }
}

impl ExportCommand {
    fn step_options(&self, schema: export::step::Schema) -> export::step::Options {
        export::step::Options {
            schema,
            tolerance: self.set.tolerance.linear.min(STEP_FIT),
            ..export::step::Options::default()
        }
    }

    /// OK for STEP: the part's bodies with their colours, under the part
    /// number.
    fn ok_step(&mut self, cx: &mut Cx, schema: export::step::Schema) -> Result<Flow, &'static str> {
        let options = self.step_options(schema);
        let model = self.model(cx)?;
        let name = self.file_name();
        let file = format!("{name}.stp");
        let written =
            export::step::write(&model, &options, &file).map_err(|_| "err_export_step")?;
        cx.note = self.left_out_note(&written.skipped);
        cx.memory.export = Some(self.set);
        cx.file_request = Some(FileRequest::Export {
            name,
            extension: "stp",
            bytes: written.bytes,
        });
        Ok(Flow::Finish)
    }

    /// OK for the light copy, alone or with a viewer round it.
    fn ok_light(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let tolerance = self.set.tolerance;
        let model = self.model(cx)?;
        let page = self.set.format == Format::Page;
        let written = match page {
            true => {
                let left = self.left_out();
                let hidden = left.iter().filter(|l| l.1 == left_out::Why::Hidden);
                let about = hand_over::about(cx, hidden.count());
                export::page::write(&model, tolerance, &about)
            }
            false => export::gltf::write(&model, tolerance),
        };
        let written = written.map_err(|e| match e {
            export::gltf::GltfError::Empty => self.nothing(),
            e => hand_over::refusal(e),
        })?;
        cx.note = self.mesh_note(&written.coarser);
        if page {
            cx.note = hand_over::page_note(cx.note.take(), written.bytes.len());
        }
        cx.memory.export = Some(self.set);
        cx.file_request = Some(FileRequest::Export {
            name: self.file_name(),
            extension: self.set.format.extension(),
            bytes: written.bytes,
        });
        Ok(Flow::Finish)
    }

    /// The bodies chosen with their colours, under the part number.
    fn model(&self, cx: &Cx) -> Result<export::step::Model, &'static str> {
        let chosen = self.chosen();
        if chosen.is_empty() {
            return Err(self.nothing());
        }
        let bodies: Vec<export::step::Body> = chosen
            .iter()
            .filter_map(|b| {
                let shape = cx.build.shapes.iter().find(|s| s.feature == b.feature)?;
                Some(step_body(&cx.doc, shape, &b.name))
            })
            .collect();
        let part_number = match crate::part_number::of(&cx.doc) {
            "" => self.document.clone(),
            pn => pn.to_owned(),
        };
        let description = cx
            .doc
            .state
            .properties
            .description
            .clone()
            .unwrap_or_default();
        let mut model = export::step::Model::part(&part_number, &description, bodies);
        // The bodies in the file are those there is a shape of.
        let made = |id: &crate::doc::FeatureId| cx.build.shapes.iter().any(|s| s.feature == *id);
        let order: Vec<_> = chosen.iter().map(|b| b.feature).filter(made).collect();
        model.products[0].notes = crate::part_notes::for_step(&cx.doc, &cx.build, &order);
        Ok(model)
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! File > Import into the part being edited (docs/design/import.md): the
//! front end read a foreign file (`FileRequest::Import`) and hands its bytes
//! here.
//!
//! - A mesh or a cloud of points opens the Import Mesh dialog for its unit; OK adds `Mesh.n`
//!   to the geometrical set in work (or the last one, or a new one).
//! - A STEP or IGES file adds one dead solid `Solid.n` per solid it holds
//!   to the body in work, as one undo step. The solids of an assembly come
//!   in placed where the assembly has them. Its skins, curves and points go
//!   into geometrical sets (import_loose.rs) in the same step.
//!
//! A file that cannot be read leaves the part as it was and shows a notice
//! naming why (an entity and its count, a line).

use crate::command::FileRequest;
use crate::doc::{Document, FeatureId, FeatureKind, Problem};
use crate::graphics::Graphics;
use crate::import::{
    self, points, step, DatumSolid, FileKind, ImportError, MeshBody, StoredSolid, Taking,
};
use crate::import_loose;
use crate::mesh_tools::cloud::{self, CloudError};
use crate::naming::{FaceName, Role};
use crate::options::{
    table::{IMPORT_CURVES, IMPORT_EXACT, IMPORT_SURFACES, IMPORT_UNIT},
    Options,
};
use crate::session::Session;
use crate::sketch::ElementId;
use kangal_kernel::brep::Solid;

/// A failed import as a notice: its key, with what it is about.
pub(crate) fn problem(e: ImportError) -> (&'static str, Problem) {
    (
        e.key,
        Problem::Product {
            key: e.key,
            detail: e.detail,
        },
    )
}

/// The mesh feature a file of triangles or points, or the path file of a printer makes (in
/// mm until the dialog says otherwise), and what is to be said of it.
pub(crate) fn mesh_of(
    name: &str,
    bytes: &[u8],
) -> Result<(MeshBody, Option<ImportError>), ImportError> {
    let (mesh, note) = match FileKind::of_name(name) {
        Some(FileKind::Path) => {
            let (mesh, said) = import::beads::read(bytes)?;
            (mesh, Some(ImportError::new("note_path_read", said)))
        }
        _ => (triangles(points::read(name, bytes)?)?, None),
    };
    let body = MeshBody {
        unit: import::LengthUnit::Mm,
        source: file_name(name),
        mesh: mesh.into(),
    };
    Ok((body, note))
}

/// The triangles of `found`: bare points get a surface through them.
fn triangles(found: points::Scanned) -> Result<import::mesh::MeshData, ImportError> {
    let cloud = match found {
        points::Scanned::Mesh(mesh) => return Ok(mesh),
        points::Scanned::Points(cloud) => cloud,
    };
    let sides = Some(&cloud.normals[..]).filter(|n| !n.is_empty());
    cloud::mesh(&cloud.points, sides).map_err(|e| {
        let key = match e {
            CloudError::Stopped => "err_stopped",
            CloudError::TooFew | CloudError::NoSurface => "err_scan_no_skin",
        };
        ImportError::new(key, cloud.points.len().to_string())
    })
}

/// The dead-solid feature of `solid` read from `name`.
pub(crate) fn datum_of(name: &str, solid: &Solid) -> Result<FeatureKind, ImportError> {
    let stored = StoredSolid::of(solid)
        .ok_or_else(|| ImportError::new("err_step_bad_solid", "it cannot be stored".into()))?;
    Ok(FeatureKind::DatumSolid(DatumSolid {
        source: file_name(name),
        solid: stored.into(),
        link: None,
    }))
}

/// The solids of a STEP model, their own names and their colours: a part's as
/// they are; for an assembly those of every placed part.
pub(crate) fn placed(model: &step::Model) -> Vec<(Option<&str>, Solid, &step::Look)> {
    let own = |b: (_, &Solid, _)| (b.0, b.1.clone(), b.2);
    if model.instances.is_empty() {
        let bodies = model.parts.iter().flat_map(step::Part::bodies);
        return bodies.map(own).collect();
    }
    let mut out = Vec::new();
    for i in &model.instances {
        let bodies = model.parts[i.part].bodies();
        out.extend(bodies.map(|(name, s, look)| (name, s.transformed(&i.placement), look)));
    }
    out
}

/// The solids of one opened file in a new part: the first in PartBody, each
/// other in a body of its own, so that two that touch stay two. Bodies of a
/// part of several take the names the file gives them.
pub(crate) fn add_bodies<'a>(
    doc: &mut Document,
    file: &str,
    bodies: impl Iterator<Item = (Option<&'a str>, &'a Solid, &'a step::Look)>,
) -> Result<(), ImportError> {
    let bodies: Vec<_> = bodies.collect();
    let several = bodies.len() > 1;
    for (i, (name, solid, look)) in bodies.into_iter().enumerate() {
        let kind = datum_of(file, solid)?;
        let id = if i == 0 {
            if let Some(body) = doc.main_body().filter(|_| several) {
                doc.name_body(body, name);
            }
            doc.add("Solid", kind)
        } else {
            doc.add_body_of(name, "Solid", kind)
        };
        paint(doc, id, look);
    }
    Ok(())
}

/// Paints dead solid `id` with the colours its STEP file gives: the solid's
/// colour on the feature, a face painted otherwise as an override of that face
/// (named by its place in the stored solid).
pub(crate) fn paint(doc: &mut Document, id: FeatureId, look: &step::Look) {
    let g = &mut doc.state.graphics;
    if let Some(fill) = look.body {
        g.set(
            id,
            Graphics {
                fill: Some(fill),
                ..g.of(id)
            },
        );
    }
    for &(k, fill) in &look.faces {
        let face = FaceName::new(id, Role::Imported, ElementId(k as u32 + 1), 0);
        g.set_face(
            face,
            Graphics {
                fill: Some(fill),
                ..g.of_face(&face)
            },
        );
    }
}

/// The last part of a location: what a feature keeps of where it came from
/// (never the folders: they are the user's).
pub(crate) fn file_name(name: &str) -> String {
    name.rsplit(['/', '\\']).next().unwrap_or(name).to_owned()
}

impl Session {
    /// File > Import: lets the user choose a mesh, STEP or IGES file; its bytes
    /// come back through [`Session::import_file`].
    pub(crate) fn request_import(&mut self) {
        self.replace_solid = None;
        self.cx.file_request = Some(FileRequest::Import);
    }

    /// The one selected imported solid, surface or curve (`Solid.n`,
    /// `Surface.n`, `Curve.n`, `Point.n`), for Replace from File.
    pub(crate) fn replaceable_solid(&self) -> Option<FeatureId> {
        let mut selected = self.cx.selected_features();
        let id = selected.next()?;
        if selected.next().is_some() {
            return None;
        }
        matches!(
            self.cx.doc.feature(id).map(|f| &f.kind),
            Some(FeatureKind::DatumSolid(_) | FeatureKind::DatumShape(_))
        )
        .then_some(id)
    }

    /// Replace from File on the selected `Solid.n`: the user chooses a STEP or
    /// IGES file (a newer version of the one it came from); its solid takes
    /// the place of the stored one.
    pub(crate) fn request_replace_solid(&mut self) {
        match self.replaceable_solid() {
            Some(id) => {
                self.cancel();
                self.replace_solid = Some(id);
                self.cx.file_request = Some(FileRequest::Import);
            }
            None => self.give_notice("err_replace_solid_pick", None),
        }
    }

    /// Does an imported solid wait for the file Replace from File asked for?
    pub fn awaits_new_version(&self) -> bool {
        self.replace_solid.is_some()
    }

    /// The front end read the foreign file `name` (its location or file
    /// name) for File > Import into this part. False, with a notice, when
    /// it could not be imported.
    pub fn import_file(&mut self, name: &str, bytes: &[u8]) -> bool {
        if std::mem::take(&mut self.artisan_desk.awaits_file) || Session::is_block_file(name) {
            return self.insert_block_file(bytes);
        }
        // Image Texture's Load Image...: the PNG goes to its Image row.
        if self.active_id() == Some("gt_image_texture") {
            let text = format!("{name}|{}", crate::surface_texture::base64_encode(bytes));
            self.set_field_text(crate::surface_texture::IMAGE_ROW, &text);
            return self.error.is_none();
        }
        // The recorded sound of a study: the file goes to its row.
        if self.reads_recording() {
            let text = format!("{name}|{}", crate::surface_texture::base64_encode(bytes));
            self.set_field_text(crate::analysis::RECORDING_ROW, &text);
            return self.error.is_none();
        }
        // Design Table's Open File...: the table's text goes to the dialog
        // with where it came from.
        if self.active_id() == Some("know_design_table") {
            let Ok(text) = std::str::from_utf8(bytes) else {
                self.give_notice("err_dt_not_text", None);
                return false;
            };
            let text = format!("{name}\n{text}");
            self.set_field_text(crate::params::table::FILE_ROW, &text);
            return self.error.is_none();
        }
        // Curve from a Table's Open File..., likewise.
        if self.reads_curve_table() {
            return self.import_curve_table(name, bytes);
        }
        // A drawing takes DXF files (Insert DXF).
        if self.cx.doc.is_drawing() {
            return self.drawing_import(name, bytes);
        }
        // A sketch takes the outlines of a DXF or SVG file.
        if self.cx.active_sketch.is_some() && import::drawn::is_drawn(name) {
            return self.sketch_import(name, bytes);
        }
        let replace = self.replace_solid.take();
        self.cancel();
        let done = match (FileKind::of_name(name), replace) {
            (Some(FileKind::Mesh | FileKind::Path), Some(_)) => {
                Err(ImportError::new("err_replace_solid_kind", file_name(name)))
            }
            (Some(FileKind::Mesh | FileKind::Path), None) => {
                mesh_of(name, bytes).and_then(|(data, note)| self.import_mesh(data).map(|()| note))
            }
            (Some(kind), Some(id)) => self.replace_step(id, kind, name, bytes),
            (Some(kind), None) => self.import_step(kind, name, bytes),
            (None, _) => Err(ImportError::new(import::refusal(name), file_name(name))),
        };
        match done {
            Ok(note) => {
                if let Some(note) = note {
                    let (key, p) = problem(note);
                    self.give_notice(key, Some(p));
                }
                true
            }
            Err(e) => {
                let (key, p) = problem(e);
                self.give_notice(key, Some(p));
                false
            }
        }
    }

    /// Is a dialog open that takes a recorded sound?
    pub(crate) fn reads_recording(&self) -> bool {
        self.cx.doc.analysis().is_some()
            && self.dialog_row(crate::analysis::RECORDING_ROW).is_some()
    }

    /// Does what runs now, or the document as it is, take the file `name`
    /// from a script that sends it, without File > Import being asked first?
    pub fn takes_file(&self, name: &str) -> bool {
        let asking = matches!(
            self.active_id(),
            Some("gt_image_texture" | "know_design_table" | "sketch_insert_file")
        );
        asking
            || self.reads_recording()
            || crate::product_file::waits(self.active_id())
            || self.artisan_desk.awaits_file
            || self.reads_curve_table()
            || self.replace_solid.is_some()
            || self.cx.doc.is_drawing()
            || (self.cx.active_sketch.is_some() && import::drawn::is_drawn(name))
    }

    /// The curves of a DXF or SVG file go to Insert DXF or SVG, which is
    /// started when it does not run yet.
    fn sketch_import(&mut self, name: &str, bytes: &[u8]) -> bool {
        const COMMAND: &str = "sketch_insert_file";
        match import::drawn::read(name, bytes) {
            Ok(drawn) => self.cx.sketch_file = Some((file_name(name), drawn)),
            Err(e) => {
                self.give_notice_of(e.key, e.detail);
                return false;
            }
        }
        if self.active_id() != Some(COMMAND) && !self.run(COMMAND) {
            self.cx.sketch_file = None;
            return false;
        }
        if let Some(cmd) = self.active.as_mut() {
            cmd.sync(&mut self.cx);
        }
        self.generation += 1;
        true
    }

    /// Opens the Import Mesh dialog on `data`.
    pub(crate) fn import_mesh(&mut self, data: MeshBody) -> Result<(), ImportError> {
        if self.cx.doc.is_product() {
            return Err(ImportError::new("err_import_product", String::new()));
        }
        self.cx.exit_sketch();
        self.active = Some((crate::registry::openers().import_mesh)(data));
        Ok(())
    }

    /// Replace from File: the one solid of STEP or IGES file `name` becomes the
    /// stored solid of dead solid `id` (its name, place and id stay), one
    /// undo step. Features on faces that are there unchanged stay on them,
    /// whatever their order in the new file; the others fail in Update
    /// Diagnosis, where Mend Lost Picks proposes new faces
    /// (`Document::replace_solid`).
    fn replace_step(
        &mut self,
        id: FeatureId,
        kind: FileKind,
        name: &str,
        bytes: &[u8],
    ) -> Result<Option<ImportError>, ImportError> {
        let (model, note) = read_brep(kind, bytes, name, &self.cx.options)?;
        let count = |key, n: usize| ImportError::new(key, n.to_string());
        let (kind, look) = match self.cx.doc.feature(id).map(|f| &f.kind) {
            Some(FeatureKind::DatumSolid(_)) => match &placed(&model)[..] {
                [(_, solid, look)] => (datum_of(name, solid)?, (*look).clone()),
                other => return Err(count("err_replace_solid_count", other.len())),
            },
            // Of the same kind: a curve does not take the place of a surface.
            Some(FeatureKind::DatumShape(old)) => {
                let mut alike = import_loose::of_model(name, &model)?;
                alike.retain(|l| l.kind.base_name() == old.base_name());
                match <[_; 1]>::try_from(alike) {
                    Ok([one]) => (FeatureKind::DatumShape(one.kind), one.look.clone()),
                    Err(other) => return Err(count("err_replace_shape_count", other.len())),
                }
            }
            _ => return Err(ImportError::new("err_replace_solid_pick", String::new())),
        };
        self.cx.exit_sketch();
        // Tried on a copy: a refused one leaves no undo step.
        let mut trial = self.cx.doc.without_history();
        (trial.replace_solid(id, kind)).map_err(|e| ImportError::new(e.key, String::new()))?;
        self.cx.doc.checkpoint();
        self.cx.doc.state = trial.state;
        paint(&mut self.cx.doc, id, &look);
        self.cx.select_only(id);
        self.refresh();
        Ok(note)
    }

    /// Adds the solids of a STEP or IGES file as dead solids and its skins and
    /// curves in geometrical sets, one undo step; the notice of what did not
    /// come in as the file has it.
    fn import_step(
        &mut self,
        kind: FileKind,
        name: &str,
        bytes: &[u8],
    ) -> Result<Option<ImportError>, ImportError> {
        if self.cx.doc.is_product() {
            return Err(ImportError::new("err_import_product", String::new()));
        }
        let (model, note) = read_brep(kind, bytes, name, &self.cx.options)?;
        let solids = placed(&model);
        // A set in work takes everything but solids.
        let in_set = self.cx.doc.set_is_in_work();
        if in_set && !solids.is_empty() {
            return Err(ImportError::new("err_in_work_set", String::new()));
        }
        let father = (self.cx.doc.in_work_container()).filter(|_| in_set);
        let loose = import_loose::of_model(name, &model)?;
        let kinds = solids
            .iter()
            .map(|(own, s, look)| Ok((*own, datum_of(name, s)?, look)))
            .collect::<Result<Vec<_>, ImportError>>()?;
        self.cx.exit_sketch();
        self.cx.doc.checkpoint();
        let mut last = None;
        let several = kinds.len() > 1;
        for (own, kind, look) in kinds {
            let id = self.cx.doc.add("Solid", kind);
            self.cx.doc.name_body(id, own.filter(|_| several));
            paint(&mut self.cx.doc, id, look);
            last = Some(id);
        }
        let set = import_loose::add(&mut self.cx.doc, father, loose);
        if let Some(id) = last.or(set) {
            self.cx.select_only(id);
        }
        self.refresh();
        Ok(note)
    }
}

/// How the user's options ask for files to be read.
fn taking(options: &Options) -> Taking {
    Taking {
        exact: options.flag(&IMPORT_EXACT),
        unit: import::LengthUnit::ALL[options.choice(&IMPORT_UNIT)],
        skip_surfaces: !options.flag(&IMPORT_SURFACES),
        skip_curves: !options.flag(&IMPORT_CURVES),
    }
}

/// Tells the running operation how far a file is read.
fn teller() -> impl Fn(step::Reached) {
    let progress = crate::progress::current();
    move |at: step::Reached| {
        if let Some(p) = &progress {
            p.step("progress_import", at.solid, at.done, at.faces);
        }
    }
}

/// STEP file `name` without the shapes of the products `leave`
/// (docs/design/import.md, "Choosing before reading").
pub(crate) fn read_without(
    bytes: &[u8],
    name: &str,
    options: &Options,
    leave: &std::collections::HashSet<u64>,
) -> Result<(step::Model, Option<ImportError>), ImportError> {
    let how = taking(options);
    let read = || step::read_without(bytes, name, how, leave, &teller());
    let stopped = |_| Err(ImportError::new("err_import_stopped", String::new()));
    let model = crate::progress::stoppable(read).unwrap_or_else(stopped)?;
    let note = model.remark();
    Ok((model, note))
}

/// [`import::read_brep`] for a kind that is one, as the user's options ask.
pub(crate) fn read_brep(
    kind: FileKind,
    bytes: &[u8],
    name: &str,
    options: &Options,
) -> Result<(step::Model, Option<ImportError>), ImportError> {
    let how = taking(options);
    crate::progress::stoppable(|| import::read_brep(kind, bytes, name, how, &teller()))
        .unwrap_or_else(|_| Some(Err(ImportError::new("err_import_stopped", String::new()))))
        .unwrap_or_else(|| Err(ImportError::new("err_import_kind", file_name(name))))
}

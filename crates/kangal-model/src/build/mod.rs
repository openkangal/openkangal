// SPDX-License-Identifier: AGPL-3.0-or-later
//! Update (regeneration): applies the features, in order, to the kernel.
//!
//! Every pad and shaft adds to, every pocket and groove removes from, the
//! single solid of its body with the kernel booleans
//! (docs/design/features.md). A feature that fails leaves the body as it was
//! before it; later features are still applied.
//!
//! This file holds the result ([`Build`], [`Shape`]) and the entry points;
//! `update_features` the pass over the features, `apply` the step of one
//! feature, `sketch_place` the planes of sketches, `combine` bodies,
//! `preview` shapes drawn once more.

mod apply;
mod bound;
mod combine;
mod form;
mod graph_step;
mod interrupted;
mod locate;
mod packed;
pub mod placed_measures;
mod preview;
mod sketch_place;
mod thread_remarks;
mod update_features;

pub use apply::{extrusion_tool, pad_solid, revolution_tool};
pub(crate) use apply::{lost_material, tool_alone};
pub(crate) use combine::negative_body;
#[doc(hidden)]
pub use combine::{body_sign, combine_bodies};
pub use form::{Form, Placed};
pub(crate) use locate::{locate, Holder};
pub(crate) use sketch_place::place;
pub use sketch_place::{profile_plane, sketch_plane, support_plane};
#[doc(hidden)]
pub use sketch_place::{sketch_near, tangent_plane};

use crate::body::{self, Body, Detail, Failure};
use crate::doc::{Document, FeatureId, FeatureKind};
use crate::i18n::Lang;
use crate::naming::{FaceName, SubName, SubRef};
use crate::sketch::ElementId;
use crate::timings::{Stopwatch, UpdateTimings};
use crate::update::UpdateCache;
use glam::DVec3;
use kangal_kernel::brep::Solid;
use kangal_kernel::bvh::PickIndex;
use kangal_kernel::geom::{Mesh, Plane};
use kangal_kernel::transform::Transform;
use std::sync::{Arc, Weak};
use update_features::build_in;

/// Sketch points closer than this are considered connected (mm).
pub const SKETCH_TOL: f64 = 1e-6;

/// The displayed result of a body: its solid, mesh and names.
///
/// Shared, not copied: a clone is one more handle on the same data, so the
/// update cache, the build, a product's view (its moved part shapes) and a
/// part edited in context hold each shape once. Its fields are read through
/// [`ShapeData`]; a shape never changes once made.
#[derive(Clone, Debug)]
pub struct Shape(Arc<ShapeData>);

impl Shape {
    pub fn new(data: ShapeData) -> Self {
        Self(Arc::new(data))
    }

    /// Do `a` and `b` share their data (one shape, two handles)?
    pub fn ptr_eq(a: &Shape, b: &Shape) -> bool {
        Arc::ptr_eq(&a.0, &b.0)
    }

    /// Tells this shape again without keeping it.
    pub fn mark(&self) -> ShapeMark {
        ShapeMark(Arc::downgrade(&self.0))
    }
}

/// Tells a shape again, for what was worked out of it, and does not keep it.
#[derive(Clone, Debug)]
pub struct ShapeMark(Weak<ShapeData>);

impl ShapeMark {
    pub fn is_of(&self, shape: &Shape) -> bool {
        std::ptr::eq(self.0.as_ptr(), Arc::as_ptr(&shape.0))
    }

    /// Nobody has the shape any more.
    pub fn is_gone(&self) -> bool {
        self.0.strong_count() == 0
    }
}

impl std::ops::Deref for Shape {
    type Target = ShapeData;
    fn deref(&self) -> &ShapeData {
        &self.0
    }
}

/// What a [`Shape`] holds.
#[derive(Debug)]
pub struct ShapeData {
    /// The body (PartBody).
    pub feature: FeatureId,
    pub solid: Solid,
    pub mesh: Placed<Mesh>,
    /// The name of every face of `solid`, in order. `FaceName::feature` is
    /// the sketch-based feature (pad, pocket, shaft, groove) that made the face.
    pub faces: Vec<FaceName>,
    /// Names of faces merged into faces of `solid` ([`Body::merged`]).
    pub merged: Vec<(usize, FaceName)>,
    /// Names of the curves of a wire and the points of a point body
    /// ([`Body::lone`]).
    pub lone: Vec<(SubRef, FaceName)>,
    /// Where a product shows it, from its place in the part.
    pub moved: Option<Transform>,
    /// Picking acceleration over `mesh` and the vertices of `solid`.
    pub index: Placed<PickIndex>,
    /// The shape this one is, moved: a component of a product. What is made
    /// for drawing is then made once for all its places ([`Shape::base`]).
    pub from: Option<(Shape, Transform)>,
}

impl Shape {
    /// The shape the mesh to draw is to be made of, and where it stands.
    pub fn base(&self) -> (&Shape, Option<&Transform>) {
        match &self.from {
            Some((shape, at)) => (shape, Some(at)),
            None => (self, None),
        }
    }

    /// What a copy of this shape moved by `t` comes from.
    pub fn moved_from(&self, t: &Transform) -> (Shape, Transform) {
        match &self.from {
            Some((shape, at)) => (shape.clone(), at.then(t)),
            None => (self.clone(), *t),
        }
    }
}

impl ShapeData {
    /// The shape's names, for [`body::resolve_named`].
    pub fn named(&self) -> body::Named<'_> {
        body::Named {
            solid: &self.solid,
            faces: &self.faces,
            merged: &self.merged,
            lone: &self.lone,
            moved: self.moved.as_ref(),
        }
    }

    /// The name of face `face`, to show; to keep it, [`ShapeData::name_of`].
    pub fn face_name(&self, face: usize) -> SubName {
        SubName::Face(self.faces[face])
    }

    /// The name of edge `edge`: the faces that meet there, numbered when
    /// other edges lie between the same faces (`naming::Meet`).
    pub fn edge_name(&self, edge: usize) -> SubName {
        self.named().name_of(SubRef::Edge(edge))
    }

    pub fn vertex_name(&self, vertex: usize) -> SubName {
        self.named().name_of(SubRef::Vertex(vertex))
    }

    pub fn name_of(&self, sub: SubRef) -> SubName {
        self.named().name_of(sub)
    }

    /// The names of all faces, edges and vertices at once: for a list of
    /// them, where [`ShapeData::name_of`] for each would go over the whole
    /// shape every time.
    pub fn all_names(&self) -> body::AllNames {
        self.named().all_names()
    }

    /// An imported mesh (`FeatureKind::Mesh`): triangles and no B-rep. It
    /// has no faces, edges or vertices to name; it is picked as a whole.
    pub fn is_mesh(&self) -> bool {
        self.solid.faces.is_empty() && self.solid.edges.is_empty() && self.mesh.count() > 0
    }

    /// From where to where it reaches along the axes, as a measure: from its
    /// faces and edges; of a mesh, which has none, its triangles. The box of
    /// `mesh` is a little small for anything round and is for the camera.
    pub fn extents(&self) -> Option<(DVec3, DVec3)> {
        match self.is_mesh() {
            true => self.mesh.bounds(),
            false => body::extents(&self.solid),
        }
    }

    /// Is there such a face, edge or vertex?
    pub fn has(&self, sub: SubRef) -> bool {
        match sub {
            SubRef::Face(f) => f < self.solid.faces.len(),
            SubRef::Edge(e) => e < self.solid.edges.len(),
            SubRef::Vertex(v) => v < self.solid.vertices.len(),
        }
    }

    /// The feature a face, edge or vertex belongs to, as the tree highlights
    /// it: the feature that made the face; for an edge or vertex, the latest
    /// of the features of its faces.
    pub fn owner(&self, name: &SubName) -> FeatureId {
        match name {
            SubName::Face(f) => f.feature,
            SubName::Edge(fs) | SubName::Vertex(fs) => {
                fs.iter().map(|f| f.feature).max().unwrap_or(self.feature)
            }
        }
    }

    /// The faces made by `feature`.
    pub fn faces_of(&self, feature: FeatureId) -> Vec<usize> {
        (0..self.faces.len())
            .filter(|&f| self.faces[f].feature == feature)
            .collect()
    }

    /// Finds the element called `name`. Fails, with an i18n key, when there is
    /// no such element or more than one.
    /// A name whose piece numbers changed still resolves when it is the
    /// only candidate ([`body::resolve_named`]).
    pub fn resolve(&self, name: &SubName) -> Result<SubRef, &'static str> {
        body::resolve_named(&self.named(), name, None)
    }
}

/// A body's solid as it stands at one point of the update.
type BodyState = (FeatureId, Option<Arc<Body>>);

#[derive(Clone, Debug, Default)]
pub struct Build {
    /// One shape per body that has material.
    pub shapes: Vec<Shape>,
    /// Features that failed to update, with an i18n key describing why.
    pub errors: Vec<(FeatureId, &'static str)>,
    /// More about some failures (the faces involved), written out in the
    /// language of the moment by `error_text`.
    pub details: Vec<(FeatureId, Detail)>,
    /// Sketch-based features that updated, with the body their result is in.
    pub members: Vec<(FeatureId, FeatureId)>,
    /// The plane of every sketch that updated, as resolved in update order.
    pub planes: Vec<(FeatureId, Plane)>,
    /// For every sketch-based feature: the body's solid it was applied to (`None`
    /// for the first feature of a body). Previews and redefinition use it.
    pub inputs: Vec<BodyState>,
    /// The final solid of every body (`None`: no material).
    pub bodies: Vec<BodyState>,
    /// Every operated body with the body its boolean lies in (features.md
    /// §12): its result is shown in that body's shape.
    pub absorbed: Vec<(FeatureId, FeatureId)>,
    /// The tool of every Pad, Pocket, Shaft, Groove and Hole whose tool
    /// could be made, as it was applied: patterns re-apply it at their
    /// instances (features.md §13).
    pub tools: Vec<(FeatureId, Arc<Body>)>,
    /// While a feature is updated: the bodies its references may lie on, as
    /// they are at its place in the order (`locate`). Empty afterwards.
    pub(super) reads: Vec<BodyState>,
    /// Features the update did not apply because they come after the In
    /// Work Object in its body, or depend on one that does (features.md
    /// §15): the tree draws them greyed; they are not failures.
    pub not_applied: Vec<FeatureId>,
    /// Bodies whose shape is drawn as their flat pattern (the Fold/Unfold view,
    /// `sheet_metal::unfold_shapes`): their shapes' names are those of the flat
    /// solid, not of the folded body.
    pub unfolded: Vec<FeatureId>,
    /// Features the update did not reach (features.md §14 "The update stops at
    /// a failure"): they come after a failed feature in its body, or read a
    /// failed or not updated feature, or a body that stopped. They have no
    /// result; the body shows the result of its last good feature. The tree
    /// marks them to update; they are not failures.
    pub not_updated: Vec<FeatureId>,
    /// Every reference element (Point, Line, Plane) that updated, with what
    /// it is in space (features.md §16).
    pub refs: Vec<(FeatureId, crate::reference::Resolved)>,
    /// In a product: the instance names of the leaf parts of its
    /// sub-product documents, by part (`product::part_id`), as Check Clash
    /// names them.
    pub part_names: Vec<(u64, String)>,
    /// In a product: the material of each shown solid (by its shape's
    /// feature id), from the part it is an instance of, for Measure
    /// Inertia (materials.md). Empty in a part, whose materials are its
    /// document's.
    pub materials: Vec<(FeatureId, crate::material::Material)>,
    /// For every sketch: the bodies as they were at its place in the update
    /// order (what its projected elements are looked up in, and what may
    /// be projected or snapped to while it is edited).
    pub sketch_inputs: Vec<(FeatureId, Vec<BodyState>)>,
    /// Projected or intersected elements whose source is lost: sketch,
    /// element, reason. They keep their last position
    /// (sketch-projection.md).
    pub broken_links: Vec<(FeatureId, ElementId, &'static str)>,
    /// Sketches whose linked elements the update moved, as it used them:
    /// the session writes them back into the document.
    pub sketch_updates: Vec<(FeatureId, Arc<crate::sketch::Sketch>)>,
    /// What each Artisan feature's graph gave in this update, reading the
    /// part as built before it: the session writes it back into the
    /// feature (artisan-core.md §11).
    pub artisan: Vec<(FeatureId, Arc<crate::artisan::Results>)>,
    /// The kept measures that resolved, with the elements they measure (in the
    /// order of their references).
    pub measures: Vec<(FeatureId, Vec<crate::measure::Element>)>,
    /// Sketches whose constraints cannot be met as they stand (an update
    /// error, `err_sketch_unsolved`), with what the solve blames: their
    /// geometry is not solved, so nothing is built from their profile
    /// (features.md §14, "An unsolved sketch").
    pub unsolved: Vec<(FeatureId, crate::constrain::Unsolved)>,
    /// Every Thread/Tap that updated, with where it is on its face
    /// (thread_tap.md): the solid does not change, this is what the view
    /// draws and agents read.
    pub threads: Vec<(FeatureId, crate::thread_tap::ThreadGeometry)>,
    /// The copies of threads that patterns made with the features carrying
    /// them, in update order (thread_tap.md, "Patterns").
    pub thread_copies: Vec<ThreadCopy>,
    /// Every feature whose result is a sheet, a wire or points (Extract)
    /// that updated, in update order: its result is in `bodies` and
    /// `shapes` under its own id (open-bodies.md, "Results in the core").
    pub geometry: Vec<FeatureId>,
    /// What the update measured on every freeform result that updated:
    /// a Rebuild's deviation, a match's continuity (freeform.rs). Not
    /// stored: every update makes it again.
    pub freeform: Vec<(FeatureId, crate::freeform::Reading)>,
    /// Every Generative Texture result that updated: its expression and
    /// mesh (implicit.rs). A later implicit feature takes in the
    /// expression; the tessellation draws the mesh. Not stored.
    pub implicit: Vec<(FeatureId, Arc<crate::implicit::Made>)>,
    /// The pieces of every Split that keeps them all and the bars of every Frame:
    /// what the Piece features of their bodies take.
    pub pieces: Vec<(FeatureId, Vec<crate::pieces::Found>)>,
    /// How long the update took, feature by feature (diagnostics.md).
    pub timings: UpdateTimings,
    /// The front end interrupted the update (Cancel in its progress
    /// dialog, long-operations.md): the features from where it stopped on
    /// are in `not_updated`, and Update finishes it.
    pub interrupted: bool,
    /// Of every feature that failed, waits or was made with a warning: the
    /// bodies it was made on when that last went well, while the document is
    /// open ([`Build::remember_good`]). What it lost is looked up in them.
    pub last_good: Vec<(FeatureId, Vec<(FeatureId, Arc<Body>)>)>,
    /// The graph of a feature had no time left: its error is no fault of
    /// the design.
    pub timed_out: bool,
}

/// A thread a pattern copied with the feature whose face carries it.
#[derive(Clone, Debug, PartialEq)]
pub struct ThreadCopy {
    pub pattern: FeatureId,
    /// The Thread/Tap feature it copies.
    pub thread: FeatureId,
    /// The pattern's instance number (2, 3, ...).
    pub number: u32,
    /// The face of the copy that carries it, when the body has it under
    /// its copied name.
    pub face: Option<FaceName>,
    pub geometry: crate::thread_tap::ThreadGeometry,
}

impl Build {
    /// What the update measured on the freeform result of `feature`.
    pub fn reading(&self, feature: FeatureId) -> Option<&crate::freeform::Reading> {
        self.freeform
            .iter()
            .find(|(f, _)| *f == feature)
            .map(|(_, r)| r)
    }

    /// The shape holding the result of `feature`: the body itself, or a pad
    /// or pocket that updated (its body's shape); for a body that a boolean
    /// operates, and its features, the standalone body that shows it.
    pub fn shape(&self, feature: FeatureId) -> Option<&Shape> {
        let body = self.home(feature);
        self.shapes.iter().find(|s| s.feature == body)
    }

    /// The standalone body that shows `feature`'s result (`feature` itself
    /// when it is neither an updated feature nor an operated body).
    pub fn home(&self, feature: FeatureId) -> FeatureId {
        let mut body = self
            .members
            .iter()
            .find(|m| m.0 == feature)
            .map_or(feature, |m| m.1);
        for _ in 0..=self.absorbed.len() {
            match self.absorbed.iter().find(|a| a.0 == body) {
                Some(a) => body = a.1,
                None => break,
            }
        }
        body
    }

    /// What reference element `feature` is in space, if it updated.
    pub fn resolved(&self, feature: FeatureId) -> Option<crate::reference::Resolved> {
        self.refs.iter().find(|r| r.0 == feature).map(|r| r.1)
    }

    /// Where the Thread/Tap `feature` is, if it updated.
    pub fn thread(&self, feature: FeatureId) -> Option<&crate::thread_tap::ThreadGeometry> {
        self.threads.iter().find(|t| t.0 == feature).map(|t| &t.1)
    }

    /// The copies of the Thread/Tap `thread` that patterns made.
    pub fn copies_of_thread(&self, thread: FeatureId) -> impl Iterator<Item = &ThreadCopy> {
        self.thread_copies
            .iter()
            .filter(move |c| c.thread == thread)
    }

    /// The thread copy on the face `name` of a body: the Thread/Tap feature
    /// it copies, the pattern and the instance.
    pub fn thread_copy_on(&self, name: &FaceName) -> Option<&ThreadCopy> {
        let same = |a: &FaceName| {
            a.feature == name.feature
                && a.role == name.role
                && a.element == name.element
                && a.instance == name.instance
        };
        self.thread_copies
            .iter()
            .find(|c| c.face.as_ref().is_some_and(same))
    }

    /// What the solve of an unsolved sketch blames, if `sketch` is one.
    pub fn unsolved(&self, sketch: FeatureId) -> Option<&crate::constrain::Unsolved> {
        self.unsolved.iter().find(|u| u.0 == sketch).map(|u| &u.1)
    }

    pub fn error(&self, feature: FeatureId) -> Option<&'static str> {
        self.errors.iter().find(|e| e.0 == feature).map(|e| e.1)
    }

    /// Did `feature` fail (an error that is no warning)?
    pub fn failed(&self, feature: FeatureId) -> bool {
        self.error(feature)
            .is_some_and(|k| !crate::body::is_warning_key(k))
    }

    /// Was `feature` made with a warning (a `warn_` note, its result
    /// kept)?
    pub fn warned(&self, feature: FeatureId) -> bool {
        self.error(feature).is_some_and(crate::body::is_warning_key)
    }

    /// Did any feature fail? One made with a warning did not.
    pub fn any_failed(&self) -> bool {
        self.failures() > 0
    }

    /// How many features failed; one made with a warning is none of them.
    pub fn failures(&self) -> usize {
        let failed = |e: &&(FeatureId, &'static str)| !crate::body::is_warning_key(e.1);
        self.errors.iter().filter(failed).count()
    }

    /// The message of a failed feature: the error, then its details.
    pub fn error_text(&self, lang: Lang, feature: FeatureId) -> Option<String> {
        let text = self.failure(feature)?.text(lang);
        Some(crate::command::readable(&text).into_owned())
    }

    /// Why `feature` failed, if it did.
    pub fn failure(&self, feature: FeatureId) -> Option<Failure> {
        Some(Failure {
            key: self.error(feature)?,
            detail: self
                .details
                .iter()
                .find(|d| d.0 == feature)
                .map(|d| d.1.clone()),
        })
    }

    /// The solid of the body before `feature` was applied; for a feature
    /// being created (`None`), the In Work Object's body as it is now.
    pub fn input(&self, doc: &Document, feature: Option<FeatureId>) -> Option<Arc<Body>> {
        if let Some(f) = feature {
            if let Some((_, input)) = self.inputs.iter().find(|i| i.0 == f) {
                return input.clone();
            }
        }
        let body = match feature {
            Some(f) => doc.body_of(f),
            None => doc.in_work_body(),
        }?;
        self.body(body)
    }

    /// The final solid of `body` (operated or not).
    pub fn body(&self, body: FeatureId) -> Option<Arc<Body>> {
        self.bodies.iter().find(|b| b.0 == body)?.1.clone()
    }

    /// The tool a pad, pocket, shaft, groove or hole applied, if it made one.
    pub fn tool(&self, feature: FeatureId) -> Option<Arc<Body>> {
        self.tools
            .iter()
            .find(|t| t.0 == feature)
            .map(|t| t.1.clone())
    }

    fn fail(&mut self, feature: FeatureId, failure: Failure) {
        self.errors.push((feature, failure.key));
        if let Some(detail) = failure.detail {
            self.details.push((feature, detail));
        }
    }
}

/// A from-scratch update: every feature runs.
pub fn build(doc: &Document) -> Build {
    build_cached(doc, &mut UpdateCache::with_capacity(0, 0))
}

/// The update with the session's cache (features.md §14): a feature whose
/// key is unchanged is not run again, its stored result is used. The result
/// is the same as `build`'s.
pub fn build_cached(doc: &Document, cache: &mut UpdateCache) -> Build {
    let total = Stopwatch::start();
    // Deactivated features, and those after a mid-body In Work Object, are
    // updated as if they were not in the document (features.md §15): what
    // follows reads them as missing, so their absence is in its key.
    let not_applied = doc.after_in_work_features();
    // A feature driven by a broken formula fails (parameters.md §5): it is
    // updated as if it were absent and reports why.
    let formula_failures = doc.formula_failures();
    let broken_formula = |id: FeatureId| formula_failures.iter().any(|(f, _)| *f == id);
    let skipped = |f: &crate::doc::Feature| {
        f.deactivated || not_applied.contains(&f.id) || broken_formula(f.id)
    };
    let full = doc;
    let filtered;
    let doc = if doc.state.features.iter().any(skipped) {
        let mut d = doc.without_history();
        d.state.features.retain(|f| !skipped(f));
        filtered = d;
        &filtered
    } else {
        doc
    };
    let prepare = total.ms();
    // A feature with a broken formula fails where it stands: what comes after
    // it in its body and what reads it are not updated.
    let failed_before: Vec<FeatureId> = formula_failures.iter().map(|(f, _)| *f).collect();
    let mut out = build_in(doc, cache, full, &failed_before);
    if !std::ptr::eq(doc, full) {
        // A message that names a face of a skipped feature (a dress-up
        // built without the edges of a deactivated pad) names it as the
        // user knows it, not by its number.
        for (_, detail) in &mut out.details {
            name_skipped(full, detail);
        }
    }
    out.timings.stages.insert(0, ("prepare", prepare));
    for (id, error) in formula_failures {
        if !out.failed(id) {
            // The failure takes the place of a warning.
            out.errors.retain(|e| e.0 != id);
            out.details.retain(|d| d.0 != id);
            out.fail(
                id,
                Failure {
                    key: "err_formula",
                    detail: Some(crate::body::Detail(vec![crate::body::Word::Formula(error)])),
                },
            );
        }
    }
    out.not_applied = not_applied;
    let watch = Stopwatch::start();
    measures(doc, &mut out);
    thread_remarks::note(doc, &mut out);
    out.timings.stages.push(("measures", watch.ms()));
    out.timings.total_ms = total.ms();
    out
}

/// Writes the names of features left out of the update into `detail`:
/// the update did not see them, so it wrote their numbers.
fn name_skipped(doc: &Document, detail: &mut crate::body::Detail) {
    use crate::body::Word;
    let name = |id: FeatureId, name: &mut String| {
        if let Some(f) = doc.feature(id) {
            if *name == format!("#{}", id.0) {
                name.clone_from(&f.name);
            }
        }
    };
    for word in &mut detail.0 {
        match word {
            Word::Face {
                id,
                feature,
                instance,
                ..
            } => {
                name(*id, feature);
                if let Some((_, of, text)) = instance {
                    name(*of, text);
                }
            }
            Word::Feature { id, name: text } => name(*id, text),
            _ => {}
        }
    }
}

/// The kept measures (measure.md "Keep measure"): each resolves its references
/// against the final model, so the result is what is measured; a lost reference
/// makes it fail. Not cached: a measure only reads shapes.
fn measures(doc: &Document, out: &mut Build) {
    for f in &doc.state.features {
        if let FeatureKind::SurfaceCheck(x) = &f.kind {
            if x.lost(out) {
                out.fail(f.id, "err_measure_lost".into());
            }
            continue;
        }
        let FeatureKind::Measure(def) = &f.kind else {
            continue;
        };
        if out.error(f.id).is_some() {
            continue;
        }
        match crate::measure::kept_elements(doc, out, def) {
            Ok(elements) => out.measures.push((f.id, elements)),
            Err(e) => out.fail(f.id, e.into()),
        }
    }
}

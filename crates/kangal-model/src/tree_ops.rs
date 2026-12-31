// SPDX-License-Identifier: AGPL-3.0-or-later
//! Operations on the specification tree (docs/design/features.md §15):
//! reorder, deactivate and activate, parents and children, copy and paste
//! ("As specified in Part document"). The document side only; the commands
//! and their dialogs are `commands/tree_ops.rs`.

use crate::body::{Detail, Failure, Word};
use crate::doc::{Document, Feature, FeatureId, FeatureKind, Reference};
use crate::graphics::Graphics;
use crate::links::Swap;
use crate::naming::FaceName;
use std::collections::HashMap;

/// The id a broken reference of a pasted feature is given: no feature has
/// it (ids start at 1), so the feature fails at update with
/// `err_ref_missing` and Update Diagnosis shows it.
pub const BROKEN: FeatureId = FeatureId(0);

/// A failure naming one feature (`err_reorder_before_parent`: Sketch.2).
pub(crate) fn named(doc: &Document, key: &'static str, id: FeatureId) -> Failure {
    let name = doc
        .feature(id)
        .map_or_else(|| format!("#{}", id.0), |f| f.name.clone());
    Failure {
        key,
        detail: Some(Detail(vec![Word::Feature { id, name }])),
    }
}

impl FeatureKind {
    /// The counter that numbers this kind of feature, in the part's
    /// `counters`: its base name, except for a Surface Design
    /// result whose base a Part Design feature has too. The two are counted
    /// apart, so a Surface Design Split after a Part Design Split is `Split.1` again
    /// (measured for Split; Symmetry, Scaling and
    /// Intersect are taken to follow it, counting per feature type).
    pub fn counter_key(&self) -> &'static str {
        use crate::operations::Motion;
        match self {
            FeatureKind::SurfaceSplit(_) => "GSD Split",
            FeatureKind::Intersection(_) => "GSD Intersect",
            FeatureKind::Moved(x) => match x.motion {
                Motion::Symmetry(_) => "GSD Symmetry",
                Motion::Scaling(_) => "GSD Scaling",
                _ => self.base_name(),
            },
            _ => self.base_name(),
        }
    }

    /// The base of the names of this kind of feature (`Pad` for `Pad.3`).
    pub fn base_name(&self) -> &'static str {
        match self {
            FeatureKind::Plane(_) => "Plane",
            FeatureKind::Body => "Body",
            FeatureKind::Sketch(_) => "Sketch",
            FeatureKind::Pad(_) => "Pad",
            FeatureKind::Pocket(_) => "Pocket",
            FeatureKind::Shaft(_) => "Shaft",
            FeatureKind::Groove(_) => "Groove",
            FeatureKind::Chamfer(_) => "Chamfer",
            FeatureKind::Hole(_) => "Hole",
            FeatureKind::Translation(_) => "Translation",
            FeatureKind::Rotation(_) => "Rotation",
            FeatureKind::Symmetry(_) => "Symmetry",
            FeatureKind::EdgeFillet(_) => "EdgeFillet",
            FeatureKind::Add(_) => "Add",
            FeatureKind::Remove(_) => "Remove",
            FeatureKind::Intersect(_) => "Intersect",
            FeatureKind::Assemble(_) => "Assemble",
            FeatureKind::RectPattern(_) => "RectPattern",
            FeatureKind::CircPattern(_) => "CircPattern",
            FeatureKind::Mirror(_) => "Mirror",
            FeatureKind::GeometricalSet(_) => "Geometrical Set",
            FeatureKind::AxisSystems => "Axis Systems",
            FeatureKind::RefPoint(_) => "Point",
            FeatureKind::RefLine(_) => "Line",
            FeatureKind::RefPlane(_) => "Plane",
            FeatureKind::AxisSystem(_) => "Axis System",
            FeatureKind::Scaling(_) => "Scaling",
            FeatureKind::AxisToAxis(_) => "Axis To Axis",
            FeatureKind::Affinity(_) => "Affinity",
            FeatureKind::UserPattern(_) => "UserPattern",
            FeatureKind::Measure(_) => "Measure",
            FeatureKind::Shell(_) => "Shell",
            FeatureKind::Thickness(_) => "Thickness",
            // The tree name (CO-1); the kind keeps its name in files.
            FeatureKind::DraftAngle(_) => "Draft",
            FeatureKind::Stiffener(_) => "Stiffener",
            FeatureKind::ThreadTap(_) => "Thread",
            FeatureKind::Rib(_) => "Rib",
            FeatureKind::Slot(_) => "Slot",
            // One tree name for both kinds, one counter; the kinds keep
            // their names in files.
            FeatureKind::MultiSections(_) | FeatureKind::RemovedMultiSections(_) => {
                "Multi-sections Solid"
            }
            FeatureKind::Extract(_) => "Extract",
            FeatureKind::SurfaceExtrude(_) => "Extrude",
            FeatureKind::SurfaceRevolve(_) => "Revolute",
            FeatureKind::Circle(_) => "Circle",
            FeatureKind::Polyline(_) => "Polyline",
            FeatureKind::Sphere(_) => "Sphere",
            FeatureKind::Helix(_) => "Helix",
            FeatureKind::Spline(_) => "Spline",
            FeatureKind::Parallel(_) => "Parallel",
            FeatureKind::Sweep(_) => "Sweep",
            FeatureKind::MultiSectionsSurface(_) => "Multi-sections Surface",
            FeatureKind::Fill(_) => "Fill",
            FeatureKind::Cylinder(_) => "Cylinder",
            FeatureKind::Intersection(_) => "Intersect",
            FeatureKind::Projection(_) => "Project",
            FeatureKind::Boundary(_) => "Boundary",
            FeatureKind::Join(_) => "Join",
            FeatureKind::Healing(_) => "Healing",
            FeatureKind::Invert(_) => "Inverse",
            FeatureKind::Disassemble(_) => "Disassemble",
            FeatureKind::Moved(x) => match x.motion {
                crate::operations::Motion::Translation(_) => "Translate",
                crate::operations::Motion::Rotation(_) => "Rotate",
                crate::operations::Motion::Symmetry(_) => "Symmetry",
                crate::operations::Motion::Scaling(_) => "Scaling",
            },
            FeatureKind::Split(_) => "Split",
            FeatureKind::ThickSurface(_) => "ThickSurface",
            FeatureKind::Layup(_) => "Layup",
            FeatureKind::CloseSurface(_) => "CloseSurface",
            FeatureKind::SurfaceSplit(_) => "Split",
            FeatureKind::Trim(_) => "Trim",
            FeatureKind::DatumSolid(_) => "Solid",
            FeatureKind::Piece(_) => "Piece",
            FeatureKind::MouldHalves(_) => "MouldHalves",
            FeatureKind::DatumShape(x) => x.base_name(),
            FeatureKind::Mesh(_) => "Mesh",
            FeatureKind::Artisan(_) => "Artisan",
            FeatureKind::SmWallOnEdge(_) => "Wall On Edge",
            FeatureKind::SmWall(_) => "Wall",
            FeatureKind::SmCutout(_) => "Cutout",
            FeatureKind::SmFlange(x) => match x.shape {
                crate::doc::SmFlangeShape::Flange => "Flange",
                crate::doc::SmFlangeShape::Hem => "Hem",
                crate::doc::SmFlangeShape::TearDrop => "Tear Drop",
            },
            FeatureKind::SmBendFromFlat(x) if x.step.is_some() => "Joggle",
            FeatureKind::SmBendFromFlat(_) => "Bend From Flat",
            FeatureKind::SmCorners(_) => "Sheet Corners",
            FeatureKind::SmClose(_) => "Close Corner",
            FeatureKind::SmRolled(_) => "Rolled Wall",
            FeatureKind::SmTransition(_) => "Transition",
            FeatureKind::SmFromSolid(_) => "Sheet from Solid",
            FeatureKind::SmStamp(x) => x.base_name(),
            FeatureKind::SmMark(_) => "Sheet Mark",
            FeatureKind::SmOutline(_) => "Wall Outline",
            FeatureKind::SheetMetalParameters(_) => "Sheet Metal Parameter",
            FeatureKind::Rebuild(_) => "Rebuild",
            FeatureKind::ControlPoints(_) => "Control Points",
            FeatureKind::MatchCurve(_) => "Match Curve",
            FeatureKind::MatchSurface(_) => "Match Surface",
            FeatureKind::Implicit(x) => x.base_name(),
            FeatureKind::MeshConversion(_) => "Mesh Conversion",
            FeatureKind::SolidConversion(_) => "Solid Conversion",
            FeatureKind::SurfaceOffset(_) => "Offset",
            FeatureKind::Extrapolate(_) => "Extrapol",
            FeatureKind::Blend(_) => "Blend",
            FeatureKind::SurfaceFillet(_) => "Shape Fillet",
            FeatureKind::SkinFillet(_) => "Surface Edge Fillet",
            FeatureKind::Develop(_) => "Develop",
            FeatureKind::CurveSmooth(_) => "Curve Smooth",
            FeatureKind::TableCurve(_) => "Curve from Table",
            FeatureKind::FormFinding(_) => "Form Finding",
            FeatureKind::RemoveFace(_) => "RemoveFace",
            FeatureKind::ReplaceFace(_) => "ReplaceFace",
            FeatureKind::MoveFace(_) => "MoveFace",
            FeatureKind::RemoveLump(_) => "RemoveLump",
            FeatureKind::SolidCombine(_) => "SolidCombine",
            FeatureKind::CurveOffset3D(_) => "3D Curve Offset",
            FeatureKind::Combine(_) => "Combine",
            FeatureKind::ReflectLine(_) => "Reflect Line",
            FeatureKind::Spine(_) => "Spine",
            FeatureKind::IsoCurve(_) => "Isoparametric Curve",
            FeatureKind::Spiral(_) => "Spiral",
            FeatureKind::Law(_) => "Law",
            FeatureKind::SurfaceCheck(x) => match x.kind {
                crate::surface_check::CheckKind::Draft => "Draft Analysis",
                crate::surface_check::CheckKind::Curvature => "Curvature Analysis",
                crate::surface_check::CheckKind::Connect => "Connect Checker",
                crate::surface_check::CheckKind::Distance => "Distance Analysis",
                crate::surface_check::CheckKind::Light => "Light Lines",
                crate::surface_check::CheckKind::Cuts => "Section Combs",
                crate::surface_check::CheckKind::List => "Skin Checklist",
                crate::surface_check::CheckKind::Heights => "Height Lines",
            },
            FeatureKind::PointRepetition(_) => "Points Repetition",
            FeatureKind::ConnectCurve(_) => "Connect",
            FeatureKind::Network(_) => "Network",
            FeatureKind::Corner(_) => "Corner",
            FeatureKind::Deform(_) => "Deform",
            FeatureKind::Near(_) => "Near",
            FeatureKind::Untrim(_) => "Untrim",
            FeatureKind::SurfacePattern(_) => "Surface Pattern",
            FeatureKind::Extremum(_) => "Extremum",
            FeatureKind::ExtremumPolar(_) => "Extremum Polar",
            FeatureKind::SewSurface(_) => "SewSurface",
            FeatureKind::TritangentFillet(_) => "TritangentFillet",
            FeatureKind::FaceFillet(_) => "FaceFillet",
            FeatureKind::BladedWheel(_) => "Bladed Wheel",
            FeatureKind::Volute(_) => "Volute",
            FeatureKind::MouldHoles(_) => "MouldHoles",
            FeatureKind::Lens(_) => "Lens",
            FeatureKind::StandardPart(_) => "Standard Part",
            FeatureKind::Frame(_) => "Frame",
            FeatureKind::UnionTrim(_) => "UnionTrim",
            FeatureKind::CableBundle(_) => "Cable Bundle",
            FeatureKind::PipeRun(_) => "Pipe Run",
            FeatureKind::Hose(_) => "Hose",
            FeatureKind::CageSkin(_) => "Cage Skin",
            // new-tool: base_name
        }
    }
}

/// What Copy keeps (workspace memory; also written to the system clipboard
/// as text, so another OpenKangal window can paste it, docs/design/
/// paste-special.md): the copied features as they were, with their graphic
/// properties, and the document they came from (docs/design/workspace.md).
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Clipboard {
    /// The session serial of the document copied from (`Session::serial`);
    /// a paste into another document keeps no outside reference. Not
    /// carried between windows (0 there: never the same document).
    #[serde(skip)]
    pub source: u64,
    /// The permanent id of the document copied from (`FileMeta::id`).
    #[serde(default)]
    pub document: String,
    /// The results of the copied bodies, for Paste Special As Result.
    #[serde(default)]
    pub results: Vec<CopiedResult>,
    pub features: Vec<Feature>,
    /// The planes outside the copied set the features refer to, with their
    /// geometry: another document resolves such a reference when it has
    /// the same plane under the same id (the origin planes of every part).
    pub planes: Vec<(FeatureId, kangal_kernel::geom::Plane)>,
    /// The graphic properties of the copied features, by old id.
    pub graphics: Vec<(FeatureId, Graphics)>,
    /// Their remarks.
    #[serde(default)]
    pub remarks: Vec<(FeatureId, String)>,
    /// Face overrides of faces the copied features made.
    pub faces: Vec<(FaceName, Graphics)>,
    /// The relations (formulas) that drive numbers of the copied features: a
    /// paste in the same document gives the copies their own.
    pub relations: Vec<crate::params::Relation>,
    /// The user parameters those read, for a paste into another document.
    #[serde(default)]
    pub parameters: Vec<crate::params::carry::Carried>,
}

/// The result of a copied body (Paste Special As Result): its solid as it
/// was built at Copy, its name and colour, and where it came from (for As
/// Result With Link).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CopiedResult {
    /// The body's name (PartBody, Body.2).
    pub name: String,
    /// The body in the source document.
    pub feature: FeatureId,
    /// The source document's name, for the pasted solid's tooltip.
    pub file: String,
    pub solid: crate::import::StoredSolid,
    /// The body's colour (its own or its material's).
    #[serde(default)]
    pub fill: Option<[u8; 3]>,
}

/// The line that starts OpenKangal's part of the system clipboard text, then
/// the part format version and the clipboard as JSON.
pub const CLIPBOARD_MARK: &str = concat!(crate::name::shown!(), " clipboard");

impl Clipboard {
    /// What to tell about its formulas after a paste into `doc`, another
    /// document than the one copied from.
    pub fn carry_note(&self, doc: &Document) -> Option<crate::params::carry::CarryNote> {
        let copied: Vec<FeatureId> = self.features.iter().map(|f| f.id).collect();
        doc.carry_note(&self.relations, &self.parameters, &copied)
    }

    pub fn is_empty(&self) -> bool {
        self.features.is_empty()
    }

    /// The system clipboard text: `names` (what other programs show), then
    /// the mark line with the part format version and the clipboard.
    pub fn to_text(&self, names: &str) -> String {
        let json = serde_json::to_string(self).unwrap_or_default();
        format!(
            "{names}\n{CLIPBOARD_MARK} {}\n{json}",
            crate::doc::FORMAT_VERSION
        )
    }

    /// The clipboard in system clipboard text written by
    /// [`Clipboard::to_text`] of the same part format version (`None` for any
    /// other text).
    pub fn from_text(text: &str) -> Option<Clipboard> {
        let at = text.find(CLIPBOARD_MARK)?;
        let rest = &text[at + CLIPBOARD_MARK.len()..];
        let (version, json) = rest.split_once('\n')?;
        if version.trim().parse::<u32>().ok()? != crate::doc::FORMAT_VERSION {
            return None;
        }
        serde_json::from_str(json.trim()).ok()
    }

    /// Where the copied bodies begin in `features`: before, loose features
    /// pasted into a body; from there, whole bodies (each a `Body` followed
    /// by its features) pasted as new bodies.
    pub fn bodies_start(&self) -> usize {
        self.features
            .iter()
            .position(|f| matches!(f.kind, FeatureKind::Body))
            .unwrap_or(self.features.len())
    }
}

/// A planned Reorder: what moves, and to which list index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReorderPlan {
    /// The features that move, in list order (a sketch the feature consumes,
    /// then the feature).
    pub moved: Vec<FeatureId>,
    /// The feature (or body) the moved features follow.
    pub after: FeatureId,
}

impl Document {
    /// The sketch `feature` consumes and only it does (the tree shows it
    /// under the feature): it moves and is copied with the feature.
    pub fn absorbed_sketch(&self, feature: FeatureId) -> Option<FeatureId> {
        let sketch = self.feature(feature)?.kind.profile_sketch()?;
        let users = self.consumers(sketch);
        (users == [feature]).then_some(sketch)
    }

    /// Is `sketch` absorbed under a feature in the tree: consumed by a
    /// feature of its own container? A sketch of a geometrical set stays a
    /// member of its set, whatever uses it (features.md §16).
    fn is_absorbed(&self, sketch: FeatureId) -> bool {
        let home = self.container_of(sketch);
        self.consumers(sketch)
            .iter()
            .any(|&u| self.container_of(u) == home)
    }

    /// The features that consume `sketch` as their profile or positioning
    /// sketch.
    fn consumers(&self, sketch: FeatureId) -> Vec<FeatureId> {
        self.users_of(sketch)
            .into_iter()
            .filter(|&u| {
                self.feature(u)
                    .and_then(|f| f.kind.profile_sketch())
                    .is_some_and(|s| s == sketch)
            })
            .collect()
    }

    /// Every feature `id` depends on, directly or through others.
    pub fn ancestors(&self, id: FeatureId) -> Vec<FeatureId> {
        let mut out: Vec<FeatureId> = Vec::new();
        let mut todo = vec![id];
        while let Some(f) = todo.pop() {
            for d in self
                .feature(f)
                .map(|f| f.kind.depends_on())
                .unwrap_or_default()
            {
                if !out.contains(&d) && d != id {
                    out.push(d);
                    todo.push(d);
                }
            }
        }
        out
    }

    /// Every feature that depends on `id`, directly or through others, in
    /// list order.
    pub fn descendants(&self, id: FeatureId) -> Vec<FeatureId> {
        let mut out: Vec<FeatureId> = Vec::new();
        let mut todo = vec![id];
        while let Some(f) = todo.pop() {
            for u in self.users_of(f) {
                if !out.contains(&u) && u != id {
                    out.push(u);
                    todo.push(u);
                }
            }
        }
        out.sort_by_key(|&f| self.index(f));
        out
    }

    /// The parents of `id` (Parents/Children): the features it refers to,
    /// in list order, the missing ones left out.
    pub fn parents(&self, id: FeatureId) -> Vec<FeatureId> {
        let mut out: Vec<FeatureId> = self
            .feature(id)
            .map(|f| f.kind.depends_on())
            .unwrap_or_default()
            .into_iter()
            .filter(|&d| self.feature(d).is_some())
            .collect();
        out.sort_by_key(|&f| self.index(f));
        out
    }

    /// The children of `id`: the features that refer to it, in list order.
    pub fn children(&self, id: FeatureId) -> Vec<FeatureId> {
        self.users_of(id)
    }

    // ---- Reorder ----------------------------------------------------------------

    /// Plans moving `id` after `after` (a feature, or a body: first in it),
    /// or says why it cannot be done (features.md §15).
    pub fn plan_reorder(&self, id: FeatureId, after: FeatureId) -> Result<ReorderPlan, Failure> {
        let f = self.feature(id).ok_or("err_reorder_no_feature")?;
        let movable = matches!(f.kind, FeatureKind::Sketch(_))
            || f.kind.is_solid_feature()
            || f.kind.is_reference_element()
            || f.kind.is_geometry_feature();
        if !movable || self.container_of(id).is_none() {
            return Err("err_reorder_kind".into());
        }
        if matches!(f.kind, FeatureKind::Sketch(_)) && self.is_absorbed(id) {
            // The sketch moves with the feature it is absorbed in.
            return Err("err_reorder_absorbed".into());
        }
        let mut moved = Vec::new();
        if let Some(sketch) = self.absorbed_sketch(id) {
            if self.body_of(sketch) == self.body_of(id) {
                moved.push(sketch);
            }
        }
        moved.push(id);
        // A consumed sketch as the target stands for its feature.
        let after = match self.feature(after) {
            Some(a) if matches!(a.kind, FeatureKind::Sketch(_)) && self.is_absorbed(after) => {
                self.consumers(after).first().copied().unwrap_or(after)
            }
            Some(_) => after,
            None => return Err("err_reorder_no_after".into()),
        };
        if moved.contains(&after) {
            return Err("err_reorder_self".into());
        }
        let target_body = if self.is_container(after) {
            after
        } else {
            self.container_of(after).ok_or("err_reorder_target")?
        };
        // A geometrical set holds no solid feature (features.md §16).
        if f.kind.is_solid_feature() && self.is_set(target_body) {
            return Err("err_reorder_into_set".into());
        }
        // A sheet, wire or point feature stays in a set (surfaces.md §3).
        if f.kind.is_geometry_feature() && self.is_body(target_body) {
            return Err("err_reorder_geometry_into_body".into());
        }
        if f.kind.boolean().is_some() && Some(target_body) != self.body_of(id) {
            return Err("err_reorder_boolean".into());
        }
        let plan = ReorderPlan { moved, after };
        let trial = self.reordered(&plan);
        let (_, cyclic) = trial.update_order();
        let (_, cyclic_before) = self.update_order();
        let new_cycle: Vec<FeatureId> = cyclic
            .into_iter()
            .filter(|c| !cyclic_before.contains(c))
            .collect();
        if !new_cycle.is_empty() {
            // Name the feature the move would pass: a child when the
            // feature moves down the list, a parent when it moves up.
            let outside = |ids: Vec<FeatureId>| -> Option<FeatureId> {
                ids.into_iter()
                    .find(|a| new_cycle.contains(a) && !plan.moved.contains(a))
            };
            let down = self.index(after) > self.index(id);
            let parent =
                outside(self.ancestors(id)).map(|p| named(self, "err_reorder_before_parent", p));
            let child =
                outside(self.descendants(id)).map(|c| named(self, "err_reorder_after_child", c));
            let found = if down {
                child.or(parent)
            } else {
                parent.or(child)
            };
            return Err(found.unwrap_or_else(|| "err_reorder_cycle".into()));
        }
        if trial.check().is_err() {
            // A pattern's objects stay in the pattern's body.
            return Err("err_reorder_invalid".into());
        }
        Ok(plan)
    }

    /// The document with `plan` carried out (no checks).
    fn reordered(&self, plan: &ReorderPlan) -> Document {
        let mut trial = self.without_history();
        trial.apply_reorder(plan);
        trial
    }

    /// Carries out a planned Reorder. The In Work Object stays what it was.
    pub fn apply_reorder(&mut self, plan: &ReorderPlan) {
        let mut moving: Vec<Feature> = Vec::new();
        for &m in &plan.moved {
            if let Some(i) = self.index(m) {
                moving.push(self.state.features.remove(i));
            }
        }
        let Some(at) = self.index(plan.after) else {
            // Put back where nothing can be found: at the end.
            self.state.features.extend(moving);
            return;
        };
        for (k, f) in moving.into_iter().enumerate() {
            self.state.features.insert(at + 1 + k, f);
        }
    }

    // ---- Deactivate / Activate ---------------------------------------------------

    /// Can `id` be deactivated (a sketch, a solid feature, a reference
    /// element or the Sheet Metal Parameters, whose walls then fail with
    /// `err_sm_no_parameters`; not a body, a set or a plane)?
    pub fn can_deactivate(&self, id: FeatureId) -> bool {
        self.feature(id).is_some_and(|f| {
            matches!(
                f.kind,
                FeatureKind::Sketch(_) | FeatureKind::SheetMetalParameters(_)
            ) || f.kind.is_solid_feature()
                || f.kind.is_reference_element()
        })
    }

    /// The active features that depend on `ids` (the children a
    /// Deactivate offers to deactivate too), in list order.
    pub fn deactivation_children(&self, ids: &[FeatureId]) -> Vec<FeatureId> {
        let mut out: Vec<FeatureId> = Vec::new();
        for &id in ids {
            for d in self.descendants(id) {
                let active = self.feature(d).is_some_and(|f| !f.deactivated);
                if active && !ids.contains(&d) && !out.contains(&d) {
                    out.push(d);
                }
            }
        }
        out.sort_by_key(|&f| self.index(f));
        out
    }

    /// The active features that update now (`built`) but would fail with
    /// `off` deactivated, in list order: a feature whose reference lands on
    /// something only a deactivated feature made (a sketch on a face that
    /// a dress-up split) depends on it without naming it, so
    /// [`Document::deactivation_children`] cannot see it. Found by an update
    /// of the document as it would be. A feature that would only find no
    /// material (a pocket after the deactivated pad) or fail because an
    /// earlier feature failed is an ordinary failure, not a broken
    /// reference, and is not listed ([`crate::build::lost_material`]).
    pub fn deactivation_breaks(
        &self,
        built: &crate::build::Build,
        off: &[FeatureId],
    ) -> Vec<FeatureId> {
        if off.is_empty() {
            return Vec::new();
        }
        let mut trial = self.without_history();
        trial.set_deactivated(off, true);
        let after = crate::build::build(&trial);
        self.state
            .features
            .iter()
            .filter(|f| {
                !f.deactivated
                    && !off.contains(&f.id)
                    && !built.failed(f.id)
                    // One that is made with a warning now (a hole whose copies miss
                    // the material that went) lost no reference.
                    && after.failed(f.id)
                    && after
                        .error(f.id)
                        .is_some_and(|e| !crate::build::lost_material(e))
            })
            .map(|f| f.id)
            .collect()
    }

    /// The deactivated features `ids` depend on (the parents an Activate
    /// offers to activate too), in list order.
    pub fn activation_parents(&self, ids: &[FeatureId]) -> Vec<FeatureId> {
        let mut out: Vec<FeatureId> = Vec::new();
        for &id in ids {
            for a in self.ancestors(id) {
                let off = self.feature(a).is_some_and(|f| f.deactivated);
                if off && !ids.contains(&a) && !out.contains(&a) {
                    out.push(a);
                }
            }
        }
        out.sort_by_key(|&f| self.index(f));
        out
    }

    /// The deactivated features that depend on `ids` (the children an
    /// Activate offers to activate too), in list order.
    pub fn activation_children(&self, ids: &[FeatureId]) -> Vec<FeatureId> {
        let mut out: Vec<FeatureId> = Vec::new();
        for &id in ids {
            for d in self.descendants(id) {
                let off = self.feature(d).is_some_and(|f| f.deactivated);
                if off && !ids.contains(&d) && !out.contains(&d) {
                    out.push(d);
                }
            }
        }
        out.sort_by_key(|&f| self.index(f));
        out
    }

    /// Sets the deactivated flag of `ids`.
    pub fn set_deactivated(&mut self, ids: &[FeatureId], deactivated: bool) {
        for &id in ids {
            if let Some(f) = self.feature_mut(id) {
                f.deactivated = deactivated;
            }
        }
    }

    // ---- Copy / Paste ----------------------------------------------------------

    /// What Copy takes for the selected `ids`: the sketches, reference elements
    /// and solid features among them (sets, planes and boolean features are
    /// left out), each sketch-based feature with the sketch it consumes, in
    /// list order; then every selected body as a whole: the body followed by
    /// its features, a boolean among them only when the body it operates is
    /// copied too. A feature of a copied body is taken with its body, not on
    /// its own.
    pub fn copy_set(&self, ids: &[FeatureId]) -> Vec<FeatureId> {
        let mut bodies: Vec<FeatureId> =
            ids.iter().copied().filter(|&id| self.is_body(id)).collect();
        bodies.sort_by_key(|&b| self.index(b));
        bodies.dedup();
        let in_copied_body = |id: FeatureId| self.body_of(id).is_some_and(|b| bodies.contains(&b));
        let mut out: Vec<FeatureId> = Vec::new();
        for &id in ids {
            let Some(f) = self.feature(id) else { continue };
            if in_copied_body(id) {
                continue;
            }
            if !Self::copyable_alone(&f.kind) {
                continue;
            }
            if let Some(sketch) = f.kind.profile_sketch() {
                if self.feature(sketch).is_some()
                    && !out.contains(&sketch)
                    && !in_copied_body(sketch)
                {
                    out.push(sketch);
                }
            }
            if !out.contains(&id) {
                out.push(id);
            }
        }
        out.sort_by_key(|&f| self.index(f));
        for &body in &bodies {
            out.push(body);
            for m in self.members(body) {
                let Some(f) = self.feature(m) else { continue };
                let keep = match f.kind.boolean() {
                    Some((_, operated)) => bodies.contains(&operated),
                    None => Self::copyable_alone(&f.kind),
                };
                if keep {
                    out.push(m);
                }
            }
        }
        out
    }

    /// Can a feature of this kind be copied on its own (a sketch, a
    /// reference element, a solid feature that is not a boolean)?
    fn copyable_alone(kind: &FeatureKind) -> bool {
        matches!(kind, FeatureKind::Sketch(_))
            || kind.is_reference_element()
            || (kind.is_solid_feature() && kind.boolean().is_none())
    }

    /// What Cut deletes for the selected `ids`: [`Document::copy_set`]
    /// without the features of the copied bodies (deleting a body takes
    /// them with it).
    pub fn cut_set(&self, ids: &[FeatureId]) -> Vec<FeatureId> {
        let set = self.copy_set(ids);
        set.iter()
            .copied()
            .filter(|&id| {
                self.is_body(id)
                    || !self
                        .body_of(id)
                        .is_some_and(|b| b != id && set.contains(&b) && self.is_body(b))
            })
            .collect()
    }

    /// Copy: the features of [`Document::copy_set`] as they are now, with
    /// their graphic properties.
    pub fn copy(&self, ids: &[FeatureId]) -> Clipboard {
        let set = self.copy_set(ids);
        let features: Vec<Feature> = set
            .iter()
            .filter_map(|&id| self.feature(id).cloned())
            .collect();
        let graphics = set
            .iter()
            .map(|&id| (id, self.state.graphics.of(id)))
            .filter(|(_, g)| !g.is_empty())
            .collect();
        let faces = self
            .state
            .graphics
            .faces
            .iter()
            .filter(|f| set.contains(&f.face.feature))
            .map(|f| (f.face, f.graphics))
            .collect();
        let mut planes: Vec<(FeatureId, kangal_kernel::geom::Plane)> = Vec::new();
        for d in features.iter().flat_map(|f| f.kind.depends_on()) {
            if let Some(p) = self.plane(d).filter(|_| !set.contains(&d)) {
                if !planes.iter().any(|q| q.0 == d) {
                    planes.push((d, p));
                }
            }
        }
        let relations = self.relations_on(&set);
        let parameters = self.carried_by(&relations);
        Clipboard {
            source: 0,
            document: self.meta.id.clone(),
            results: Vec::new(),
            features,
            planes,
            graphics,
            remarks: (set.iter())
                .filter_map(|&id| Some((id, self.state.remark(id)?.to_owned())))
                .collect(),
            faces,
            relations,
            parameters,
        }
    }

    /// Paste "As specified in Part document" into `body` (features.md §15):
    /// copies of the clipboard's features with new ids and new names, inserted
    /// at the body's insertion point (after the In Work Object, which the last
    /// copy then becomes, when it is in that body). A reference inside the
    /// copied set goes to the copy; one outside it is kept when its feature
    /// comes before the place of the paste in the update order, else it is
    /// broken ([`BROKEN`]) and the copy fails at update. Copied bodies are
    /// pasted after everything else as new bodies (`Body.3`), whatever `body`
    /// is; their references outside the copied set are kept. In the same
    /// document the copies get copies of the formulas that drove the originals,
    /// reading the copies where the formula read a copied feature. Returns the
    /// new ids.
    pub fn paste(&mut self, clip: &Clipboard, body: FeatureId) -> Vec<FeatureId> {
        self.paste_with(clip, body, true)
    }

    /// [`Document::paste`]; with `keep_outside` false (a paste into another
    /// document, docs/design/workspace.md) a reference outside the copied
    /// set named a feature of the other document: it is kept only for a
    /// plane this document has under the same id with the same geometry
    /// (the origin planes), else it is broken; the formulas come along with
    /// the user parameters they read (`params/carry.rs`).
    pub fn paste_with(
        &mut self,
        clip: &Clipboard,
        body: FeatureId,
        keep_outside: bool,
    ) -> Vec<FeatureId> {
        self.paste_replacing(clip, body, keep_outside, &[])
    }

    /// [`Document::paste_with`], where the second element of each pair takes
    /// the place of the first (the inputs of a template).
    pub(crate) fn paste_replacing(
        &mut self,
        clip: &Clipboard,
        body: FeatureId,
        keep_outside: bool,
        pairs: &[(Reference, Reference)],
    ) -> Vec<FeatureId> {
        let Some(mut at) = self.insertion_index(body) else {
            return Vec::new();
        };
        // The feature the copies follow (the body itself when first).
        let anchor = self.state.features[at - 1].id;
        let after_in_work = self.in_work_feature() == Some(anchor);
        let mut ids: HashMap<FeatureId, FeatureId> = HashMap::new();
        for f in &clip.features {
            ids.insert(f.id, self.take_id());
        }
        let split = clip.bodies_start();
        let (loose, bodies) = clip.features.split_at(split);
        let outside = |features: &[Feature], whole_bodies: bool| -> Vec<FeatureId> {
            features
                .iter()
                .flat_map(|f| f.kind.depends_on())
                .filter(|d| !ids.contains_key(d))
                .filter(|&d| {
                    if !keep_outside {
                        let same = |p: &(FeatureId, kangal_kernel::geom::Plane)| {
                            p.0 == d && self.plane(d) == Some(p.1)
                        };
                        return clip.planes.iter().any(same);
                    }
                    // A pasted body comes after everything: what it read
                    // is still there to read.
                    self.feature(d).is_some()
                        && (whole_bodies
                            || d == anchor
                            || self.precedes(d, anchor)
                            || self.plane(d).is_some())
                })
                .collect()
        };
        let keep = outside(loose, false);
        let keep_bodies = outside(bodies, true);
        let mut out = Vec::new();
        for (i, f) in clip.features.iter().enumerate() {
            let in_body = i >= split;
            let keep = if in_body { &keep_bodies } else { &keep };
            if in_body && i == split {
                at = self.state.features.len();
            }
            let mut kind = f.kind.clone();
            let mut copied = |old| match ids.get(&old) {
                Some(&new) => new,
                None if keep.contains(&old) => old,
                None => BROKEN,
            };
            kind.visit_links(&mut Swap::new(pairs, &mut copied));
            let new = ids[&f.id];
            if matches!(kind, FeatureKind::Body) {
                self.count_part_body();
            }
            let name = self.next_name(kind.base_name());
            self.state.features.insert(
                at,
                Feature {
                    id: new,
                    name,
                    kind,
                    hidden: f.hidden,
                    deactivated: f.deactivated,
                    extra: f.extra.clone(),
                },
            );
            at += 1;
            out.push(new);
        }
        for (old, g) in &clip.graphics {
            if let Some(&new) = ids.get(old) {
                self.state.graphics.set(new, *g);
            }
        }
        for (old, text) in &clip.remarks {
            if let Some(&new) = ids.get(old) {
                self.state.set_remark(new, text);
            }
        }
        for (face, g) in &clip.faces {
            let mut face = *face;
            face.feature = ids.get(&face.feature).copied().unwrap_or(BROKEN);
            if let Some(i) = &mut face.instance {
                i.of = ids.get(&i.of).copied().unwrap_or(i.of);
            }
            self.state.graphics.set_face(face, *g);
        }
        if after_in_work {
            if let Some(&last) = out[..split].last() {
                self.set_in_work(last);
            }
        }
        if keep_outside {
            self.paste_relations(&clip.relations, &|old| ids.get(&old).copied());
        } else {
            self.paste_carried(&clip.relations, &clip.parameters, &|old| {
                ids.get(&old).copied()
            });
        }
        out
    }
}

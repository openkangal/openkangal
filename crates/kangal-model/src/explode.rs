// SPDX-License-Identifier: AGPL-3.0-or-later
//! Explode of a pattern: every instance becomes features of its own, which
//! can then be changed one by one (docs/design/features.md §13).
//!
//! A copied sketch lies on the xy plane of an axis system by numbers, put
//! where the pattern put the instance, so any motion of a pattern is
//! followed. Everything else a copied feature names goes to the copies of
//! the same instance, or stays as it is.

use crate::body::Failure;
use crate::build::{build, Build};
use crate::doc::{Document, FeatureId, FeatureKind, ProfileSource};
use crate::links::LinkVisitor;
use crate::measure::solid_properties;
use crate::naming::FaceName;
use crate::pattern::{self, CopyAt};
use crate::reference::{turns_of, AxisSystemDef, FramePart};
use crate::sketch::Support;
use crate::tree_ops::{named, Clipboard};
use glam::DVec3;
use kangal_kernel::geom::Plane;
use kangal_kernel::transform::Transform;

/// The part of a body's volume that counts as the same solid.
const SAME_VOLUME: f64 = 1e-6;

/// The features made for one instance: the original of each, and it.
type Made = Vec<(FeatureId, FeatureId)>;

/// What Explode copies, and to where.
struct Plan {
    body: FeatureId,
    clip: Clipboard,
    /// The plane of every sketch that is copied.
    planes: Vec<(FeatureId, Plane)>,
    copies: Vec<CopyAt>,
}

impl Document {
    /// Replaces the pattern `id` by features of their own at each instance
    /// but the first, as `built` has them. Later features that name faces of
    /// the instances name those of the new features. Returns the new
    /// features; nothing changes when it is refused.
    pub fn explode_pattern(
        &mut self,
        built: &Build,
        id: FeatureId,
    ) -> Result<Vec<FeatureId>, Failure> {
        let plan = self.explode_plan(built, id)?;
        let mut trial = self.without_history();
        let made = trial.exploded(id, &plan)?;
        if !trial.update_order().1.is_empty() {
            return Err("err_explode_cycle".into());
        }
        self.state = trial.state;
        Ok(made)
    }

    /// Why the part would not be as before with `pattern` replaced (`after`
    /// is the part so changed): a feature that fails now, or another solid.
    pub fn explode_check(
        &self,
        built: &Build,
        pattern: FeatureId,
        after: &Document,
    ) -> Result<(), Failure> {
        let now = build(after);
        let features = &after.state.features;
        if let Some(f) = features
            .iter()
            .find(|f| now.failed(f.id) && !built.failed(f.id))
        {
            return Err(named(after, "err_explode_fails", f.id));
        }
        let volume = |made: &Build| {
            let body = made.body(self.body_of(pattern)?)?;
            Some(solid_properties(&body.solid)?.volume)
        };
        match (volume(built), volume(&now)) {
            (Some(was), Some(is)) if (is - was).abs() <= SAME_VOLUME * was.abs() => Ok(()),
            _ => Err(named(self, "err_explode_differs", pattern)),
        }
    }

    /// What is copied and where, or why it cannot be.
    fn explode_plan(&self, built: &Build, id: FeatureId) -> Result<Plan, Failure> {
        let kind = &self.feature(id).ok_or("err_ref_missing")?.kind;
        if !kind.is_pattern() {
            return Err(named(self, "err_explode_no_pattern", id));
        }
        if matches!(kind, FeatureKind::Mirror(_)) {
            return Err(named(self, "err_explode_mirror", id));
        }
        let body = self.body_of(id).ok_or("err_explode_no_pattern")?;
        if kind.pattern_objects().is_empty() {
            return Err(named(self, "err_explode_solid", id));
        }
        if !built.members.iter().any(|m| m.0 == id) {
            return Err(named(self, "err_explode_not_made", id));
        }
        let copies = made_copies(self, built, id, kind)?;
        let sliding = copies.iter().all(|c| slides(&c.transform));
        let mut objects = kind.pattern_objects().to_vec();
        let threads = built.thread_copies.iter().filter(|t| t.pattern == id);
        objects.extend(threads.map(|t| t.thread));
        for &object in &objects {
            let f = self.feature(object).ok_or("err_ref_missing")?;
            if !goes_with_its_sketch(&f.kind, sliding) {
                return Err(named(self, "err_explode_object", object));
            }
        }
        let clip = self.copy(&objects);
        let missing = |o: &&FeatureId| !clip.features.iter().any(|f| f.id == **o);
        if let Some(&object) = objects.iter().find(missing) {
            return Err(named(self, "err_explode_object", object));
        }
        let mut planes = Vec::new();
        for f in clip.features.iter().filter(|f| self.sketch(f.id).is_some()) {
            let plane = built.planes.iter().find(|p| p.0 == f.id);
            planes.push(*plane.ok_or_else(|| named(self, "err_explode_not_made", f.id))?);
        }
        Ok(Plan {
            body,
            clip,
            planes,
            copies,
        })
    }

    /// Carries out `plan` for the pattern `id`.
    fn exploded(&mut self, id: FeatureId, plan: &Plan) -> Result<Vec<FeatureId>, Failure> {
        let was = self.state.in_work;
        self.set_in_work(id);
        let mut instances: Vec<(u32, Made)> = Vec::new();
        for copy in &plan.copies {
            let new = self.paste_with(&plan.clip, plan.body, true);
            let old = plan.clip.features.iter().map(|f| f.id);
            let made: Made = old.zip(new).collect();
            for (sketch, plane) in &plan.planes {
                if let Some(m) = made.iter().find(|m| m.0 == *sketch) {
                    self.lay_sketch(m.1, &plane.transformed(&copy.transform));
                }
            }
            instances.push((copy.number, made));
        }
        self.name_after(id, &instances);
        let others = self.state.features.iter().filter(|f| f.id != id);
        if let Some(f) = others
            .into_iter()
            .find(|f| f.kind.depends_on().contains(&id))
        {
            return Err(named(self, "err_explode_used", f.id));
        }
        self.delete_with(id, false);
        let made: Vec<FeatureId> = instances
            .iter()
            .flat_map(|(_, made)| made.iter().map(|m| m.1))
            .collect();
        // The object in work stays; the pattern's place goes to the last copy.
        self.state.in_work = was;
        if let (true, Some(&last)) = (was == Some(id), made.last()) {
            self.set_in_work(last);
        }
        Ok(made)
    }

    /// Puts `sketch` on `plane`, its own axes there, by a new axis system
    /// that is not shown. What it took from the part stays as it was drawn.
    fn lay_sketch(&mut self, sketch: FeatureId, plane: &Plane) {
        let (x, y) = (plane.x.normalize(), plane.y.normalize());
        let def = AxisSystemDef::Euler {
            origin: None,
            at: plane.origin.to_array(),
            angles: turns_of([x, y, x.cross(y)]),
        };
        let system = self.add("Axis System", FeatureKind::AxisSystem(def));
        if let Some(f) = self.feature_mut(system) {
            f.hidden = true;
        }
        let kind = self.feature_mut(sketch).map(|f| &mut f.kind);
        if let Some(FeatureKind::Sketch(s)) = kind {
            s.support = Support::Frame {
                system,
                part: FramePart::Xy,
            };
            s.positioning = None;
            s.links.clear();
        }
    }

    /// Gives every face named as one of `pattern`'s instances the name it
    /// has as a face of the feature made for it.
    fn name_after(&mut self, pattern: FeatureId, instances: &[(u32, Made)]) {
        let mut names = Instances { pattern, instances };
        for f in &mut self.state.features {
            f.kind.visit_links(&mut names);
        }
        for g in &mut self.state.graphics.faces {
            names.face(&mut g.face);
        }
    }
}

/// The instances the update made, with their motions.
fn made_copies(
    doc: &Document,
    built: &Build,
    id: FeatureId,
    kind: &FeatureKind,
) -> Result<Vec<CopyAt>, Failure> {
    let input = built.input(doc, Some(id)).ok_or("err_pattern_no_body")?;
    let object = pattern::object(doc, built, Some(id), kind.pattern_objects())?;
    let centre = pattern::position_of(&input, &object, kind);
    Ok(pattern::copies(
        doc,
        built,
        Some(&input),
        Some(id),
        kind,
        centre,
    )?)
}

/// Does the motion turn nothing?
fn slides(t: &Transform) -> bool {
    [DVec3::X, DVec3::Y, DVec3::Z]
        .into_iter()
        .all(|a| t.vector(a).distance(a) <= 1e-12)
}

/// Is a feature moved as a whole when its sketch is (`sliding`: without a
/// turn)? A direction, an axis or a path taken from elsewhere stays there.
fn goes_with_its_sketch(kind: &FeatureKind, sliding: bool) -> bool {
    let in_sketch =
        |profile: &Option<ProfileSource>| profile.as_ref().is_none_or(|p| p.geometry().is_none());
    if let Some(x) = kind.extrusion() {
        return in_sketch(&x.profile) && (sliding || x.direction.is_none());
    }
    if let Some(x) = kind.revolution() {
        let own_axis = x.axis_line.is_none() && x.axis_frame.is_none() && x.axis_ref.is_none();
        return in_sketch(&x.profile) && own_axis;
    }
    match kind {
        FeatureKind::Hole(h) => sliding || h.direction.is_none(),
        FeatureKind::Stiffener(_) | FeatureKind::ThreadTap(_) => true,
        _ => kind.is_dress_up(),
    }
}

/// Renames faces of a pattern's instances to those of the new features.
struct Instances<'a> {
    pattern: FeatureId,
    instances: &'a [(u32, Made)],
}

impl LinkVisitor for Instances<'_> {
    fn feature(&mut self, _: &mut FeatureId) {}

    fn face(&mut self, face: &mut FaceName) {
        let Some(copy) = face.instance.filter(|_| face.feature == self.pattern) else {
            return;
        };
        let instance = self.instances.iter().find(|i| i.0 == copy.number);
        let made = instance.and_then(|(_, made)| made.iter().find(|m| m.0 == copy.of));
        if let Some((_, new)) = made {
            face.feature = *new;
            face.instance = None;
        }
    }
}

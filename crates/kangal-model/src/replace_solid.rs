// SPDX-License-Identifier: AGPL-3.0-or-later
//! A newer version of an imported solid (docs/design/naming.md, "Lost picks,
//! mended"). A face of it is known by its place in the stored solid, and the
//! new file may give its faces in another order. So both versions are compared
//! ([`crate::matching`]): a face that is there unchanged keeps what stands on
//! it, under its new number. What stood on any other is lost, never moved to
//! whichever face has the number now; Mend Lost Picks proposes the new ones.

use crate::body::{Body, Failure};
use crate::doc::{Document, FeatureId, FeatureKind};
use crate::graphics::FaceGraphics;
use crate::import::stored;
use crate::links::LinkVisitor;
use crate::matching::{faces_of, matched, Match, Verdict, SURE};
use crate::naming::{FaceName, Meet, Role, SubName, SubRef};
use crate::picked::seen_now;
use crate::sketch::ElementId;

/// Is `face` one of the imported solid `id`, or a copy of one?
fn is_of(face: &FaceName, id: FeatureId) -> bool {
    let maker = face.instance.map_or(face.feature, |copy| copy.of);
    face.role == Role::Imported && maker == id
}

/// The largest number a name gives a face of the solid.
struct Largest(FeatureId, u32);

impl LinkVisitor for Largest {
    fn feature(&mut self, _: &mut FeatureId) {}

    fn face(&mut self, face: &mut FaceName) {
        if is_of(face, self.0) {
            self.1 = self.1.max(face.element.0);
        }
    }
}

struct Renumber<'a> {
    id: FeatureId,
    old: &'a Body,
    /// The new number of every old face that is there unchanged.
    kept: &'a [Option<u32>],
    /// Faces of the new solid, and the largest number in use anywhere: a lost
    /// face gets one that no face has, or will answer to.
    faces: u32,
    top: u32,
}

impl Renumber<'_> {
    fn number(&self, old: u32) -> u32 {
        match self.kept.get((old as usize).wrapping_sub(1)) {
            Some(Some(new)) => *new,
            // Lost at an earlier version, and still out of reach.
            None if old > self.faces => old,
            _ => self.top + old,
        }
    }

    fn is_lost(&self, face: &FaceName) -> bool {
        is_of(face, self.id) && self.number(face.element.0) > self.faces
    }
}

impl LinkVisitor for Renumber<'_> {
    fn feature(&mut self, _: &mut FeatureId) {}

    fn face(&mut self, face: &mut FaceName) {
        if !is_of(face, self.id) {
            return;
        }
        let place = (face.element.0 as usize).wrapping_sub(1);
        let untold = face.seen.is_none() && face.instance.is_none();
        if untold && self.is_lost(face) && place < self.kept.len() {
            face.seen = seen_now(&self.old.named(), SubRef::Face(place));
        }
        face.element = ElementId(self.number(face.element.0));
    }

    fn edge(&mut self, edge: &mut Meet) {
        if edge.seen.is_none() && edge.faces.iter().any(|f| self.is_lost(f)) {
            let sub = self.old.resolve(&SubName::Edge(edge.clone())).ok();
            edge.seen = sub.and_then(|sub| seen_now(&self.old.named(), sub));
        }
        edge.each_face(&mut |face| self.face(face));
    }
}

impl Document {
    /// Puts `kind`, another version of imported solid or shape `id`, in its place, and
    /// gives everything on its faces the new numbers. Says how many of its
    /// faces are not there as they were. Nothing changes when it is refused.
    pub fn replace_solid(&mut self, id: FeatureId, kind: FeatureKind) -> Result<usize, Failure> {
        let (old, new) = match (self.feature(id).map(|f| f.kind.clone()), &kind) {
            (Some(FeatureKind::DatumSolid(old)), FeatureKind::DatumSolid(new)) => {
                (stored::tool(&old, id)?, stored::tool(new, id)?)
            }
            (Some(FeatureKind::DatumShape(old)), FeatureKind::DatumShape(new))
                if old.base_name() == new.base_name() =>
            {
                (stored::shape(&old, id)?, stored::shape(new, id)?)
            }
            _ => return Err("err_replace_solid_pick".into()),
        };
        // Curves and points have no faces to compare: they go by their places.
        if old.solid.faces.is_empty() {
            if let Some(f) = self.feature_mut(id) {
                f.kind = kind;
            }
            return Ok(0);
        }
        let broken = || Failure::from("err_step_bad_solid");
        let before = faces_of(&old.named()).ok_or_else(broken)?;
        let after = faces_of(&new.named()).ok_or_else(broken)?;
        let same = |m: &Match| match m.verdict {
            Verdict::Same => m.to.map(|j| j as u32 + 1),
            _ => None,
        };
        let kept: Vec<Option<u32>> = matched(&before, &after, SURE).iter().map(same).collect();
        let faces = after.len() as u32;
        let mut largest = Largest(id, faces.max(before.len() as u32));
        for f in &self.state.features {
            f.kind.clone().visit_links(&mut largest);
        }
        let mut renumber = Renumber {
            id,
            old: &old,
            kept: &kept,
            faces,
            top: largest.1,
        };
        for f in &mut self.state.features {
            let mut changed = f.kind.clone();
            changed.visit_links(&mut renumber);
            // Names compare without what they say of their element: a kind
            // that differs in that alone is as good as unchanged.
            if changed != f.kind {
                f.kind = changed;
            }
        }
        // The colour of a face goes with it; that of a lost one says nothing.
        let table = &mut self.state.graphics;
        let of_solid = |e: &FaceGraphics| is_of(&e.face, id);
        let mut own: Vec<FaceGraphics> = table
            .faces
            .iter()
            .filter(|e| of_solid(e))
            .cloned()
            .collect();
        table.faces.retain(|e| !of_solid(e));
        own.retain(|e| !renumber.is_lost(&e.face));
        for e in own {
            let element = ElementId(renumber.number(e.face.element.0));
            table.set_face(FaceName { element, ..e.face }, e.graphics);
        }
        if let Some(f) = self.feature_mut(id) {
            f.kind = kind;
        }
        Ok(kept.iter().filter(|k| k.is_none()).count())
    }
}

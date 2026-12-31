// SPDX-License-Identifier: AGPL-3.0-or-later
//! Making a hole wider or narrower in its part (docs/design/standard-parts.md
//! section 6), however it was made: a Hole by its diameter, the circle of a
//! sketch by its dimension, any other round face by a Thickness on it.
//!
//! Each way is tried and looked at: the face must have the new radius and
//! the part no more errors than before, else the part is put back and the
//! next way follows.

use crate::doc::{FeatureId, FeatureKind, HoleType, Thickness};
use crate::naming::{FaceName, SubName, SubRef};
use crate::params::{fields, ParamRef};
use crate::screw_holes::{self, Fit, SCREWS};
use crate::session::Session;
use crate::sketch::{ConstraintKind, ElementId, Geom, SketchEntity};
use kangal_kernel::surface::Surface;

/// How far the radius of a hole made to fit may be off, mm.
const NEAR: f64 = 1e-6;

type Way = fn(&mut Session, &FaceName, f64) -> Option<()>;
const WAYS: [Way; 3] = [by_hole, by_circle, by_thickness];

/// Gives the round face `face` of the part `s` holds the diameter
/// `diameter`; false if no way led there. The caller takes the undo step.
pub(crate) fn set(s: &mut Session, face: &FaceName, diameter: f64) -> bool {
    let radius = diameter / 2.0;
    if is_so(s, face, radius) {
        return true;
    }
    // A screw is screwed into a tapped hole, it does not pass it.
    if is_tapped(s, face) {
        return false;
    }
    let before = s.cx.doc.state.clone();
    let errors = s.cx.build.failures();
    for way in WAYS {
        if way(s, face, diameter).is_some() {
            s.refresh();
            if s.cx.build.failures() <= errors && is_so(s, face, radius) {
                return true;
            }
        }
        if s.cx.doc.state != before {
            s.cx.doc.state = before.clone();
            s.refresh();
        }
    }
    false
}

fn radius_of(s: &Session, face: &FaceName) -> Option<f64> {
    let shape = s.cx.build.shape(face.feature)?;
    let SubRef::Face(f) = shape.resolve(&SubName::Face(*face)).ok()? else {
        return None;
    };
    match &shape.solid.faces[f].surface {
        Surface::Cylinder(c) => Some(c.radius),
        _ => None,
    }
}

fn is_so(s: &Session, face: &FaceName, radius: f64) -> bool {
    radius_of(s, face).is_some_and(|r| (r - radius).abs() <= NEAR)
}

/// The feature that made the face; a copy in a pattern follows its original.
fn maker(face: &FaceName) -> FeatureId {
    face.instance.map_or(face.feature, |i| i.of)
}

fn is_tapped(s: &Session, face: &FaceName) -> bool {
    let made = s.cx.doc.feature(maker(face)).map(|f| &f.kind);
    matches!(made, Some(FeatureKind::Hole(h)) if h.thread.threaded)
}

/// A Hole: its diameter, and a head too small for the new screw.
fn by_hole(s: &mut Session, face: &FaceName, diameter: f64) -> Option<()> {
    let target = ParamRef::feature(maker(face), "Diameter");
    let FeatureKind::Hole(hole) = &s.cx.doc.feature(maker(face))?.kind else {
        return None;
    };
    let old = hole.clone();
    // The hole is cut wider than it says by the play of printed holes.
    let [play, _] = crate::hole::play(&s.cx.doc, &old);
    s.cx.doc.set_param_value(&target, diameter - play).ok()?;
    let medium = |s: &&screw_holes::ScrewSize| s.clearance[Fit::Normal as usize] == diameter;
    let size = SCREWS.iter().find(medium)?;
    let mut fitted = old.clone();
    screw_holes::apply(size, &mut fitted, Fit::Normal);
    if let Some(FeatureKind::Hole(h)) = s.cx.doc.feature_mut(maker(face)).map(|f| &mut f.kind) {
        h.screw = fitted.screw;
        // A head the user made larger stays.
        if h.kind != HoleType::Simple && fitted.head_diameter > old.head_diameter {
            (h.head_diameter, h.head_depth) = (fitted.head_diameter, fitted.head_depth);
        }
    }
    Some(())
}

/// A round outline of a sketch: its dimension, or without one its circle.
fn by_circle(s: &mut Session, face: &FaceName, diameter: f64) -> Option<()> {
    let doc = &s.cx.doc;
    let sketch = match &doc.feature(maker(face))?.kind {
        FeatureKind::Pad(x) | FeatureKind::Pocket(x) => x.sketch,
        _ => return None,
    };
    let drawn = doc.sketch(sketch)?;
    let circle = face.element;
    let is_circle = |e: ElementId| {
        let curve = drawn.element(e).map(|e| e.curve.clone());
        matches!(curve, Some(SketchEntity::Circle { .. }))
    };
    if !is_circle(circle) {
        return None;
    }
    let dimension = drawn
        .constraints
        .iter()
        .filter(|c| c.drives())
        .find_map(|c| {
            let of = |r: &crate::sketch::Ref| r.geom == Geom::Element(circle);
            match &c.kind {
                ConstraintKind::Radius { circle, .. } if of(circle) => Some((c.id, diameter / 2.0)),
                ConstraintKind::Diameter { circle, .. } if of(circle) => Some((c.id, diameter)),
                _ => None,
            }
        });
    if let Some((id, value)) = dimension {
        let target = ParamRef::feature(sketch, fields::dimension_path(id));
        return s.cx.doc.set_param_value(&target, value).ok();
    }
    let drawn = s.cx.doc.sketch_mut(sketch)?;
    let own = drawn.elements.iter_mut().find(|e| e.id == circle)?;
    if let SketchEntity::Circle { radius, .. } = &mut own.curve {
        *radius = diameter / 2.0;
    }
    // What the circle is tied to may hold it back; the result shows that.
    crate::constrain::solve(drawn, &[]);
    Some(())
}

/// Any other round face, of an imported solid too: moved outwards.
fn by_thickness(s: &mut Session, face: &FaceName, diameter: f64) -> Option<()> {
    let body = s.cx.build.shape(face.feature)?.feature;
    let thinner = radius_of(s, face)? - diameter / 2.0;
    let data = Thickness {
        thickness: thinner,
        faces: vec![*face],
        ..Thickness::new()
    };
    let kind = FeatureKind::Thickness(data);
    s.cx.doc.add_to(Some(body), "Thickness", kind);
    Some(())
}

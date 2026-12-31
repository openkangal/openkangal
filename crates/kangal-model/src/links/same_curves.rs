// SPDX-License-Identifier: AGPL-3.0-or-later
//! Whether another sketch can take the place of one whose curves are named
//! by number (docs/design/features.md §15, Replace). Two sketches number
//! their curves on their own: a number says the same in both only when it is
//! shown that both curves have the same place in the drawing.

use super::LinkVisitor;
use crate::build::SKETCH_TOL;
use crate::doc::{FeatureId, FeatureKind, ProfileSource, Reference, Revolution};
use crate::naming::{FaceName, Role};
use crate::sketch::{Element, ElementId, Part, Sketch, SketchEntity};
use glam::DVec2;

/// The cosine of the largest angle between the directions of two curves
/// that count as lying alike, and between the sides they lie on.
const ALIKE: f64 = std::f64::consts::FRAC_1_SQRT_2;

/// The first of `features` that names a curve of sketch `old` by a number
/// which is not shown to be the same curve in `new` (`None`: what takes its
/// place is no sketch). `changed`: the features that take the new sketch;
/// the faces they make carry its numbers.
pub fn first_unlike(
    features: &[(FeatureId, &FeatureKind)],
    changed: &[FeatureId],
    old: (FeatureId, &Sketch),
    new: Option<&Sketch>,
) -> Option<FeatureId> {
    let one_outline = new.is_some_and(|new| chains(old.1) == 1 && chains(new) == 1);
    let makers: Vec<FeatureId> = features
        .iter()
        .filter(|(id, kind)| changed.contains(id) && numbers_faces_by(kind, old.0))
        .map(|(id, _)| *id)
        .collect();
    let mut found = features.iter().filter(|(id, kind)| {
        let changes = changed.contains(id);
        let mut names = Names {
            sketch: old.0,
            makers: &makers,
            curves: if changes {
                own_numbers(kind, old.0)
            } else {
                Vec::new()
            },
            elements: changes,
            caps: Vec::new(),
        };
        // The walk may change what it sees; this one changes nothing.
        (*kind).clone().visit_links(&mut names);
        let caps = names.caps.into_iter().filter(|_| !one_outline);
        let mut numbers = names.curves.into_iter().chain(caps);
        numbers.any(|n| !new.is_some_and(|new| same_curve(old.1, new, n)))
    });
    found.next().map(|(id, _)| *id)
}

/// Does a feature that uses `sketch` name its faces after the curves of it?
fn numbers_faces_by(kind: &FeatureKind, sketch: FeatureId) -> bool {
    match kind {
        // A hole's faces have numbers of their own.
        FeatureKind::Hole(_) => false,
        FeatureKind::Rib(x) | FeatureKind::Slot(x) => x.sketch == sketch,
        _ => kind.profile_sketch().is_none_or(|own| own == sketch),
    }
}

/// The curves of `sketch` a feature keeps by number beside its links.
fn own_numbers(kind: &FeatureKind, sketch: FeatureId) -> Vec<ElementId> {
    let turned = match kind {
        FeatureKind::SurfaceRevolve(x) => Some(&x.revolution),
        _ => kind.revolution(),
    };
    let turned = turned.filter(|x| x.sketch == sketch);
    let pushed = kind.extrusion().filter(|x| x.sketch == sketch);
    let swept = match kind {
        FeatureKind::Rib(x) | FeatureKind::Slot(x) if x.sketch == sketch => x.profile.as_ref(),
        _ => None,
    };
    let profile = swept
        .or_else(|| pushed?.profile.as_ref())
        .or_else(|| turned?.profile.as_ref());
    let mut out: Vec<ElementId> = match profile {
        Some(ProfileSource::Elements(ids)) => ids.clone(),
        _ => Vec::new(),
    };
    if let FeatureKind::SolidCombine(x) = kind {
        let both = [(x.first, &x.first_profile), (x.second, &x.second_profile)];
        for (of, profile) in both {
            if let (true, Some(ProfileSource::Elements(ids))) = (of == Some(sketch), profile) {
                out.extend(ids);
            }
        }
    }
    out.extend(pushed.iter().flat_map(|x| &x.domains).map(|d| d.region));
    let in_sketch =
        |x: &&Revolution| x.axis_line.is_none() && x.axis_frame.is_none() && x.axis_ref.is_none();
    out.extend(turned.filter(in_sketch).map(|x| x.axis));
    out
}

/// Collects the curve numbers in a feature's links: of elements of the
/// sketch, and of faces the changed features made (or copies of them).
struct Names<'a> {
    sketch: FeatureId,
    makers: &'a [FeatureId],
    curves: Vec<ElementId>,
    /// Are elements of the sketch itself collected too?
    elements: bool,
    /// Ends of an extrusion or revolution, named after a curve of their
    /// outline: with one outline there is no doubt which they are.
    caps: Vec<ElementId>,
}

impl LinkVisitor for Names<'_> {
    fn feature(&mut self, _: &mut FeatureId) {}

    fn face(&mut self, face: &mut FaceName) {
        let maker = face.instance.map_or(face.feature, |copy| copy.of);
        if !self.makers.contains(&maker) || face.element == ElementId(0) {
            return;
        }
        match face.role {
            Role::StartCap | Role::EndCap => self.caps.push(face.element),
            _ => self.curves.push(face.element),
        }
    }

    fn reference(&mut self, reference: &mut Reference) {
        match reference {
            Reference::Element { sketch, element } if self.elements && *sketch == self.sketch => {
                self.curves.push(*element)
            }
            Reference::Sub(sub) => self.sub(sub),
            _ => {}
        }
    }
}

/// Is curve `n` the same curve of the drawing in both sketches: of one
/// kind, joined to the same curves, lying the same way on the same side?
fn same_curve(old: &Sketch, new: &Sketch, n: ElementId) -> bool {
    let (Some(a), Some(b)) = (old.element(n), new.element(n)) else {
        return false;
    };
    a.role == b.role
        && std::mem::discriminant(&a.curve) == std::mem::discriminant(&b.curve)
        && joined(old, a) == joined(new, b)
        && alike(along(a), along(b))
        && alike(side(old, a), side(new, b))
}

/// Do two vectors point the same way, or are both nothing?
fn alike(a: Option<DVec2>, b: Option<DVec2>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.dot(b) >= ALIKE,
        (None, None) => true,
        _ => false,
    }
}

/// The two ends of an open curve.
fn ends(e: &Element) -> Option<[DVec2; 2]> {
    let end = |part| {
        let points = e.points();
        let at = points.iter().find(|(r, _)| r.part == part);
        at.map(|(_, p)| *p)
    };
    if matches!(e.curve, SketchEntity::Point { .. }) {
        return None;
    }
    Some([end(Part::Start)?, end(Part::End)?])
}

/// The way from the start of an open curve to its end.
fn along(e: &Element) -> Option<DVec2> {
    let [a, b] = ends(e)?;
    (b - a).try_normalize()
}

/// The middle of the points that make a curve.
fn middle(e: &Element) -> Option<DVec2> {
    let points = e.points();
    let sum: DVec2 = points.iter().map(|(_, p)| *p).sum();
    (!points.is_empty()).then(|| sum / points.len() as f64)
}

/// On which side of the drawing's middle a curve lies; `None` in it.
fn side(sketch: &Sketch, e: &Element) -> Option<DVec2> {
    let middles: Vec<DVec2> = sketch
        .profile_elements()
        .into_iter()
        .filter_map(middle)
        .collect();
    let centre = middles.iter().sum::<DVec2>() / middles.len().max(1) as f64;
    let size = middles.iter().map(|m| m.distance(centre));
    let size = size.fold(0.0, f64::max);
    let way = middle(e)? - centre;
    (way.length() > 1e-6 * size.max(SKETCH_TOL)).then(|| way.normalize_or_zero())
}

/// The curves that share an end with `e`, by number.
fn joined(sketch: &Sketch, e: &Element) -> Vec<ElementId> {
    let Some(mine) = ends(e) else {
        return Vec::new();
    };
    let touches = |other: &&Element| {
        ends(other).is_some_and(|theirs| {
            let near = |p: &DVec2| mine.iter().any(|q| q.distance(*p) <= 10.0 * SKETCH_TOL);
            theirs.iter().any(near)
        })
    };
    let others = sketch.profile_elements().into_iter();
    let mut ids: Vec<ElementId> = others
        .filter(|o| o.id != e.id)
        .filter(touches)
        .map(|o| o.id)
        .collect();
    ids.sort();
    ids
}

/// How many separate outlines the profile of `sketch` has.
fn chains(sketch: &Sketch) -> usize {
    let curves: Vec<&Element> = sketch
        .profile_elements()
        .into_iter()
        .filter(|e| !matches!(e.curve, SketchEntity::Point { .. }))
        .collect();
    let mut seen: Vec<ElementId> = Vec::new();
    let mut count = 0;
    for first in &curves {
        if seen.contains(&first.id) {
            continue;
        }
        count += 1;
        let mut open = vec![*first];
        while let Some(e) = open.pop() {
            if seen.contains(&e.id) {
                continue;
            }
            seen.push(e.id);
            let next = joined(sketch, e);
            open.extend(curves.iter().filter(|c| next.contains(&c.id)));
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::{Document, Extrusion, Revolution};
    use crate::sketch::Support;

    fn sketch(doc: &Document, points: &[[f64; 2]]) -> Sketch {
        let mut s = Sketch::new(Support::Plane(doc.state.features[0].id));
        for (i, a) in points.iter().enumerate() {
            let b = points[(i + 1) % points.len()];
            s.add(SketchEntity::Line {
                a: DVec2::from_array(*a),
                b: DVec2::from_array(b),
            });
        }
        s
    }

    const PLATE: [[f64; 2]; 4] = [[0.0, 0.0], [10.0, 0.0], [10.0, 5.0], [0.0, 5.0]];

    #[test]
    fn a_curve_is_the_same_when_it_has_the_same_place() {
        let doc = Document::new();
        let old = sketch(&doc, &PLATE);
        // Larger and elsewhere, drawn the same way round.
        let grown = PLATE.map(|[x, y]| [3.0 * x + 40.0, 4.0 * y - 7.0]);
        let grown = sketch(&doc, &grown);
        // Begun at the next corner: number 1 is the right side.
        let turned = sketch(&doc, &[PLATE[1], PLATE[2], PLATE[3], PLATE[0]]);
        for e in old.profile_elements() {
            assert!(same_curve(&old, &grown, e.id));
            assert!(!same_curve(&old, &turned, e.id));
        }
        let gone = sketch(&doc, &PLATE[..3]);
        assert!(!same_curve(&old, &gone, old.elements[3].id));
    }

    #[test]
    fn numbers_a_feature_keeps_are_checked() {
        let doc = Document::new();
        let (sketch_id, user) = (FeatureId(90), FeatureId(91));
        let old = sketch(&doc, &PLATE);
        let turned = sketch(&doc, &[PLATE[1], PLATE[2], PLATE[3], PLATE[0]]);
        let whole = FeatureKind::Pad(Extrusion::new(sketch_id, 5.0));
        let shaft = FeatureKind::Shaft(Revolution::new(sketch_id, old.elements[0].id));
        let unlike = |kind: &FeatureKind, new: Option<&Sketch>| {
            first_unlike(&[(user, kind)], &[user], (sketch_id, &old), new)
        };
        assert_eq!(unlike(&whole, Some(&turned)), None);
        assert_eq!(unlike(&whole, None), None);
        assert_eq!(unlike(&shaft, Some(&old)), None);
        assert_eq!(unlike(&shaft, Some(&turned)), Some(user));
        assert_eq!(unlike(&shaft, None), Some(user));
    }
}

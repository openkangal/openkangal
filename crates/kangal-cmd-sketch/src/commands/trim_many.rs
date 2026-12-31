// SPDX-License-Identifier: AGPL-3.0-or-later
//! Trim of several elements at once (docs/design/sketch-options.md, "Trim of
//! several elements"): the elements selected before the tool are cut by one
//! other element, and the parts on the side the user points at stay.

use super::modify::{linked, replace, Piece};
use super::trim::{join, moved_ends};
use crate::geom2;
use crate::sketch::{ElementId, Sketch, SketchEntity};
use glam::DVec2;

/// The elements to cut, and the one that cuts once it is picked.
pub(super) struct Many {
    curves: Vec<(ElementId, SketchEntity)>,
    cutter: Option<(ElementId, SketchEntity)>,
    cursor: DVec2,
}

/// Which side of `cutter` the point is on: +1 left of the way it runs, -1
/// right (for a circle: inside and outside).
fn side(cutter: &SketchEntity, p: DVec2) -> f64 {
    let (on, along) = match *cutter {
        SketchEntity::Line { a, b } => (a, b - a),
        _ => {
            let span = geom2::param_span(cutter);
            let (u, h) = (geom2::param(cutter, p), 1.0e-6 * span);
            let along = geom2::point_at(cutter, u + h) - geom2::point_at(cutter, u - h);
            (geom2::point_at(cutter, u), along)
        }
    };
    along.perp_dot(p - on).signum()
}

/// The parts of `curve` on the side `keep` of `cutter`; `None` when it is
/// not cut.
fn kept(curve: &SketchEntity, cutter: &SketchEntity, keep: f64) -> Option<Vec<Piece>> {
    let cuts = geom2::intersections(curve, cutter);
    let pieces = Piece::split(curve, &cuts);
    if cuts.is_empty() || pieces.len() < 2 {
        return None;
    }
    let middle = |c: &SketchEntity| geom2::point_at(c, 0.5 * geom2::param_span(c));
    Some(
        pieces
            .into_iter()
            .filter(|p| side(cutter, middle(&p.curve)) == keep)
            .collect(),
    )
}

impl Many {
    /// Of the selected elements `ids`; `None` for fewer than two, which the
    /// tool takes as its first pick.
    pub fn of(sketch: &Sketch, ids: &[ElementId]) -> Option<Many> {
        let curves: Vec<(ElementId, SketchEntity)> = ids
            .iter()
            .filter_map(|id| sketch.element(*id))
            .filter(|e| !matches!(e.curve, SketchEntity::Point { .. }))
            .map(|e| (e.id, e.curve.clone()))
            .collect();
        (curves.len() >= 2).then_some(Many {
            curves,
            cutter: None,
            cursor: DVec2::ZERO,
        })
    }

    pub fn has_cutter(&self) -> bool {
        self.cutter.is_some()
    }

    /// Takes the element that cuts: any other one that crosses one of them.
    pub fn take_cutter(&mut self, sketch: &Sketch, id: ElementId) -> bool {
        let Some(curve) = sketch.element(id).map(|e| e.curve.clone()) else {
            return false;
        };
        let others = self.curves.iter().filter(|(k, _)| *k != id);
        let crosses = others
            .clone()
            .any(|(_, c)| !geom2::intersections(c, &curve).is_empty());
        if crosses {
            self.curves.retain(|(k, _)| *k != id);
            self.cutter = Some((id, curve));
        }
        crosses
    }

    pub fn hover(&mut self, p: DVec2) {
        self.cursor = p;
    }

    /// What stays, with the side the cursor is on.
    pub fn preview(&self) -> Vec<SketchEntity> {
        let Some((_, cutter)) = &self.cutter else {
            return Vec::new();
        };
        let keep = side(cutter, self.cursor);
        self.curves
            .iter()
            .flat_map(|(_, c)| match kept(c, cutter, keep) {
                Some(pieces) => pieces.into_iter().map(|p| p.curve).collect(),
                None => vec![c.clone()],
            })
            .collect()
    }

    /// Cuts them, keeping what lies on the side of `p`. Elements that do not
    /// reach the cutter stay as they are.
    pub fn cut(&self, sketch: &mut Sketch, p: DVec2) {
        let Some((cutter_id, cutter)) = &self.cutter else {
            return;
        };
        let from = sketch.next_constraint;
        let keep = side(cutter, p);
        for (id, curve) in &self.curves {
            let Some(pieces) = kept(curve, cutter, keep) else {
                continue;
            };
            if pieces.is_empty() {
                sketch.remove(*id);
                continue;
            }
            let ids = replace(sketch, *id, &pieces);
            for (piece_id, piece) in ids.iter().zip(&pieces) {
                for (end, at) in moved_ends(*piece_id, piece) {
                    join(sketch, end, at, &[(at, *cutter_id)]);
                }
            }
        }
        linked::settle(sketch, from);
    }
}

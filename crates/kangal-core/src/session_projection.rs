// SPDX-License-Identifier: AGPL-3.0-or-later
//! The session's side of Project / Intersect 3D Elements and of snapping to
//! the sketch and the solid while drawing (docs/design/sketch-projection.md,
//! docs/design/auto-constraints.md): the snap candidates gathered once per
//! update, what a snap hands the tools, Isolate, and what the views read
//! about linked elements.

use crate::body::Body;
use crate::command::Cx;
use crate::doc::FeatureId;
use crate::projection::{self, SnapCandidates};
use crate::session::Session;
use crate::sketch::{ElementId, LinkKind, Ref, SketchEntity};
use glam::DVec2;
use kangal_kernel::geom::Plane;
use std::sync::Arc;

/// What an indicated point snaps to (`Session::snap_hit`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnapTarget {
    /// Nothing: the point stays where it was indicated.
    None,
    /// A grid intersection.
    Grid,
    /// A point of the sketch (an end, a centre, a point, the origin).
    Sketch(Ref),
    /// A point on a line, circle or arc of the sketch (`Ref::curve`): the
    /// tools add a point-on-curve coincidence.
    Curve(Ref),
    /// A corner of the solid lying in the sketch plane (an index into
    /// `SnapCandidates::corners`). It only places the point.
    Corner(usize),
    /// The middle of an edge of the solid, or the centre of a round one (an
    /// index into `SnapCandidates::middles`). It only places the point.
    Middle(usize),
    /// The middle of an element of the sketch (its `Ref::curve`), asked for
    /// by the contextual menu: the point is held on the element.
    Half(Ref),
    /// A point on an edge of the solid lying in the sketch plane (an index
    /// into `SnapCandidates::edges`). It only places the point.
    Edge(usize),
}

impl SnapTarget {
    /// Is it something of the sketch or the solid (not the grid)?
    pub fn is_geometry(self) -> bool {
        matches!(
            self,
            SnapTarget::Sketch(_)
                | SnapTarget::Curve(_)
                | SnapTarget::Corner(_)
                | SnapTarget::Middle(_)
                | SnapTarget::Half(_)
                | SnapTarget::Edge(_)
        )
    }
}

/// A point this close to a curve of the sketch lies on it even when the
/// snapping distance is 0 (exact coordinates computed on a circle are off by
/// rounding). Equal to the tolerance profiles are closed with.
pub const ON_CURVE: f64 = crate::constrain::DEGENERATE_TOL;

/// What the session keeps for snapping to the solid.
#[derive(Default)]
pub(crate) struct ProjectionState {
    /// The edges and corners of the sketch being edited, gathered after
    /// each update (never per frame).
    pub candidates: SnapCandidates,
    /// What they were gathered from.
    source: Option<SnapSource>,
}

/// What the snap candidates of a sketch depend on: its plane and the solids
/// at its place. The solids are held, so an address is never reused.
struct SnapSource {
    plane: Plane,
    bodies: Vec<Arc<Body>>,
}

impl SnapSource {
    fn now(cx: &Cx, sketch: FeatureId) -> Option<SnapSource> {
        let plane = crate::build::sketch_plane(&cx.doc, &cx.build, sketch).ok()?;
        let states = cx.build.sketch_inputs.iter().find(|s| s.0 == sketch)?;
        Some(SnapSource {
            plane,
            bodies: states.1.iter().filter_map(|b| b.1.clone()).collect(),
        })
    }
}

impl PartialEq for SnapSource {
    fn eq(&self, other: &Self) -> bool {
        self.plane == other.plane
            && self.bodies.len() == other.bodies.len()
            && self
                .bodies
                .iter()
                .zip(&other.bodies)
                .all(|(a, b)| Arc::ptr_eq(a, b))
    }
}

impl Session {
    /// The edges and corners the drawing tools snap to in the sketch being
    /// edited (empty outside the Sketcher).
    pub fn snap_candidates(&self) -> &SnapCandidates {
        &self.projection.candidates
    }

    /// Gathers the snap candidates again when the model was updated or
    /// another sketch is edited (called by `refresh`).
    pub(crate) fn gather_snap_candidates(&mut self, rebuilt: bool) {
        match self.cx.active_sketch {
            None => self.projection.candidates = SnapCandidates::default(),
            Some(id) if rebuilt || self.projection.candidates.sketch != Some(id) => {
                // Drawing in the sketch updates the model at every point,
                // but not the solids: projecting a free-form edge takes a
                // tenth of a second and more, so it is done once for them.
                let source = SnapSource::now(&self.cx, id);
                if source.is_none()
                    || self.projection.candidates.sketch != Some(id)
                    || self.projection.source != source
                {
                    self.projection.candidates =
                        projection::snap_candidates(&self.cx.doc, &self.cx.build, id);
                    self.projection.source = source;
                }
            }
            Some(_) => {}
        }
    }

    /// The point the cursor snaps to within `tol` (sketch units) and what it
    /// is: a point of the sketch first, then a line, circle or arc of the
    /// sketch (within `tol`, at least [`ON_CURVE`]), then (Snap to 3D on) a
    /// corner, a middle or an edge of the solid, then the grid.
    pub fn snap_hit(&self, p: DVec2, tol: f64) -> (DVec2, SnapTarget) {
        let Some(sketch) = self.cx.active_sketch.and_then(|s| self.cx.doc.sketch(s)) else {
            return (p, SnapTarget::None);
        };
        // A dimension's label being placed follows the cursor freely: no
        // points, curves, axes or grid.
        if self.active.as_ref().is_some_and(|c| c.placing().is_some()) {
            return (p, SnapTarget::None);
        }
        if let Some(held) = self.held_snap(p, tol) {
            return held;
        }
        let nearest = |items: &mut dyn Iterator<Item = (usize, DVec2)>| {
            items
                .filter(|(_, q)| q.distance(p) <= tol)
                .min_by(|a, b| a.1.distance(p).total_cmp(&b.1.distance(p)))
        };
        if let Some((r, q)) = sketch
            .snap_targets()
            .into_iter()
            .filter(|(_, q)| q.distance(p) <= tol)
            .min_by(|a, b| a.1.distance(p).total_cmp(&b.1.distance(p)))
        {
            return (q, SnapTarget::Sketch(r));
        }
        // The sketch's H and V axes are lines like the others: a point on them
        // gets its point-on-axis coincidence. With the grid on, the grid
        // intersection on the axis is taken.
        let on_axis = |r: Ref, q: DVec2| {
            let g = self.cx.grid.nearest(p);
            let on = if r == Ref::H_AXIS { g.y } else { g.x };
            let q = if self.cx.grid.snap && on.abs() <= 1.0e-12 && g.distance(p) <= tol {
                g
            } else {
                q
            };
            (r, q)
        };
        let axes = [
            on_axis(Ref::H_AXIS, DVec2::new(p.x, 0.0)),
            on_axis(Ref::V_AXIS, DVec2::new(0.0, p.y)),
        ];
        if let Some((r, q)) = sketch
            .elements
            .iter()
            .filter(|e| {
                matches!(
                    e.curve,
                    SketchEntity::Line { .. }
                        | SketchEntity::Circle { .. }
                        | SketchEntity::Arc { .. }
                )
            })
            .map(|e| (Ref::curve(e.id), crate::geom2::nearest_point(&e.curve, p)))
            .chain(axes)
            .filter(|(_, q)| q.distance(p) <= tol.max(ON_CURVE))
            .min_by(|a, b| a.1.distance(p).total_cmp(&b.1.distance(p)))
        {
            return (q, SnapTarget::Curve(r));
        }
        let c = &self.projection.candidates;
        if self.cx.grid.snap_3d && c.sketch == self.cx.active_sketch {
            if let Some((i, q)) = nearest(&mut c.corners.iter().map(|x| x.0).enumerate()) {
                return (q, SnapTarget::Corner(i));
            }
            if let Some((i, q)) = nearest(&mut c.middles.iter().copied().enumerate()) {
                return (q, SnapTarget::Middle(i));
            }
            let on = c
                .edges
                .iter()
                .map(|(curve, _)| projection::nearest_on(curve, p))
                .enumerate();
            if let Some((i, q)) = nearest(&mut on.into_iter()) {
                return (q, SnapTarget::Edge(i));
            }
        }
        if let Some(found) = self.lined_up(p, tol) {
            return (found.at, found.target);
        }
        if self.cx.grid.snap {
            // The grid intersection within the same capture distance as a
            // point, so tol 0 (exact coordinates) never moves a point.
            let g = self.cx.grid.nearest(p);
            if g.distance(p) <= tol {
                return (g, SnapTarget::Grid);
            }
        }
        (p, SnapTarget::None)
    }

    /// The sketch reference a snap stands for, for the tool to constrain the
    /// new point to: a point or a curve of the sketch. A corner or an edge of
    /// the solid only places the point: nothing is projected and
    /// nothing is constrained (Project 3D Elements does that when asked).
    pub(crate) fn snap_ref(&self, target: SnapTarget) -> Option<Ref> {
        match target {
            SnapTarget::Sketch(r) | SnapTarget::Curve(r) | SnapTarget::Half(r) => Some(r),
            SnapTarget::None
            | SnapTarget::Grid
            | SnapTarget::Corner(_)
            | SnapTarget::Middle(_)
            | SnapTarget::Edge(_) => None,
        }
    }

    /// Isolate: the selected projected or intersected elements of the
    /// sketch being edited become ordinary geometry. One undo step.
    pub(crate) fn isolate_selected(&mut self) -> bool {
        let Some(sketch) = self.cx.active_sketch else {
            return false;
        };
        let ids = self.linked_selection(sketch);
        if ids.is_empty() {
            return false;
        }
        self.cx.doc.checkpoint();
        if let Some(s) = self.cx.doc.sketch_mut(sketch) {
            for id in ids {
                s.isolate(id);
            }
        }
        true
    }

    /// The selected elements of `sketch` that follow 3D geometry.
    pub(crate) fn linked_selection(&self, sketch: FeatureId) -> Vec<ElementId> {
        let Some(s) = self.cx.doc.sketch(sketch) else {
            return Vec::new();
        };
        self.cx
            .selected_elements(sketch)
            .into_iter()
            .filter(|id| s.is_linked(*id))
            .collect()
    }

    /// Is element `id` of `sketch` linked, and is its source lost (the
    /// update keeps it where it was)? `None`: not linked.
    pub fn link_state(&self, sketch: FeatureId, id: ElementId) -> Option<LinkState> {
        let s = self.cx.doc.sketch(sketch)?;
        let link = s.link(id)?;
        let broken = self
            .cx
            .build
            .broken_links
            .iter()
            .find(|b| b.0 == sketch && b.1 == id)
            .map(|b| b.2);
        Some(LinkState {
            kind: link.kind,
            broken,
        })
    }
}

/// What the views show of a linked element (`Session::link_state`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinkState {
    pub kind: LinkKind,
    /// Why its source is lost, an i18n key; `None` while it follows it.
    pub broken: Option<&'static str>,
}

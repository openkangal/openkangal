// SPDX-License-Identifier: AGPL-3.0-or-later
//! Aiming the segment being drawn: the contextual menu makes it parallel or
//! perpendicular to the line nearest to where the menu was opened, or
//! tangent to the curve there (docs/design/sketch-inference.md, "Held and
//! asked-for snaps").

use super::forced_snap::Forced;
use super::Session;
use crate::command::{Aim, AimKind};
use crate::geom2;
use crate::session_projection::SnapTarget;
use crate::sketch::{Part, Ref, Sketch, SketchEntity};
use glam::DVec2;

/// The direction of a line or an axis.
fn direction(sketch: &Sketch, r: Ref) -> Option<DVec2> {
    if r == Ref::H_AXIS {
        return Some(DVec2::X);
    }
    if r == Ref::V_AXIS {
        return Some(DVec2::Y);
    }
    match sketch.element(r.element()?)?.curve {
        SketchEntity::Line { a, b } if r.part == Part::Curve => (b - a).try_normalize(),
        _ => None,
    }
}

/// How far `p` is from a line that has no ends.
fn beside(p: DVec2, from: DVec2, dir: DVec2) -> f64 {
    (p - from).perp_dot(dir).abs()
}

/// What `kind` can aim at, nearest to `p`.
fn target(sketch: &Sketch, kind: AimKind, p: DVec2) -> Option<Ref> {
    let mut all: Vec<(f64, Ref)> = Vec::new();
    for e in &sketch.elements {
        let away = match (&e.curve, kind) {
            (SketchEntity::Point { .. }, _) => continue,
            (SketchEntity::Line { .. }, AimKind::Tangent) => continue,
            (SketchEntity::Line { a, b }, _) => match (b - *a).try_normalize() {
                Some(dir) if e.infinite => beside(p, *a, dir),
                Some(_) => geom2::distance(&e.curve, p),
                None => continue,
            },
            (_, AimKind::Tangent) => geom2::distance(&e.curve, p),
            _ => continue,
        };
        all.push((away, Ref::curve(e.id)));
    }
    if kind != AimKind::Tangent {
        all.push((p.y.abs(), Ref::H_AXIS));
        all.push((p.x.abs(), Ref::V_AXIS));
    }
    // An element before the axis it lies on.
    all.into_iter()
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, r)| r)
}

/// Where a segment from `from` aimed at `aim` goes with the cursor at `p`:
/// a place on the line through `from`, or the point of contact.
enum Way {
    Along(DVec2),
    Touch(DVec2),
}

fn way(sketch: &Sketch, aim: Aim, from: DVec2, p: DVec2) -> Option<Way> {
    match aim.kind {
        AimKind::Parallel => direction(sketch, aim.to).map(Way::Along),
        AimKind::Perpendicular => direction(sketch, aim.to).map(|d| Way::Along(d.perp())),
        AimKind::Tangent => {
            let curve = &sketch.element(aim.to.element()?)?.curve;
            // Drawn from the curve itself, it leaves along it.
            if geom2::distance(curve, from) <= geom2::EPS {
                let span = geom2::param_span(curve);
                let (u, h) = (geom2::param(curve, from), 1.0e-6 * span);
                let along = geom2::point_at(curve, u + h) - geom2::point_at(curve, u - h);
                return along.try_normalize().map(Way::Along);
            }
            geom2::touching_points(from, curve)
                .into_iter()
                .min_by(|a, b| a.distance(p).total_cmp(&b.distance(p)))
                .map(Way::Touch)
        }
    }
}

impl Session {
    /// Does the running tool draw a segment from a point that can be aimed
    /// at another element?
    pub fn can_aim(&self) -> bool {
        self.active.as_ref().is_some_and(|c| c.run_from().is_some())
    }

    /// The contextual menu opened with the cursor at `p` on the sketch
    /// plane: what is chosen in it is looked for there.
    pub fn menu_opened_at(&mut self, p: DVec2) {
        self.forced_snap.menu_at = Some(p);
    }

    /// The segment being drawn is parallel, perpendicular or tangent to the
    /// element nearest to where the menu was opened. Tells why when there
    /// is no such element or no line from here touches it.
    pub fn aim_snap(&mut self, kind: AimKind) {
        let Some(from) = self.active.as_ref().and_then(|c| c.run_from()) else {
            return;
        };
        let p = self.forced_snap.menu_at.unwrap_or(from);
        let Some(sketch) = self.cx.active_sketch.and_then(|s| self.cx.doc.sketch(s)) else {
            return;
        };
        let Some(to) = target(sketch, kind, p) else {
            self.give_notice("err_aim_no_curve", None);
            return;
        };
        let aim = Aim { kind, to };
        if way(sketch, aim, from, p).is_none() {
            self.give_notice("err_aim_no_touch", None);
            return;
        }
        self.set_forced_snap(Forced::Toward(aim));
    }

    /// What the segment being drawn is aimed at.
    pub fn aim(&self) -> Option<Aim> {
        match self.forced_snap.now {
            Some(Forced::Toward(aim)) => Some(aim),
            _ => None,
        }
    }

    /// Where the end of the aimed segment goes: the line through its start,
    /// or the point where it touches.
    pub(super) fn aimed(&self, sketch: &Sketch, aim: Aim, p: DVec2) -> Option<Aimed> {
        let from = self.active.as_ref()?.run_from()?;
        Some(match way(sketch, aim, from, p)? {
            Way::Along(dir) => Aimed::Line(from, dir),
            Way::Touch(at) => Aimed::Point(at, SnapTarget::Curve(aim.to)),
        })
    }
}

/// An aimed end: anywhere on a line, or one point.
pub(super) enum Aimed {
    Line(DVec2, DVec2),
    Point(DVec2, SnapTarget),
}

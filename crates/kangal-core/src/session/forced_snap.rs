// SPDX-License-Identifier: AGPL-3.0-or-later
//! Snaps the user holds or asks for while drawing
//! (docs/design/sketch-inference.md): Ctrl keeps the point on what it is on
//! now, and the contextual menu makes the next point the end, the middle, the
//! centre or the crossing nearest to the cursor, however far it is.

use super::aimed_snap::Aimed;
use super::Session;
use crate::command::Aim;
use crate::geom2;
use crate::journal::Step;
use crate::session_projection::SnapTarget;
use crate::sketch::{Geom, Part, Ref, Sketch, SketchEntity};
use glam::DVec2;
use serde::{Deserialize, Serialize};

/// A point of an element asked for by the contextual menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SnapKind {
    EndPoint,
    Middle,
    Center,
    Crossing,
}

impl SnapKind {
    /// The menu's entries: i18n key and what it asks for.
    pub const MENU: [(&'static str, SnapKind); 4] = [
        ("snap_end_point", SnapKind::EndPoint),
        ("snap_middle", SnapKind::Middle),
        ("snap_center", SnapKind::Center),
        ("snap_crossing", SnapKind::Crossing),
    ];
}

/// What the next point is held to.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Forced {
    /// The nearest point of this kind.
    Nearest(SnapKind),
    /// Anywhere on the line, circle or ellipse of a curve of the sketch.
    On(Ref),
    /// Anywhere on the straight line through `from`: a level, parallel or
    /// perpendicular segment stays so.
    Along { from: [f64; 2], dir: [f64; 2] },
    /// Where the segment being drawn stands so to another element.
    Toward(Aim),
}

/// What is held now, and whether Ctrl was down when last reported.
#[derive(Debug, Default)]
pub(super) struct ForcedSnap {
    pub(super) now: Option<Forced>,
    ctrl: bool,
    /// Where the contextual menu was opened.
    pub(super) menu_at: Option<DVec2>,
}

/// The curve `r` stands for, the sketch's axes as lines.
fn curve_of(sketch: &Sketch, r: Ref) -> Option<SketchEntity> {
    let axis = |b| SketchEntity::Line { a: DVec2::ZERO, b };
    match r.geom {
        Geom::HAxis => Some(axis(DVec2::X)),
        Geom::VAxis => Some(axis(DVec2::Y)),
        Geom::Element(id) if r.part == Part::Curve => Some(sketch.element(id)?.curve.clone()),
        _ => None,
    }
}

/// The point of the carrier of `curve` nearest `p`.
fn on_carrier(curve: &SketchEntity, p: DVec2) -> DVec2 {
    if let SketchEntity::Line { a, b } = *curve {
        let d = (b - a).normalize_or(DVec2::X);
        return a + d * (p - a).dot(d);
    }
    match geom2::circle_of(curve) {
        Some((c, r)) => c + (p - c).normalize_or(DVec2::X) * r,
        None => geom2::nearest_point(curve, p),
    }
}

/// The nearest point of kind `kind`, and what it is.
fn nearest(sketch: &Sketch, kind: SnapKind, p: DVec2) -> Option<(DVec2, SnapTarget)> {
    let mut all: Vec<(DVec2, SnapTarget)> = Vec::new();
    let curves: Vec<_> = (sketch.elements.iter())
        .filter(|e| !matches!(e.curve, SketchEntity::Point { .. }))
        .collect();
    match kind {
        SnapKind::EndPoint | SnapKind::Center => {
            let wanted = |part: Part| match kind {
                SnapKind::Center => part == Part::Center,
                _ => matches!(part, Part::Start | Part::End),
            };
            for e in &curves {
                let points = e.points().into_iter().filter(|(r, _)| wanted(r.part));
                all.extend(points.map(|(r, q)| (q, SnapTarget::Sketch(r))));
            }
        }
        SnapKind::Middle => {
            for e in &curves {
                if e.infinite || e.curve.is_closed_curve() {
                    continue;
                }
                let Some(run) = crate::curve_steps::Run::of(&e.curve) else {
                    continue;
                };
                if let Some(q) = run.at(run.length() / 2.0) {
                    all.push((q, SnapTarget::Half(Ref::curve(e.id))));
                }
            }
        }
        SnapKind::Crossing => {
            for (i, a) in curves.iter().enumerate() {
                for b in &curves[i + 1..] {
                    let on = SnapTarget::Curve(Ref::curve(a.id));
                    let meets = geom2::intersections(&a.curve, &b.curve);
                    all.extend(meets.into_iter().map(|q| (q, on)));
                }
            }
        }
    }
    all.into_iter()
        .min_by(|a, b| a.0.distance(p).total_cmp(&b.0.distance(p)))
}

impl Session {
    /// The next point goes to the nearest point of this kind (the contextual
    /// menu while a tool waits for a point).
    pub fn force_snap(&mut self, kind: SnapKind) {
        self.forced_snap.now = Some(Forced::Nearest(kind));
    }

    /// Whether Ctrl is down, with the cursor at `p`; the front end reports it
    /// every frame. Pressing it holds the point on the curve it is on, or on
    /// the direction found for the segment; a snap to a point leaves nothing
    /// to hold. Letting go frees it.
    pub fn hold_snap(&mut self, down: bool, p: Option<DVec2>, tol: f64) {
        if down == self.forced_snap.ctrl {
            return;
        }
        self.forced_snap.ctrl = down;
        let kept = matches!(
            self.forced_snap.now,
            Some(Forced::Nearest(_) | Forced::Toward(_))
        );
        if !down {
            if !kept {
                self.forced_snap.now = None;
            }
            return;
        }
        let (Some(p), Some(cmd), false) = (p, &self.active, kept) else {
            return;
        };
        if !cmd.request().point {
            return;
        }
        let along = cmd.run_along();
        self.forced_snap.now = match self.snap_hit(p, tol).1 {
            SnapTarget::Curve(r) => Some(Forced::On(r)),
            SnapTarget::None => along.map(|(from, dir)| Forced::Along {
                from: from.to_array(),
                dir: dir.to_array(),
            }),
            _ => None,
        };
    }

    /// Is the next point held to something?
    pub fn snap_is_held(&self) -> bool {
        self.forced_snap.now.is_some()
    }

    /// Holds the next point to `to` (a journal played again).
    pub(crate) fn set_forced_snap(&mut self, to: Forced) {
        self.forced_snap.now = Some(to);
    }

    /// Writes what the point about to be placed is held to into the journal,
    /// so that a replay places it the same way.
    pub(super) fn record_forced_snap(&self) {
        if let (Some(to), true) = (self.forced_snap.now, self.active.is_some()) {
            drop(self.rec(|s| (!s.journal_quiet()).then_some(Step::HoldSnap { to })));
        }
    }

    /// It holds for one point.
    pub(super) fn free_snap(&mut self) {
        self.forced_snap.now = None;
    }

    /// Where the point goes when it is held; `None` when it is free.
    pub(crate) fn held_snap(&self, p: DVec2, tol: f64) -> Option<(DVec2, SnapTarget)> {
        let to = self.forced_snap.now?;
        let sketch = self.cx.active_sketch.and_then(|s| self.cx.doc.sketch(s))?;
        // Another element or a point close by gives the place along the line.
        let crossing = |line: &SketchEntity, own: Option<Ref>, q: DVec2| {
            let points = sketch.snap_targets().into_iter().map(|(_, at)| at);
            let points = points.filter(|at| on_carrier(line, *at).distance(*at) <= 1.0e-9);
            (sketch.elements.iter())
                .filter(|e| Some(Ref::curve(e.id)) != own)
                .flat_map(|e| geom2::carrier_intersections(line, &e.curve))
                .chain(points)
                .filter(|at| at.distance(q) <= tol)
                .min_by(|a, b| a.distance(q).total_cmp(&b.distance(q)))
                .unwrap_or(q)
        };
        let along = |a: DVec2, dir: DVec2| {
            let line = SketchEntity::Line { a, b: a + dir };
            let at = crossing(&line, None, on_carrier(&line, p));
            Some((at, SnapTarget::None))
        };
        match to {
            Forced::Nearest(kind) => nearest(sketch, kind, p),
            Forced::Toward(aim) => match self.aimed(sketch, aim, p)? {
                Aimed::Line(from, dir) => along(from, dir),
                Aimed::Point(at, on) => Some((at, on)),
            },
            Forced::On(r) => {
                let curve = curve_of(sketch, r)?;
                let at = crossing(&curve, Some(r), on_carrier(&curve, p));
                Some((at, SnapTarget::Curve(r)))
            }
            Forced::Along { from, dir } => along(DVec2::from_array(from), DVec2::from_array(dir)),
        }
    }
}

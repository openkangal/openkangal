// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sketch constraints onto solver equations, and the results back onto the
//! sketch (docs/design/solver.md §3, §8).
//!
//! Each element owns its unknowns: a line its two end points `(ax, ay, bx, by)`,
//! a circle its centre and radius `(cx, cy, r)`, an arc its centre, radius and
//! end points `(cx, cy, r, sx, sy, ex, ey)` (two equations keep both ends on
//! the circle), a point `(x, y)`. The counts differ, so the count tells the
//! kind; splines and ellipses are listed apart. An ellipse owns its centre,
//! the end of its first semi-axis and its second semi-axis `(cx, cy, mx,
//! my, b)`, an elliptic arc its end points after them (two equations keep
//! them on the ellipse; docs/design/sketch-ellipse.md). The sketch origin
//! and axes are fixed.
//! Every constraint becomes one or more equations tagged with its id, so
//! the solver's diagnosis comes back per constraint; per-element status comes
//! from which unknowns the solver found determined.
//!
//! This file holds what a solve returns and the tests of degenerate results;
//! `model` the unknowns, `equations`, `joints`, `rigid`, `offset`, `symmetry`
//! and `free_curve` the equations, `branch` the choice of solution and
//! measuring, `pattern` and `circle_side` a kept pattern and distances from
//! a circle's side, `spline_end` tangency at a spline's leg, `system` the whole sketch
//! as equations, `solve` the solver runs, `diagnosis` what a failed solve blames, `clash` the sets
//! that cannot hold together, `motions` what is still free.

pub mod angle_sector;
mod branch;
mod chain;
mod circle_side;
mod clash;
mod curve_cache;
mod diagnosis;
mod equations;
pub mod focus;
mod free_curve;
mod joints;
mod model;
mod motions;
mod offset;
mod others;
mod pattern;
mod pattern_path;
mod rigid;
mod solve;
mod spline_end;
mod symmetry;
mod system;

pub use branch::{measure, on_current_branch, sweep};
pub use chain::{is_chain, length_of, middle as chain_middle};
pub use circle_side::side_ends;
pub use clash::{clashes, Clash, Member};
#[doc(hidden)]
pub use curve_cache::BUILT;
pub use diagnosis::{constraint_kind_name, constraint_name, unsolved, Unsolved};
pub use joints::joint;
pub use motions::{free_motions, pushed, Motion, Way};
pub use others::others;
pub use solve::{measure_references, settle_holding, settle_keeping_radii, solve};

use crate::sketch::{ConstraintId, ElementId, Ref, SketchEntity};
#[cfg(test)]
use crate::sketch::{ConstraintKind, Geom, Measure, Part, Sketch};
#[cfg(test)]
use equations::side_of;
use equations::{equal, linear};
use glam::DVec2;
use kangal_solve::Status;
use model::Model;
use offset::p_mid;
#[cfg(test)]
use std::f64::consts::FRAC_PI_2;
use std::f64::consts::PI;

/// How far an element is defined (the sketch colours).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ElementStatus {
    /// Free to move (white).
    Under,
    /// Fully defined (green).
    Iso,
    /// Touched by a redundant constraint (purple).
    Over,
    /// Not changed (brown): the solve failed, so the element could not follow
    /// the constraints that tie it to the conflicting elements; it stays where
    /// it was.
    NotChanged,
    /// Touched by a conflicting constraint (red).
    Inconsistent,
}

/// The outcome of solving a sketch.
#[derive(Clone, Debug, PartialEq)]
pub struct Solved {
    /// Worst status over the sketch: `Iso` fully defined, `Under` free
    /// geometry left, `Over` redundant constraints, `Inconsistent` unsolvable.
    pub status: Status,
    pub dof: usize,
    pub elements: Vec<(ElementId, ElementStatus)>,
    pub redundant: Vec<ConstraintId>,
    pub conflicting: Vec<ConstraintId>,
}

impl Solved {
    pub fn element(&self, id: ElementId) -> Option<ElementStatus> {
        self.elements.iter().find(|e| e.0 == id).map(|e| e.1)
    }
}

/// Elements smaller than this (a line shorter, a circle with a radius not
/// larger; sketch units, mm) count as collapsed. It equals the tolerance with
/// which profiles are closed (`build::SKETCH_TOL`).
pub const DEGENERATE_TOL: f64 = 1e-6;

/// Has the element collapsed: a line to a point, a circle to nothing (or to a
/// negative radius)? NaN counts as collapsed.
pub fn is_degenerate(curve: &SketchEntity) -> bool {
    match *curve {
        SketchEntity::Line { a, b } => {
            let length = a.distance(b);
            length.is_nan() || length <= DEGENERATE_TOL
        }
        SketchEntity::Circle { radius, .. } => radius.is_nan() || radius <= DEGENERATE_TOL,
        // An arc collapses to a point, or closes up (its ends meet).
        SketchEntity::Arc { center, start, end } => {
            let (r, chord) = (start.distance(center), start.distance(end));
            r.is_nan() || chord.is_nan() || r <= DEGENERATE_TOL || chord <= DEGENERATE_TOL
        }
        SketchEntity::Point { p } => p.is_nan(),
        // A spline collapses when two neighbouring points meet (it no longer
        // interpolates).
        SketchEntity::Spline { .. } => curve.spline_curve().is_none(),
        // An ellipse collapses when a semi-axis does, an elliptic arc also
        // when its ends meet.
        SketchEntity::Ellipse {
            major, minor, arc, ..
        } => {
            major.length().is_nan()
                || major.length() <= DEGENERATE_TOL
                || minor.is_nan()
                || minor <= DEGENERATE_TOL
                || arc.is_some_and(|[s, e]| s.is_nan() || s.distance(e) <= DEGENERATE_TOL)
        }
    }
}

/// Tag of the equations an element brings itself (an arc's ends on its
/// circle). Constraint ids start at 1, so it is never a constraint's.
const OWN: u32 = 0;

/// Did the arc jump to its complement (or a rotated copy) instead of moving
/// continuously: its sweep changing by more than a half turn in one solve?
/// Such a solution meets the equations but is not what the user sees.
fn flipped(old: &SketchEntity, new: &SketchEntity) -> bool {
    match (old, new) {
        (
            SketchEntity::Arc {
                center: c0,
                start: s0,
                end: e0,
            },
            SketchEntity::Arc {
                center: c1,
                start: s1,
                end: e1,
            },
        ) => {
            let before = kangal_kernel::profile::arc_sweep(*c0, *s0, *e0);
            let after = kangal_kernel::profile::arc_sweep(*c1, *s1, *e1);
            (after - before).abs() > PI
        }
        (
            SketchEntity::Ellipse { arc: Some(_), .. },
            SketchEntity::Ellipse { arc: Some(_), .. },
        ) => match (old.ellipse_range(), new.ellipse_range()) {
            (Some((_, a0, a1)), Some((_, b0, b1))) => ((b1 - b0) - (a1 - a0)).abs() > PI,
            _ => false,
        },
        _ => false,
    }
}

/// Is an offset copy turned inside out against its source? A line copy runs
/// backwards when the distance grows past the point where its neighbours'
/// copies cross; an arc copy has its ends on the far side of the centre when
/// its source's radius is smaller than the distance (it would have a negative
/// radius). Either makes the outline cross itself, so the offset cannot be
/// built there.
fn inverted(source: &SketchEntity, copy: &SketchEntity) -> bool {
    match (source, copy) {
        (SketchEntity::Line { a: a0, b: b0 }, SketchEntity::Line { a: a1, b: b1 }) => {
            (*b0 - *a0).dot(*b1 - *a1) < 0.0
        }
        (
            SketchEntity::Arc {
                center: c0,
                start: s0,
                end: e0,
            },
            SketchEntity::Arc {
                center: c1,
                start: s1,
                end: e1,
            },
        ) => (*s0 - *c0).dot(*s1 - *c1) < 0.0 || (*e0 - *c0).dot(*e1 - *c1) < 0.0,
        _ => false,
    }
}

/// A point the user drags while solving: the solver pulls it towards `to`
/// as far as the constraints allow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drag {
    pub point: Ref,
    pub to: DVec2,
}

#[cfg(test)]
mod tests;

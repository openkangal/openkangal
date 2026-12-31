// SPDX-License-Identifier: AGPL-3.0-or-later
//! Names of constraints, and what an unsolved sketch blames.

use super::{solve, ElementStatus};
use crate::sketch::{
    ConstraintId, ConstraintKind, ElementId, Geom, Part, Ref, Sketch, SketchEntity,
};
use kangal_solve::Status;

/// The English kind word of a constraint (`Radius`, `Coincidence`), as the tree
/// names constraints; with the id it is the constraint's name
/// ([`constraint_name`]). Names are identifiers, not translated. A distance of
/// any kind is an `Offset`, horizontal and vertical are `Parallelism` (to the
/// sketch's H or V), a fix is `Fixed`. Equality has no kind of its own there and keeps its
/// word.
pub fn constraint_kind_name(kind: &ConstraintKind) -> &'static str {
    use ConstraintKind::*;
    match kind {
        Coincident { .. } => "Coincidence",
        Horizontal { .. } | Vertical { .. } | Parallel { .. } => "Parallelism",
        Perpendicular { .. } => "Perpendicularity",
        Tangent { .. } => "Tangency",
        Concentric { .. } => "Concentricity",
        Equal { .. } => "Equality",
        Midpoint { .. } => "Midpoint",
        Symmetric { .. } => "Symmetry",
        Equidistant { .. } => "Equidistance",
        Focus { .. } => "Focus",
        SameCurvature { .. } => "CurvatureContinuity",
        Fix { .. } => "Fixed",
        Distance { .. } | DirectedDistance { .. } | Offset { .. } => "Offset",
        Length { .. } => "Length",
        Angle { .. } => "Angle",
        Radius { .. } => "Radius",
        Diameter { .. } => "Diameter",
        // The constraint types for an ellipse's semi-axes.
        SemiMajor { .. } => "MajorRadius",
        SemiMinor { .. } => "MinorRadius",
        FixTogether { .. } => "FixTogether",
        Pattern { .. } => "Pattern",
        // The angle on one arc.
        ArcAngle { .. } => "Angle",
        ChainLength { .. } => "ChainLength",
    }
}

/// `Radius.3`: kind and id, the way constraints are named in the tree
/// (MCP, update errors).
pub fn constraint_name(kind: &ConstraintKind, id: ConstraintId) -> String {
    format!("{}.{}", constraint_kind_name(kind), id.0)
}

/// Why a sketch cannot be solved as it stands, outside the Sketcher (the
/// update, features.md §14 "An unsolved sketch"): `None` when its constraints
/// hold and none repeats another; else the conflicting constraints
/// (inconsistent) or the redundant ones (over-constrained), and the elements
/// the solve blames, as the Sketcher colours them red or purple. The usual way fails
/// the update of an over-constrained sketch as of an inconsistent one when a
/// dimension repeats other constraints (two equal lengths on one line fail it);
/// see [`repeated_dimensions`] for which repeats count. Redundant geometric
/// constraints alone do not fail it: a point both fixed and coincident with the
/// origin updates, the repeated constraint shown not OK. The Sketcher still
/// colours every redundant constraint purple (`solve`). `sketch` is not
/// changed.
pub fn unsolved(sketch: &Sketch) -> Option<Unsolved> {
    if sketch.constraints.is_empty() {
        return None;
    }
    let mut copy = sketch.clone();
    let solved = solve(&mut copy, &[]);
    let (constraints, blamed) = match solved.status {
        Status::Inconsistent => (solved.conflicting.clone(), ElementStatus::Inconsistent),
        Status::Over => {
            let repeated = repeated_dimensions(sketch);
            if repeated.is_empty() {
                return None;
            }
            (repeated, ElementStatus::Over)
        }
        _ => return None,
    };
    Some(Unsolved {
        constraints,
        elements: solved
            .elements
            .iter()
            .filter(|e| e.1 == blamed)
            .map(|e| e.0)
            .collect(),
        over: solved.status == Status::Over,
    })
}

/// The dimensions of an over-constrained sketch that fail its update. They are
/// judged by the constraints written rather than by the numbers:
/// - An angle repeats others only when explicit direction constraints
///   already tie its two lines: horizontal, vertical, parallel,
///   perpendicular, a line on a line or an axis, a fixed line, another
///   angle. Horizontal and vertical lines with an angle between them fail;
///   a line held horizontal by its two points (from the origin, its end on
///   the H axis) with the same angle updates.
/// - A distance between two lines counts as one equation: the
///   parallelism it brings does not repeat a parallelism the
///   lines already have. Two vertical lines with a distance between them
///   update.
/// - Any other dimension repeats others when the solve finds it
///   redundant with the parallelism of line distances left out.
fn repeated_dimensions(sketch: &Sketch) -> Vec<ConstraintId> {
    let is_angle = |k: &ConstraintKind| matches!(k, ConstraintKind::Angle { .. });
    // Line distances as distances from the second line's start.
    let mut copy = sketch.clone();
    for c in &mut copy.constraints {
        if let ConstraintKind::Distance { a, b, .. } = &mut c.kind {
            let line = |s: &Sketch, r: &Ref| {
                r.part == Part::Curve
                    && match r.geom {
                        Geom::Element(id) => matches!(
                            s.element(id).map(|e| &e.curve),
                            Some(SketchEntity::Line { .. })
                        ),
                        _ => false,
                    }
            };
            let a_line = line(sketch, a) || (matches!(a.geom, Geom::HAxis | Geom::VAxis));
            if a_line && line(sketch, b) {
                b.part = Part::Start;
            }
        }
    }
    let solved = solve(&mut copy, &[]);
    let mut out: Vec<ConstraintId> = if solved.status == Status::Over {
        solved
            .redundant
            .iter()
            .copied()
            .filter(|c| {
                sketch
                    .constraint(*c)
                    .is_some_and(|k| k.kind.value().is_some() && !is_angle(&k.kind))
            })
            .collect()
    } else {
        Vec::new()
    };
    let mut ties = DirectionTies::of(sketch);
    for c in sketch.constraints.iter().filter(|c| c.drives()) {
        if let ConstraintKind::Angle { a, b, .. } = &c.kind {
            if let Some((x, y)) = ties.key(sketch, a).zip(ties.key(sketch, b)) {
                if !ties.join(x, y) {
                    out.push(c.id);
                }
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

/// The lines whose directions explicit constraints tie together: by
/// element, with the ground (the axes, and what horizontal, vertical or a
/// fix holds) as one more member. Horizontal, vertical, a fix, parallel,
/// perpendicular and a line on a line tie; angles are left to the caller.
/// A repeated constraint is judged by these ties, not by the numbers.
pub(super) struct DirectionTies {
    parent: std::collections::HashMap<u32, u32>,
}

impl DirectionTies {
    pub(super) fn of(sketch: &Sketch) -> DirectionTies {
        let mut ties = DirectionTies {
            parent: std::collections::HashMap::new(),
        };
        for c in sketch.constraints.iter().filter(|c| c.drives()) {
            use ConstraintKind::*;
            let k = |r: &Ref| DirectionTies::key_of(sketch, r);
            let tie = match &c.kind {
                Horizontal { line } | Vertical { line } => k(line).map(|l| (l, 0)),
                Fix { geom, .. } => k(geom).map(|l| (l, 0)),
                Parallel { a, b, .. } | Perpendicular { a, b, .. } | Coincident { a, b } => {
                    k(a).zip(k(b))
                }
                _ => None,
            };
            if let Some((x, y)) = tie {
                ties.join(x, y);
            }
        }
        ties
    }

    /// The member a reference stands for: a whole line or an axis.
    pub(super) fn key_of(sketch: &Sketch, r: &Ref) -> Option<u32> {
        if !matches!(r.part, Part::Curve | Part::FarSide) {
            return None;
        }
        match r.geom {
            Geom::HAxis | Geom::VAxis => Some(0),
            Geom::Element(id) => matches!(
                sketch.element(id).map(|e| &e.curve),
                Some(SketchEntity::Line { .. })
            )
            .then_some(id.0 + 1),
            _ => None,
        }
    }

    fn key(&self, sketch: &Sketch, r: &Ref) -> Option<u32> {
        DirectionTies::key_of(sketch, r)
    }

    fn find(&mut self, x: u32) -> u32 {
        let up = *self.parent.get(&x).unwrap_or(&x);
        if up == x {
            return x;
        }
        let root = self.find(up);
        self.parent.insert(x, root);
        root
    }

    /// Ties `x` and `y`; false when they were tied already.
    fn join(&mut self, x: u32, y: u32) -> bool {
        let (rx, ry) = (self.find(x), self.find(y));
        self.parent.insert(rx, ry);
        rx != ry
    }

    /// Are the two references lines whose directions are tied?
    pub(super) fn tied(&mut self, sketch: &Sketch, a: &Ref, b: &Ref) -> bool {
        match self.key(sketch, a).zip(self.key(sketch, b)) {
            Some((x, y)) => self.find(x) == self.find(y),
            None => false,
        }
    }
}

/// What [`unsolved`] blames.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Unsolved {
    /// The conflicting constraints (the red ones), or the redundant
    /// ones (purple) when `over`, by id.
    pub constraints: Vec<ConstraintId>,
    /// The elements red (purple when `over`) in the Sketcher.
    pub elements: Vec<ElementId>,
    /// Over-constrained (every constraint can be met, some repeat others)
    /// rather than inconsistent.
    pub over: bool,
}

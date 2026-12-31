// SPDX-License-Identifier: AGPL-3.0-or-later
//! Repair All of Sketch Analysis: what has one obvious repair, all at once
//! (docs/design/sketch-options.md). Ends that look joined are joined,
//! collapsed elements and exact duplicates go; everything else needs a
//! decision and stays in the list.

use crate::constrain;
use crate::sketch::{ElementId, Sketch, SketchEntity};
use crate::sketch_analysis::{analyse, close, Problem, ProblemKind};
use glam::DVec2;

const SAME: f64 = 1.0e-6;

/// Do two elements lie exactly on each other?
fn duplicates(sketch: &Sketch, a: ElementId, b: ElementId) -> bool {
    let near = |p: DVec2, q: DVec2| p.distance(q) <= SAME;
    let (Some(a), Some(b)) = (sketch.element(a), sketch.element(b)) else {
        return false;
    };
    match (&a.curve, &b.curve) {
        (SketchEntity::Line { a, b }, SketchEntity::Line { a: c, b: d }) => {
            near(*a, *c) && near(*b, *d) || near(*a, *d) && near(*b, *c)
        }
        (
            SketchEntity::Circle { center, radius },
            SketchEntity::Circle {
                center: c,
                radius: r,
            },
        ) => near(*center, *c) && (radius - r).abs() <= SAME,
        (
            SketchEntity::Arc { center, start, end },
            SketchEntity::Arc {
                center: c,
                start: s,
                end: e,
            },
        ) => near(*center, *c) && near(*start, *s) && near(*end, *e),
        _ => false,
    }
}

/// The sketch with one problem repaired; `None` when its repair is not
/// obvious or does not hold.
fn repaired(sketch: &Sketch, problem: &Problem) -> Option<Sketch> {
    let mut out = sketch.clone();
    match problem.kind {
        ProblemKind::Degenerate => {
            for id in &problem.elements {
                out.remove(*id);
            }
        }
        ProblemKind::Overlap => {
            let [first, last] = problem.elements[..] else {
                return None;
            };
            if !duplicates(sketch, first, last) {
                return None;
            }
            out.remove(last);
        }
        ProblemKind::NearGap => {
            if !close(&mut out, problem) || !constrain::solve(&mut out, &[]).conflicting.is_empty()
            {
                return None;
            }
        }
        _ => return None,
    }
    Some(out)
}

/// The sketch with everything repaired that has one obvious repair; `None`
/// when there is nothing of the kind.
pub(super) fn repair_all(sketch: &Sketch) -> Option<Sketch> {
    let mut out: Option<Sketch> = None;
    // One repair can change the list, so it is made again after each; each
    // takes an element or a gap away, which bounds their number.
    for _ in 0..4 * sketch.elements.len() {
        let now = out.as_ref().unwrap_or(sketch);
        match analyse(now)
            .problems
            .iter()
            .find_map(|problem| repaired(now, problem))
        {
            Some(next) => out = Some(next),
            None => break,
        }
    }
    out
}

/// Would [`repair_all`] have something to try?
pub(super) fn has_obvious(problems: &[Problem]) -> bool {
    problems.iter().any(|p| {
        matches!(
            p.kind,
            ProblemKind::Degenerate | ProblemKind::NearGap | ProblemKind::Overlap
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::FeatureId;
    use crate::sketch::Support;

    #[test]
    fn a_plate_with_a_gap_a_duplicate_and_a_dot_becomes_one_profile() {
        let mut s = Sketch::new(Support::Plane(FeatureId(1)));
        let v = DVec2::new;
        let corners = [v(0.0, 0.0), v(30.0, 0.0), v(30.0, 20.0), v(0.0, 20.0)];
        for k in 0..4 {
            let mut b = corners[(k + 1) % 4];
            if k == 1 {
                // The third side starts a hair beside.
                b.x -= 0.004;
            }
            s.add(SketchEntity::Line { a: corners[k], b });
        }
        s.add(SketchEntity::Line {
            a: corners[1],
            b: corners[0],
        });
        s.add(SketchEntity::Line {
            a: v(5.0, 5.0),
            b: v(5.0, 5.0),
        });
        let fixed = repair_all(&s).expect("something to repair");
        assert_eq!(fixed.elements.len(), 4);
        let after = analyse(&fixed);
        assert!(after.problems.is_empty(), "{:?}", after.problems);
        assert_eq!(after.closed_profiles(), 1);
        assert!(repair_all(&fixed).is_none());
    }
}

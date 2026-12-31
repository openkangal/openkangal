// SPDX-License-Identifier: AGPL-3.0-or-later
//! Centered Parallelogram (predefined profiles): click two
//! crossing lines, then a corner. The parallelogram is centred on the lines'
//! crossing with its sides parallel to them; the corner sets the two side
//! lengths.
//!
//! What keeps the shape: the four sides closed by coincidences, the first
//! two sides parallel to the clicked lines, and two construction diagonals
//! whose middles are a construction point on both lines. So the
//! parallelogram follows the lines when they move, and two freedoms stay,
//! its two side lengths. A click on anything but a line does nothing; two
//! parallel lines are not taken.
use super::modify::element_at;
use crate::command::{Command, Cx, Flow, Request};
use crate::constrain::on_current_branch;
use crate::sketch::{ConstraintKind, ElementId, ElementRole, Ref, Sketch, SketchEntity};
use glam::DVec2;

/// The crossing of the lines `l1`, `l2` and their unit directions; `None`
/// when they are parallel.
fn crossing(l1: (DVec2, DVec2), l2: (DVec2, DVec2)) -> Option<(DVec2, DVec2, DVec2)> {
    let (d1, d2) = (
        (l1.1 - l1.0).try_normalize()?,
        (l2.1 - l2.0).try_normalize()?,
    );
    let cross = d1.perp_dot(d2);
    if cross.abs() <= 1.0e-6 {
        return None;
    }
    let t = (l2.0 - l1.0).perp_dot(d2) / cross;
    Some((l1.0 + d1 * t, d1, d2))
}

/// The corners of the parallelogram centred on the crossing of `l1`, `l2`
/// with a corner at `p`, in order: `p`, then along `l1`, then along `l2`.
/// `None` when the lines are parallel or `p` lies on one of them.
pub fn corners(l1: (DVec2, DVec2), l2: (DVec2, DVec2), p: DVec2) -> Option<[DVec2; 4]> {
    let (o, d1, d2) = crossing(l1, l2)?;
    // p = o + a d1 + b d2.
    let w = p - o;
    let det = d1.perp_dot(d2);
    let (a, b) = (w.perp_dot(d2) / det, d1.perp_dot(w) / det);
    let size = w.length().max(1.0);
    if a.abs() <= 1.0e-9 * size || b.abs() <= 1.0e-9 * size {
        return None;
    }
    let (u, v) = (d1 * a, d2 * b);
    Some([o + u + v, o - u + v, o - u - v, o + u - v])
}

fn line_of(sketch: &Sketch, id: ElementId) -> Option<(DVec2, DVec2)> {
    match sketch.element(id)?.curve {
        SketchEntity::Line { a, b } => Some((a, b)),
        _ => None,
    }
}

#[derive(Default)]
pub struct CenteredParallelogram {
    lines: Vec<ElementId>,
    cursor: DVec2,
    /// The lines last seen (for the rubber band while the corner is moved).
    seen: Option<((DVec2, DVec2), (DVec2, DVec2))>,
}

impl CenteredParallelogram {
    /// Makes the parallelogram with a corner at `p` in `s`, with the
    /// constraints that keep it; `None` when the corner makes none.
    pub fn make(
        s: &mut Sketch,
        l1: ElementId,
        l2: ElementId,
        p: DVec2,
        role: ElementRole,
    ) -> Option<()> {
        let c = corners(line_of(s, l1)?, line_of(s, l2)?, p)?;
        let (o, _, _) = crossing(line_of(s, l1)?, line_of(s, l2)?)?;
        let sides: Vec<ElementId> = (0..4)
            .map(|i| {
                let id = s.add(SketchEntity::Line {
                    a: c[i],
                    b: c[(i + 1) % 4],
                });
                s.set_role(id, role);
                id
            })
            .collect();
        let helper = |s: &mut Sketch, curve: SketchEntity| {
            let id = s.add(curve);
            s.set_role(id, ElementRole::Construction);
            id
        };
        let d1 = helper(s, SketchEntity::Line { a: c[0], b: c[2] });
        let d2 = helper(s, SketchEntity::Line { a: c[1], b: c[3] });
        let centre = helper(s, SketchEntity::Point { p: o });
        use ConstraintKind::*;
        let mut kinds = Vec::new();
        for i in 0..4 {
            kinds.push(Coincident {
                a: Ref::end(sides[i]),
                b: Ref::start(sides[(i + 1) % 4]),
            });
        }
        for (d, (i, j)) in [(d1, (0, 2)), (d2, (1, 3))] {
            kinds.push(Coincident {
                a: Ref::start(d),
                b: Ref::start(sides[i]),
            });
            kinds.push(Coincident {
                a: Ref::end(d),
                b: Ref::start(sides[j]),
            });
            kinds.push(Midpoint {
                point: Ref::start(centre),
                line: Ref::curve(d),
            });
        }
        for l in [l1, l2] {
            kinds.push(Coincident {
                a: Ref::start(centre),
                b: Ref::curve(l),
            });
        }
        kinds.push(Parallel {
            a: Ref::curve(l1),
            b: Ref::curve(sides[0]),
            reversed: false,
        });
        kinds.push(Parallel {
            a: Ref::curve(l2),
            b: Ref::curve(sides[1]),
            reversed: false,
        });
        for kind in kinds {
            let kind = on_current_branch(s, kind);
            s.constrain(kind);
        }
        Some(())
    }
}

impl Command for CenteredParallelogram {
    fn id(&self) -> &'static str {
        "parallelogram_centered"
    }

    fn prompt(&self) -> &'static str {
        match self.lines.len() {
            0 => "prompt_cpar_first",
            1 => "prompt_cpar_second",
            _ => "prompt_cpar_corner",
        }
    }

    fn request(&self) -> Request {
        Request {
            point: true,
            ..Default::default()
        }
    }

    fn hover(&mut self, p: DVec2) {
        self.cursor = p;
    }

    fn rubber(&self) -> Vec<SketchEntity> {
        let Some((l1, l2)) = self.seen.filter(|_| self.lines.len() == 2) else {
            return Vec::new();
        };
        corners(l1, l2, self.cursor).map_or_else(Vec::new, |c| {
            (0..4)
                .map(|i| SketchEntity::Line {
                    a: c[i],
                    b: c[(i + 1) % 4],
                })
                .collect()
        })
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        self.cursor = p;
        let Some(sketch_id) = cx.active_sketch else {
            return Flow::Finish;
        };
        if self.lines.len() < 2 {
            let Some(id) = element_at(cx, p) else {
                return Flow::Continue;
            };
            let Some(sketch) = cx.doc.sketch(sketch_id) else {
                return Flow::Finish;
            };
            let Some(line) = line_of(sketch, id) else {
                return Flow::Continue;
            };
            if let Some(&first) = self.lines.first() {
                let Some(l1) = line_of(sketch, first) else {
                    self.lines.clear();
                    return Flow::Continue;
                };
                if first == id || crossing(l1, line).is_none() {
                    return Flow::Continue;
                }
                self.seen = Some((l1, line));
            }
            self.lines.push(id);
            return Flow::Continue;
        }
        let (l1, l2) = (self.lines[0], self.lines[1]);
        let fits = cx
            .doc
            .sketch(sketch_id)
            .and_then(|s| corners(line_of(s, l1)?, line_of(s, l2)?, p))
            .is_some();
        if !fits {
            return Flow::Continue;
        }
        let role = match cx.element_mode {
            ElementRole::Axis => ElementRole::Standard,
            role => role,
        };
        cx.doc.checkpoint();
        if let Some(s) = cx.doc.sketch_mut(sketch_id) {
            CenteredParallelogram::make(s, l1, l2, p, role);
        }
        cx.selection.clear();
        Flow::Finish
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_corners_are_centred_on_the_crossing() {
        // The x axis and a line at 60 degrees through (10, 0).
        let l1 = (DVec2::new(0.0, 0.0), DVec2::new(20.0, 0.0));
        let l2 = (DVec2::new(10.0, 0.0), DVec2::new(15.0, 75f64.sqrt()));
        let p = DVec2::new(25.0, 5.0);
        let c = corners(l1, l2, p).unwrap();
        assert_eq!(c[0], p);
        // Opposite corners are mirrored through the crossing.
        assert!((c[0] + c[2] - DVec2::new(20.0, 0.0)).length() < 1e-9);
        assert!((c[1] + c[3] - DVec2::new(20.0, 0.0)).length() < 1e-9);
        // The first side runs along the first line, the second along the
        // second.
        assert!((c[1] - c[0]).perp_dot(l1.1 - l1.0).abs() < 1e-9);
        assert!((c[2] - c[1]).perp_dot(l2.1 - l2.0).abs() < 1e-9);
        assert!(corners(l1, l2, DVec2::new(3.0, 0.0)).is_none(), "on a line");
        assert!(corners(l1, (DVec2::Y, DVec2::new(1.0, 1.0)), p).is_none());
    }
}

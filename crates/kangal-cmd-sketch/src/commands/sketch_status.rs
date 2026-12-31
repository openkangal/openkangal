// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sketch Solving Status (Tools > 2D Analysis): a report on the sketch being
//! edited, the ways out of its clashes (`ways_out`) and what is still free in
//! it (`free`).

mod free;
mod ways_out;

use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::constrain::{self, Solved};
use crate::doc::FeatureId;
use crate::sketch::{Sketch, SketchEntity};
use free::Free;
use glam::DVec2;
use kangal_kernel::profile::Curve2;
use kangal_solve::Status;
use ways_out::WaysOut;

/// What the dialog reports: a snapshot taken when the command starts.
#[derive(Clone, Debug, PartialEq)]
pub struct Summary {
    pub status: Status,
    pub dof: usize,
    pub redundant: usize,
    pub conflicting: usize,
    /// Closed profiles formed by the standard (non construction) elements.
    pub closed_profiles: usize,
    /// Ends of standard lines that no other standard line end touches.
    pub open_ends: usize,
}

/// Analyses a sketch (a solved copy is used; `sketch` is not changed).
pub fn summarize(sketch: &Sketch) -> Summary {
    let mut solved_copy = sketch.clone();
    let solved = constrain::solve(&mut solved_copy, &[]);
    summary_of(&solved_copy, &solved)
}

/// Like `summarize` for a sketch that has been solved already.
pub fn summary_of(sketch: &Sketch, solved: &Solved) -> Summary {
    let analysis = crate::sketch_analysis::analyse(sketch);
    Summary {
        status: solved.status,
        dof: solved.dof,
        redundant: solved.redundant.len(),
        conflicting: solved.conflicting.len(),
        // The same numbers Sketch Analysis lists: closed profiles are the
        // loops Pad builds, open ends are the ends nothing touches.
        closed_profiles: analysis.closed_profiles(),
        open_ends: analysis.open_ends,
    }
}

/// The number of free ends: end points of lines and arcs that no other such
/// end lies within `tol` of. A point shared by two or more line ends (a corner, or a
/// junction of three) is not an open end; a circle has no ends; a line
/// shorter than `tol` is ignored, as `find_loops` does. A line end that only
/// touches the middle of another line is still open (the chain is not
/// closed there).
pub fn open_ends(curves: &[Curve2], tol: f64) -> usize {
    let ends: Vec<DVec2> = curves
        .iter()
        .filter_map(|c| match *c {
            Curve2::Line { a, b } if a.distance(b) > tol => Some([a, b]),
            Curve2::Arc { start, end, .. } if start.distance(end) > tol => Some([start, end]),
            _ => None,
        })
        .flatten()
        .collect();
    ends.iter()
        .enumerate()
        .filter(|(i, p)| {
            !ends
                .iter()
                .enumerate()
                .any(|(j, q)| *i != j && p.distance(*q) <= tol)
        })
        .count()
}

fn status_text(status: Status) -> &'static str {
    match status {
        Status::Under => "status_under",
        Status::Iso => "status_iso",
        Status::Over => "status_over",
        Status::Inconsistent => "status_inconsistent",
    }
}

/// The command: takes its snapshot in `begin`, and again when the sketch
/// changes.
#[derive(Default)]
pub struct SketchStatus {
    sketch: Option<FeatureId>,
    /// The sketch the report is about.
    seen: Option<Sketch>,
    summary: Option<Summary>,
    clashes: WaysOut,
    free: Free,
}

impl SketchStatus {
    fn look(&mut self, sketch: &Sketch) {
        let mut copy = sketch.clone();
        let solved = constrain::solve(&mut copy, &[]);
        self.summary = Some(summary_of(&copy, &solved));
        self.clashes = WaysOut::of(sketch, solved.status);
        self.free = Free::of(&copy, solved.status);
        self.seen = Some(sketch.clone());
    }
}

impl Command for SketchStatus {
    fn id(&self) -> &'static str {
        "sketch_status"
    }

    fn prompt(&self) -> &'static str {
        "prompt_sketch_status"
    }

    fn request(&self) -> Request {
        Request {
            dialog: true,
            ..Default::default()
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let id = cx.active_sketch.ok_or("err_no_sketch")?;
        self.look(cx.doc.sketch(id).ok_or("err_no_sketch")?);
        self.sketch = Some(id);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        if let Some(now) = self.sketch.and_then(|id| cx.doc.sketch(id)) {
            if self.seen.as_ref() != Some(now) {
                self.look(now);
            }
        }
    }

    fn fields(&self) -> Vec<Field> {
        let Some(s) = &self.summary else {
            return Vec::new();
        };
        let count = |key, n| Field {
            key,
            value: FieldValue::Count(n),
        };
        let mut out = vec![
            Field {
                key: "f_status",
                value: FieldValue::Info(status_text(s.status)),
            },
            count("f_dof", s.dof),
            count("f_redundant", s.redundant),
            count("f_conflicting", s.conflicting),
            count("f_closed_profiles", s.closed_profiles),
            count("f_open_ends", s.open_ends),
        ];
        out.extend(self.clashes.fields());
        out.extend(self.free.fields());
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            ways_out::LIST => self.clashes.rows(),
            free::LIST => self.free.rows(),
            _ => Vec::new(),
        }
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        match (key, self.sketch) {
            (ways_out::LIST, Some(id)) => self.clashes.choose(cx, id, row),
            (free::LIST, Some(id)) => self.free.choose(cx, id, row),
            _ => {}
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let (free::PLACE, FieldValue::Slider { value, .. }) = (key, value) {
            if value.is_finite() {
                self.free.put(value);
            }
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        let id = self.sketch.ok_or("err_no_sketch")?;
        match key {
            free::PLAY => self.free.play(true),
            free::PAUSE => self.free.play(false),
            free::HOLD => self.free.hold(cx, id)?,
            key if ways_out::WAYS.contains(&key) => self.clashes.take(cx, id, key)?,
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn play(&self, seconds: f64) -> Option<(&'static str, FieldValue)> {
        self.free.next(seconds)
    }

    /// The sketch as the chosen motion has it.
    fn rubber(&self) -> Vec<SketchEntity> {
        self.free.rubber()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constrain::on_current_branch;
    use crate::doc::FeatureId;
    use crate::sketch::{ConstraintKind, ElementId, ElementRole, Ref, SketchEntity, Support};

    fn sketch() -> Sketch {
        Sketch::new(Support::Plane(FeatureId(1)))
    }

    fn line(s: &mut Sketch, a: (f64, f64), b: (f64, f64)) -> ElementId {
        s.add(SketchEntity::Line {
            a: DVec2::new(a.0, a.1),
            b: DVec2::new(b.0, b.1),
        })
    }

    fn add(s: &mut Sketch, kind: ConstraintKind) {
        let kind = on_current_branch(s, kind);
        s.constrain(kind);
    }

    /// Four lines around (0,0)-(40,20), closed by coincidences.
    fn rectangle(s: &mut Sketch) -> [ElementId; 4] {
        let l = [
            line(s, (0.0, 0.0), (40.0, 0.0)),
            line(s, (40.0, 0.0), (40.0, 20.0)),
            line(s, (40.0, 20.0), (0.0, 20.0)),
            line(s, (0.0, 20.0), (0.0, 0.0)),
        ];
        for i in 0..4 {
            add(
                s,
                ConstraintKind::Coincident {
                    a: Ref::end(l[i]),
                    b: Ref::start(l[(i + 1) % 4]),
                },
            );
        }
        for (i, id) in l.iter().enumerate() {
            let line = Ref::curve(*id);
            add(
                s,
                if i % 2 == 0 {
                    ConstraintKind::Horizontal { line }
                } else {
                    ConstraintKind::Vertical { line }
                },
            );
        }
        l
    }

    #[test]
    fn a_free_rectangle_is_under_constrained_with_one_closed_profile() {
        let mut s = sketch();
        rectangle(&mut s);
        let sum = summarize(&s);
        assert_eq!(sum.status, Status::Under);
        assert_eq!(sum.dof, 4);
        assert_eq!((sum.redundant, sum.conflicting), (0, 0));
        assert_eq!((sum.closed_profiles, sum.open_ends), (1, 0));
    }

    #[test]
    fn a_dimensioned_rectangle_at_the_origin_is_iso() {
        let mut s = sketch();
        let l = rectangle(&mut s);
        add(
            &mut s,
            ConstraintKind::Coincident {
                a: Ref::start(l[0]),
                b: Ref::ORIGIN,
            },
        );
        for (i, value) in [(0, 40.0), (1, 20.0)] {
            add(
                &mut s,
                ConstraintKind::Length {
                    line: Ref::curve(l[i]),
                    value,
                },
            );
        }
        let sum = summarize(&s);
        assert_eq!(sum.status, Status::Iso);
        assert_eq!(sum.dof, 0);
        assert_eq!((sum.closed_profiles, sum.open_ends), (1, 0));
    }

    #[test]
    fn a_redundant_and_a_conflicting_constraint_are_counted() {
        let mut s = sketch();
        let l = rectangle(&mut s);
        add(
            &mut s,
            ConstraintKind::Parallel {
                a: Ref::curve(l[0]),
                b: Ref::curve(l[2]),
                reversed: false,
            },
        );
        let sum = summarize(&s);
        assert_eq!(sum.status, Status::Over);
        assert_eq!((sum.redundant, sum.conflicting), (1, 0));

        let mut s = sketch();
        let a = line(&mut s, (0.0, 0.0), (10.0, 0.0));
        for value in [40.0, 50.0] {
            add(
                &mut s,
                ConstraintKind::Length {
                    line: Ref::curve(a),
                    value,
                },
            );
        }
        let sum = summarize(&s);
        assert_eq!(sum.status, Status::Inconsistent);
        assert_eq!((sum.redundant, sum.conflicting), (0, 2));
    }

    #[test]
    fn an_open_chain_has_two_open_ends_and_no_closed_profile() {
        let mut s = sketch();
        line(&mut s, (0.0, 0.0), (10.0, 0.0));
        line(&mut s, (10.0, 0.0), (10.0, 10.0));
        line(&mut s, (10.0, 10.0), (0.0, 12.0));
        let sum = summarize(&s);
        assert_eq!((sum.closed_profiles, sum.open_ends), (0, 2));
    }

    #[test]
    fn two_closed_profiles_are_counted_and_construction_is_ignored() {
        let mut s = sketch();
        rectangle(&mut s);
        // A circle and a stray construction line do not add open ends.
        s.add(SketchEntity::Circle {
            center: DVec2::new(10.0, 10.0),
            radius: 3.0,
        });
        let c = line(&mut s, (-5.0, -5.0), (-9.0, -5.0));
        s.set_role(c, ElementRole::Construction);
        let sum = summarize(&s);
        assert_eq!((sum.closed_profiles, sum.open_ends), (2, 0));

        // A second rectangle drawn apart (no constraints) is a profile too.
        for (a, b) in [
            ((100.0, 0.0), (110.0, 0.0)),
            ((110.0, 0.0), (110.0, 5.0)),
            ((110.0, 5.0), (100.0, 5.0)),
            ((100.0, 5.0), (100.0, 0.0)),
        ] {
            line(&mut s, a, b);
        }
        let sum = summarize(&s);
        assert_eq!((sum.closed_profiles, sum.open_ends), (3, 0));
    }

    #[test]
    fn ends_are_open_unless_another_end_touches_them() {
        let l = |a: (f64, f64), b: (f64, f64)| Curve2::Line {
            a: DVec2::new(a.0, a.1),
            b: DVec2::new(b.0, b.1),
        };
        let tol = 1e-6;
        // Joined within the tolerance: no open ends; just outside: two.
        let near = [l((0.0, 0.0), (1.0, 0.0)), l((1.0 + 5e-7, 0.0), (2.0, 1.0))];
        assert_eq!(open_ends(&near, tol), 2, "only the two outer ends");
        let apart = [l((0.0, 0.0), (1.0, 0.0)), l((1.0 + 1e-3, 0.0), (2.0, 1.0))];
        assert_eq!(open_ends(&apart, tol), 4);
        // A junction of three lines: three open ends, the junction is none.
        let star = [
            l((0.0, 0.0), (1.0, 0.0)),
            l((0.0, 0.0), (0.0, 1.0)),
            l((0.0, 0.0), (-1.0, -1.0)),
        ];
        assert_eq!(open_ends(&star, tol), 3);
        // Circles have none; a collapsed line is ignored.
        let other = [
            Curve2::Circle {
                center: DVec2::ZERO,
                radius: 1.0,
            },
            l((5.0, 5.0), (5.0, 5.0)),
        ];
        assert_eq!(open_ends(&other, tol), 0);
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! Worst Case study (docs/design/worst-case.md): the largest value of several
//! cases at every node, and which case it is.

mod window;

pub(super) use window::WINDOW;

use crate::analysis::{
    FieldForm, FieldValues, FormCell, FormValues, Values, Weight, RULES_MOVED, RULES_PULL,
    RULES_PUSH, RULES_STRESS, SOLUTION, WORST, WORST_MOVED, WORST_PULL, WORST_PUSH, WORST_STRESS,
};
use crate::analysis_fields::{Fields, Step};
use crate::analysis_stress::{principal, von_mises};
use crate::engines::{Computed, Fed, Job, Outcome, Parts};
use glam::DVec3;
use kangal_analysis::AnalysisError;

/// A value, where it is largest and the case it is from, for every node.
struct Largest {
    value: Vec<f64>,
    /// Counted from 1; 0: nothing there in any case.
    from: Vec<u32>,
}

impl Largest {
    fn new(nodes: usize) -> Largest {
        Largest {
            value: vec![0.0; nodes],
            from: vec![0; nodes],
        }
    }

    /// Takes in what case `case` has at `node`; the first among equals stays.
    fn take(&mut self, node: usize, case: u32, value: f64) {
        if value > self.value[node] {
            self.value[node] = value;
            self.from[node] = case;
        }
    }

    /// The largest of all, and its node.
    fn most(&self) -> (usize, f64) {
        let all = self.value.iter().copied().enumerate();
        all.fold((0, 0.0), |a, b| if b.1 > a.1 { b } else { a })
    }

    fn fields(self, value: &'static FieldForm, from: &'static FieldForm) -> [FieldValues; 2] {
        let cases = self.from.iter().map(|c| f64::from(*c)).collect();
        [
            FieldValues::plain(value, self.value),
            FieldValues::plain(from, cases),
        ]
    }
}

/// The principal stresses are right to this part of the largest.
const ROUNDING: f64 = 1e-12;

/// The von Mises stress, the largest pull and push and the displacement of a
/// node.
fn looked_at(stress: &[f64; 6], moved: DVec3, factor: f64) -> [f64; 4] {
    let s = stress.map(|v| v * factor);
    let [pull, _, least] = principal(&s);
    // What rounding leaves beside the largest is none: no case rules by it.
    let none = ROUNDING * pull.abs().max(least.abs());
    let real = |v: f64| if v <= none { 0.0 } else { v };
    [
        von_mises(&s),
        real(pull),
        real(-least),
        moved.length() * factor.abs(),
    ]
}

fn compute(job: &Job) -> Outcome {
    const GONE: AnalysisError =
        AnalysisError::BadInput("a case it is made of has no fields: compute that one again");
    let fed: Vec<&Fed> = (job.fed.iter())
        .filter(|f| f.input.what == SOLUTION)
        .collect();
    let first = fed.first().ok_or(GONE)?;
    let skin = &first.fields.skin;
    let nodes = skin.nodes.len();
    let mut largest = [0; 4].map(|_| Largest::new(nodes));
    let mut of_cases = Vec::with_capacity(fed.len());
    for (case, f) in (1u32..).zip(&fed) {
        // The end of a course: what the other studies take of it too.
        let step = f.fields.steps.last().ok_or(GONE)?;
        let fits = step.stress.len() == nodes && step.displacement.len() == nodes;
        if !fits || f.fields.skin != *skin {
            return Err(GONE);
        }
        let mut own = [0.0; 4];
        for (n, (s, d)) in step.stress.iter().zip(&step.displacement).enumerate() {
            let values = looked_at(s, *d, f.input.factor);
            for ((all, own), v) in largest.iter_mut().zip(&mut own).zip(values) {
                all.take(n, case, v);
                *own = kangal_field::larger(*own, v);
            }
        }
        let name = job.a.study(f.input.from).map_or("", |s| s.name.as_str());
        let name = match f.input.factor == 1.0 {
            true => format!("{case}: {name}"),
            false => format!("{case}: {} \u{d7} {name}", f.input.factor),
        };
        of_cases.push((name, own));
    }
    let [stress, pull, push, moved] = &largest;
    let (at, most) = stress.most();
    let (moved_at, far) = moved.most();
    let ruled = |case: usize| {
        let own = stress.from.iter().filter(|c| **c as usize == case).count();
        100.0 * own as f64 / nodes.max(1) as f64
    };
    let rows = of_cases.iter().enumerate().map(|(i, (name, own))| {
        let mut row = vec![FormCell::Text(name.clone())];
        row.extend(own.iter().map(|v| FormCell::from(*v)));
        row.push(FormCell::from(ruled(i + 1)));
        row
    });
    let place = |n: usize| {
        skin.nodes[n]
            .to_array()
            .map(|v| format!("{v:.1}"))
            .join(", ")
    };
    let named = |c: u32| {
        let own = (c as usize).checked_sub(1).and_then(|i| of_cases.get(i));
        own.map_or("no case", |o| o.0.as_str())
    };
    let mut values = FormValues::of(&WORST)
        .number("stress", most)
        .number("pull", pull.most().1)
        .number("push", push.most().1)
        .number("moved", far)
        .table("cases", rows.collect())
        .say(
            Weight::Note,
            format!(
                "The largest stress, {most:.4} MPa, comes from {} at {} mm.",
                named(stress.from[at]),
                place(at)
            ),
        )
        .say(
            Weight::Note,
            format!(
                "The largest displacement, {far:.4} mm, comes from {} at {} mm.",
                named(moved.from[moved_at]),
                place(moved_at)
            ),
        );
    let idle: Vec<&str> = (1..=of_cases.len())
        .filter(|c| {
            largest
                .iter()
                .all(|l| l.from.iter().all(|f| *f as usize != *c))
        })
        .map(|c| of_cases[c - 1].0.as_str())
        .collect();
    if !idle.is_empty() {
        values = values.say(
            Weight::Note,
            format!("Rules nowhere, so it can be left out: {}.", idle.join("; ")),
        );
    }
    let [stress, pull, push, moved] = largest;
    let forms = [
        stress.fields(&WORST_STRESS, &RULES_STRESS),
        pull.fields(&WORST_PULL, &RULES_PULL),
        push.fields(&WORST_PUSH, &RULES_PUSH),
        moved.fields(&WORST_MOVED, &RULES_MOVED),
    ];
    Ok(Computed {
        values: Values::Form(values),
        elements: first.solution.elements,
        meshes: Vec::new(),
        parts: Parts {
            bodies: first.solution.bodies.clone(),
            ..Parts::default()
        },
        fields: Fields {
            skin: skin.clone(),
            steps: vec![Step {
                forms: forms.into_iter().flatten().collect(),
                ..Step::default()
            }],
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_of_equals_rules_and_nothing_is_no_case() {
        let mut own = Largest::new(3);
        for (case, values) in [(1, [5.0, 2.0, 0.0]), (2, [5.0, 3.0, 0.0])] {
            for (n, v) in values.into_iter().enumerate() {
                own.take(n, case, v);
            }
        }
        assert_eq!(own.value, [5.0, 3.0, 0.0]);
        assert_eq!(own.from, [1, 2, 0]);
        assert_eq!(own.most(), (0, 5.0));
    }

    #[test]
    fn a_load_turned_round_presses_where_it_pulled() {
        let s = [40.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        assert_eq!(looked_at(&s, DVec3::X, 1.0), [40.0, 40.0, 0.0, 1.0]);
        assert_eq!(looked_at(&s, DVec3::X, -0.5), [20.0, 0.0, 20.0, 0.5]);
    }
}

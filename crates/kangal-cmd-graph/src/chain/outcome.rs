// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a computed study puts on the outputs of its block.

use super::ports::{outputs, quantity_of, GivesOut};
use super::quantities::on_wire;
use crate::analysis::{ChartForm, FormCell, ItemId, Shown, StudyKind, TableForm};
use crate::analysis_fields::Fields;
use crate::blocks::{MASS, SAFETY};
use crate::units::Quantity;
use kangal_artisan::{Handle, Value};
use kangal_cmd_analysis::design_bench::Design;
use kangal_loop::Outputs;

/// The most values a history or a column hands on; more are thinned out
/// evenly, the last one stays.
const MOST: usize = 2000;

/// The outputs of study `id` of `design`; what it has no value for stays
/// without data. `handle` names one of its results.
pub(crate) fn of(
    design: &Design,
    id: ItemId,
    kind: StudyKind,
    handle: impl Fn(&str) -> Handle,
) -> Outputs {
    let mut out = Outputs::new();
    for p in outputs(kind) {
        let branches = match p.role {
            GivesOut::Result => Some(vec![vec![Value::Handle(handle(&p.name))]]),
            GivesOut::Number { .. } => number(design, id, kind, &p.name).map(|v| vec![v]),
            GivesOut::Table(t) => table(design, id, t),
            GivesOut::Chart(c) => chart(design, id, c),
            // Only a study in several states has it: `perform`.
            GivesOut::States => None,
            GivesOut::Steps => steps(design, id, kind).map(|v| vec![v]),
            GivesOut::History(f) => history(design, id, f).map(|v| vec![v]),
        };
        if let Some(branches) = branches.filter(|b| b.iter().any(|b| !b.is_empty())) {
            out.insert(p.name, branches);
        }
    }
    out
}

/// Numbers on a wire; none when one of them is no number.
fn numbers(q: Quantity, all: Vec<f64>) -> Option<Vec<Value>> {
    let fine = !all.is_empty() && all.iter().all(|v| v.is_finite());
    let values = all.into_iter().map(|v| Value::Number(on_wire(q, v)));
    fine.then(|| values.collect())
}

fn number(design: &Design, id: ItemId, kind: StudyKind, name: &str) -> Option<Vec<Value>> {
    let given = design.given(id, name).or_else(|| match name {
        SAFETY => Some(vec![design.numbers(id).safety?]),
        MASS => Some(vec![design.mass(&[id])?]),
        _ => None,
    });
    numbers(quantity_of(kind, name).unwrap_or(Quantity::Real), given?)
}

/// `all` with at most [`MOST`] of them.
fn thinned<T>(all: Vec<T>) -> Vec<T> {
    let each = all.len().div_ceil(MOST).max(1);
    let last = all.len().saturating_sub(1);
    let kept = all.into_iter().enumerate();
    kept.filter(|(i, _)| (last - i) % each == 0)
        .map(|(_, v)| v)
        .collect()
}

fn table(design: &Design, id: ItemId, form: &TableForm) -> Option<Vec<Vec<Value>>> {
    let rows = thinned(design.form(id)?.tables.get(form.id)?.clone());
    let columns = form.columns.iter().enumerate();
    let column = |(c, (_, q)): (usize, &(&str, Quantity))| {
        let cell = |row: &Vec<FormCell>| match row.get(c) {
            Some(FormCell::Number(v)) if v.is_finite() => Value::Number(on_wire(*q, *v)),
            Some(FormCell::Text(t)) => Value::Text(t.clone()),
            _ => Value::Text(String::new()),
        };
        rows.iter().map(cell).collect()
    };
    Some(columns.map(column).collect())
}

fn chart(design: &Design, id: ItemId, form: &ChartForm) -> Option<Vec<Vec<Value>>> {
    let lines = design.form(id)?.charts.get(form.id)?;
    let point = |p: [f64; 2]| {
        let [x, y] = [on_wire(form.x.1, p[0]), on_wire(form.y.1, p[1])];
        Value::Point(crate::DVec3::new(x, y, 0.0))
    };
    let line = |(_, points): &crate::analysis::Line| {
        let good = points.iter().filter(|p| p.iter().all(|v| v.is_finite()));
        thinned(good.copied().collect())
            .into_iter()
            .map(point)
            .collect()
    };
    Some(lines.iter().map(line).collect())
}

fn steps(design: &Design, id: ItemId, kind: StudyKind) -> Option<Vec<Value>> {
    let (_, q) = kind.about().gives.step?;
    let at = design.fields(id)?.steps.iter().map(|s| s.at).collect();
    numbers(q, thinned(at))
}

/// The largest value of `f` on each step.
fn history(design: &Design, id: ItemId, f: Shown) -> Option<Vec<Value>> {
    largest(design.fields(id)?, f).and_then(|v| numbers(Quantity::Real, thinned(v)))
}

fn largest(fields: &Fields, f: Shown) -> Option<Vec<f64>> {
    let q = f.quantity()?;
    let of = |s: &crate::analysis_fields::Step| {
        let values = s.values(q)?;
        values.into_iter().max_by(f64::total_cmp)
    };
    fields.steps.iter().map(of).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis_fields::Step;

    #[test]
    fn a_history_is_the_largest_on_every_step() {
        let step = |k: [f64; 2]| Step {
            temperature: k.into(),
            ..Step::default()
        };
        let fields = Fields {
            steps: vec![step([300.0, 290.0]), step([310.0, 350.0])],
            ..Fields::default()
        };
        assert_eq!(
            largest(&fields, Shown::Temperature),
            Some(vec![300.0, 350.0])
        );
        assert_eq!(largest(&fields, Shown::VonMises), None);
    }

    #[test]
    fn a_long_list_is_thinned_and_keeps_its_end() {
        let kept = thinned((0..5001).collect());
        assert!(kept.len() <= MOST && kept.last() == Some(&5000));
        assert_eq!(thinned(vec![1, 2]), [1, 2]);
        assert!(thinned(Vec::<i32>::new()).is_empty());
    }
}

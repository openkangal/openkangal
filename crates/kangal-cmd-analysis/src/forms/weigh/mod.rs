// SPDX-License-Identifier: AGPL-3.0-or-later
//! Weigh Changes (docs/design/adjoint.md, "Several results"): the tables of up
//! to four adjoints side by side. Which dimension helps one result and harms
//! another, what their weighted sum does, and which way improves all.
//! Nothing is solved.

mod common;
mod window;

pub(super) use window::WINDOW;

use super::on_voxels::refuse;
use crate::analysis::{FormCell, FormValues, Settings, Values, Weight, ADJOINT, WEIGH, WEIGHED};
use crate::analysis_fields::Fields;
use crate::engines::{Computed, Fed, Job, Outcome, Parts};
use kangal_analysis::AnalysisError;
use std::collections::BTreeMap;

/// Less than this part of the least change is left: a real trade.
const TRADE: f64 = 0.05;
/// Changes below this part of the largest one are not named.
const LITTLE: f64 = 0.01;

/// One of the results.
struct Of {
    name: String,
    weight: f64,
    /// Is it to become larger?
    larger: bool,
    /// By the name of the parameter: its value as shown, and the change of the
    /// result with 1 % more of it, in percent of the result.
    changes: BTreeMap<String, (String, f64)>,
}

fn text(t: impl Into<String>) -> FormCell {
    FormCell::Text(t.into())
}

impl Of {
    fn new(job: &Job, fed: &Fed, weight: f64) -> Result<Of, AnalysisError> {
        const GONE: AnalysisError = AnalysisError::BadInput("the adjoint");
        let study = job.a.study(fed.input.from).ok_or(GONE)?;
        let form = study.kind.form().filter(|f| f.of.id == ADJOINT.id);
        let form = form.ok_or(GONE)?;
        let Values::Form(v) = &fed.solution.values else {
            return Err(GONE);
        };
        let now = v.numbers.get("result").and_then(|v| v.first()).copied();
        let now = now.filter(|v| *v != 0.0).ok_or_else(|| {
            refuse(format!(
                "the result of {} is 0: no change is a part of that",
                study.name
            ))
        })?;
        let rows = v.tables.get("parameters").into_iter().flatten();
        let one = |row: &Vec<FormCell>| match (&row[0], &row[1], &row[4]) {
            (FormCell::Text(name), FormCell::Text(size), FormCell::Number(by)) => {
                Some((name.clone(), (size.clone(), 100.0 * by / now.abs())))
            }
            // One that is 0 has no percent.
            _ => None,
        };
        let settings: &Settings = &form.settings;
        Ok(Of {
            name: study.name.clone(),
            weight,
            larger: settings.chosen("aim") == "larger",
            changes: rows.filter_map(one).collect(),
        })
    }

    /// The change to the worse with 1 % more of `name`, percent.
    fn worse(&self, name: &str) -> f64 {
        let by = self.changes.get(name).map_or(0.0, |c| c.1);
        if self.larger {
            -by
        } else {
            by
        }
    }
}

fn weigh(all: &[Of]) -> FormValues {
    let mut sizes: BTreeMap<&str, &str> = BTreeMap::new();
    for (name, (size, _)) in all.iter().flat_map(|o| &o.changes) {
        sizes.insert(name, size);
    }
    let names: Vec<&str> = sizes.keys().copied().collect();
    let changes: Vec<Vec<f64>> = (all.iter())
        .map(|o| names.iter().map(|n| o.worse(n)).collect())
        .collect();
    let common = common::shortest(&changes);
    let agreement = common::agreement(&changes, &common);
    let largest = |v: &[f64]| v.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    let most = largest(&common);
    let is_trade = agreement < TRADE;
    let whole = changes
        .iter()
        .map(|c| largest(c))
        .fold(0.0, kangal_field::larger);
    let mut rows = Vec::new();
    for (j, name) in names.iter().enumerate() {
        let of = |helps: bool| -> String {
            let own = all.iter().zip(&changes);
            let own = own.filter(|(_, c)| c[j].abs() > LITTLE * whole && (c[j] < 0.0) == helps);
            let own: Vec<&str> = own.map(|(o, _)| o.name.as_str()).collect();
            match own.is_empty() {
                true => "-".into(),
                false => own.join(", "),
            }
        };
        let sum: f64 = all.iter().zip(&changes).map(|(o, c)| o.weight * c[j]).sum();
        // Against the change to the worse.
        let part = match is_trade || most == 0.0 {
            true => 0.0,
            false => -100.0 * common[j] / most,
        };
        let make_it = match part {
            p if p.abs() < 1.0 => "-",
            p if p > 0.0 => "larger",
            _ => "smaller",
        };
        rows.push((
            sum.abs(),
            vec![
                text(*name),
                text(sizes[name]),
                text(of(true)),
                text(of(false)),
                sum.into(),
                part.into(),
                text(make_it),
            ],
        ));
    }
    rows.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut each = Vec::new();
    for (j, name) in names.iter().enumerate() {
        for (o, c) in all.iter().zip(&changes) {
            if c[j] != 0.0 {
                each.push(vec![
                    text(*name),
                    text(&o.name),
                    o.changes[*name].1.into(),
                    text(if c[j] < 0.0 { "better" } else { "worse" }),
                ]);
            }
        }
    }
    let said = match is_trade {
        true => (
            Weight::Warning,
            "No change of these dimensions improves all of them: what one gains another loses. \
             Say which counts more by the weights, or give the part another shape."
                .to_owned(),
        ),
        false => (
            Weight::Good,
            format!(
                "All of them become better together when the dimensions change as the table says; \
                 {:.0} % of the slowest one's own best way is left.",
                100.0 * agreement.min(1.0)
            ),
        ),
    };
    FormValues::of(&WEIGH)
        .number("common", 100.0 * agreement.min(1.0))
        .table("together", rows.into_iter().map(|r| r.1).collect())
        .table("each", each)
        .say(said.0, said.1)
        .say(
            Weight::Note,
            "Each number is for 1 % more of a dimension, in percent of the result. It holds for \
             small steps.",
        )
}

fn compute(job: &Job) -> Outcome {
    let own = job.study.kind.form().filter(|f| f.of.id == WEIGH.id);
    let own = own.ok_or(AnalysisError::BadInput("the settings of the weights"))?;
    let mut all = Vec::new();
    for (what, weight) in WEIGHED.iter().zip(WEIGH.settings) {
        if let Some(fed) = job.fed.iter().find(|f| f.input.what == *what) {
            all.push(Of::new(job, fed, own.settings.get(weight.id))?);
        }
    }
    if all.iter().all(|o| o.changes.is_empty()) {
        return Err(refuse(
            "the adjoints have no table of parameters: let them try some, and compute them again",
        ));
    }
    let first = job
        .fed
        .first()
        .ok_or(AnalysisError::BadInput("the adjoint"))?;
    Ok(Computed {
        values: Values::Form(weigh(&all)),
        elements: first.solution.elements,
        meshes: Vec::new(),
        parts: Parts::default(),
        fields: Fields::default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(name: &str, larger: bool, changes: &[(&str, f64)]) -> Of {
        let one = |(n, v): &(&str, f64)| (n.to_string(), ("10 mm".to_owned(), *v));
        Of {
            name: name.into(),
            weight: 1.0,
            larger,
            changes: changes.iter().map(one).collect(),
        }
    }

    fn make_it(v: &FormValues, name: &str) -> FormCell {
        let mut rows = v.tables["together"].iter();
        rows.find(|r| r[0] == text(name)).unwrap()[6].clone()
    }

    #[test]
    fn what_helps_both_is_told_from_a_trade() {
        // Thickness trades stress for mass; a fillet lowers the stress alone.
        let stress = of("Stress", false, &[("Thick", -2.0), ("Fillet", -0.5)]);
        let mass = of("Mass", false, &[("Thick", 1.0), ("Fillet", 0.01)]);
        let v = weigh(&[stress, mass]);
        assert!(v.fits(&WEIGH));
        assert_eq!(make_it(&v, "Fillet"), text("larger"));
        let thick = v.tables["together"].iter().find(|r| r[0] == text("Thick"));
        let thick = thick.unwrap();
        assert_eq!((&thick[2], &thick[3]), (&text("Stress"), &text("Mass")));
        assert_eq!(thick[4], FormCell::Number(-1.0));
        assert_eq!(v.tables["each"].len(), 4);
        // With the thickness alone there is only the trade.
        let stress = of("Stress", false, &[("Thick", -2.0)]);
        let mass = of("Mass", false, &[("Thick", 1.0)]);
        let v = weigh(&[stress, mass]);
        assert_eq!(make_it(&v, "Thick"), text("-"));
        assert!(v.said[0].text.contains("another loses"));
        // Of a frequency that is to be higher the sign turns.
        let tone = of("Tone", true, &[("Thick", 2.0)]);
        let v = weigh(&[of("Stress", false, &[("Thick", -2.0)]), tone]);
        assert_eq!(make_it(&v, "Thick"), text("larger"));
    }
}

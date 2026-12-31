// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fast Field study (docs/design/fast-models.md, "Fields"): the temperatures,
//! stresses or pressures of a body for new inputs, from finished runs on one
//! mesh. Nothing is solved again.

mod values;
mod window;

pub(super) use window::WINDOW;

use super::on_voxels::refuse;
use crate::analysis::{FormCell, FormValues, Values, Weight, FAST_FIELD, FAST_RUNS};
use crate::analysis_fields::{Fields, Step};
use crate::command::number_text;
use crate::engines::{Computed, Fed, Job, Outcome, Parts};
use kangal_analysis::AnalysisError;
use kangal_fast::NoField;
use values::{Of, Value};

/// Below this a told error comes from few runs only.
const FEW: usize = 3;

/// The finished runs with their inputs.
struct Given<'a> {
    names: Vec<&'a str>,
    at: Vec<Vec<f64>>,
    steps: Vec<&'a Step>,
}

impl<'a> Given<'a> {
    fn of(job: &'a Job, inputs: usize) -> Result<Given<'a>, AnalysisError> {
        const GONE: AnalysisError =
            AnalysisError::BadInput("a run it learns from has no fields: compute that one again");
        let form = job.study.kind.form().ok_or(GONE)?;
        let mut out = Given {
            names: Vec::new(),
            at: Vec::new(),
            steps: Vec::new(),
        };
        let mut first: Option<&Fed> = None;
        for (n, what) in FAST_RUNS.iter().enumerate() {
            let Some(fed) = job.fed.iter().find(|f| f.input.what == *what) else {
                continue;
            };
            let name = job.a.study(fed.input.from).map_or("", |s| s.name.as_str());
            if out.names.contains(&name) {
                return Err(refuse(format!("{name} is there twice: a run counts once")));
            }
            let own = *first.get_or_insert(fed);
            if own.fields.skin.nodes != fed.fields.skin.nodes {
                return Err(refuse(format!(
                    "{name} was computed on another mesh or another shape than {}: the same node \
                     has to be the same place in every run. Change loads, materials or coolings \
                     between them, not dimensions",
                    out.names[0]
                )));
            }
            let settings = ["first", "second"].map(|s| format!("{s}_{}", n + 1));
            let at = settings.iter().take(inputs);
            out.at.push(at.map(|s| form.settings.get(s)).collect());
            out.names.push(name);
            out.steps.push(fed.fields.steps.last().ok_or(GONE)?);
        }
        Ok(out)
    }
}

fn why(e: NoField, inputs: usize) -> AnalysisError {
    refuse(match e {
        NoField::TooFew(_) | NoField::Unclear => format!(
            "the runs do not tell what each input does: {} at least are needed beside those that \
             only test, and no run may be the only one with another value of an input",
            inputs + 2
        ),
        NoField::Unlike => "the runs do not have the same places".to_owned(),
    })
}

fn percent(part: f64) -> String {
    number_text(100.0 * part, 2)
}

fn compute(job: &Job) -> Outcome {
    let form = job.study.kind.form().filter(|f| f.of.id == FAST_FIELD.id);
    let form = form.ok_or(AnalysisError::BadInput("the settings of the fast model"))?;
    let settings = &form.settings;
    let inputs = if settings.chosen("inputs") == "two" {
        2
    } else {
        1
    };
    let given = Given::of(job, inputs)?;
    let testing = settings.count("testing");
    if given.at.len() < inputs + 2 + testing {
        return Err(refuse(format!(
            "{} runs are given and {} are needed: two more than inputs, and those that only test",
            given.at.len(),
            inputs + 2 + testing
        )));
    }
    let first = job.fed.first().ok_or(AnalysisError::BadInput("the runs"))?;
    let nodes = first.fields.skin.nodes.len();
    let wished = 0.01 * settings.get("wished");
    let may_bend = settings.chosen("course") == "best";
    let mut learned = Vec::new();
    for of in Of::ALL {
        if crate::progress::cancelled() {
            return Err(AnalysisError::Stopped);
        }
        let fields: Option<Vec<Vec<f64>>> = given.steps.iter().map(|s| of.read(s, nodes)).collect();
        let Some(fields) = fields else { continue };
        let own = Value::learned(of, &given.at, &fields, testing, wished, may_bend);
        learned.push(own.map_err(|e| why(e, inputs))?);
    }
    let model = learned.first().ok_or_else(|| {
        refuse("the runs have no value in common: all of heat, all of strength, or all of a flow")
    })?;
    let new: Vec<f64> = ["first", "second"][..inputs]
        .iter()
        .map(|s| settings.get(s))
        .collect();
    let is_within = model.model.is_within(&new);
    if !is_within && !settings.is_on("outside") {
        let range = |(n, r): (usize, &[f64; 2])| {
            let name = ["first", "second"][n];
            format!(
                "the {name} input from {} to {}",
                number_text(r[0], 6),
                number_text(r[1], 6)
            )
        };
        let all: Vec<String> = model.model.ranges.iter().enumerate().map(range).collect();
        return Err(refuse(format!(
            "it was taught {}: outside it can be wrong by any amount. Compute a run there, or \
             allow answers outside",
            all.join(" and ")
        )));
    }

    let mut step = Step::default();
    for v in &learned {
        v.of.write(v.model.foretell(&new), &mut step);
    }
    let told = learned
        .iter()
        .map(Value::told)
        .fold(0.0, kangal_field::larger);
    let runs = given
        .names
        .iter()
        .zip(&given.at)
        .enumerate()
        .map(|(n, (name, at))| {
            let missed = learned
                .iter()
                .filter_map(|v| v.misses.get(n).copied().flatten());
            let missed = missed.reduce(kangal_field::larger);
            let second = at.get(1).copied();
            vec![
                FormCell::Text((*name).to_owned()),
                at[0].into(),
                second.map_or_else(|| FormCell::Text("-".into()), FormCell::from),
                missed.map_or_else(
                    || FormCell::Text("outside the others".into()),
                    |m| (100.0 * m).into(),
                ),
            ]
        });
    let of_values = learned.iter().map(|v| {
        vec![
            FormCell::Text(v.of.name().to_owned()),
            (v.model.shapes() as f64).into(),
            FormCell::Text(if v.is_bent { "bent" } else { "straight" }.to_owned()),
            (100.0 * v.told()).into(),
        ]
    });
    let mut out = FormValues::of(&FAST_FIELD)
        .number("error", 100.0 * told)
        .table("runs", runs.collect())
        .table("values", of_values.collect());
    let most = |all: &[f64]| all.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if !step.von_mises.is_empty() {
        out = out.number("stress", most(&step.von_mises));
    }
    if !step.displacement.is_empty() {
        out = out.number("moved", step.largest());
    }
    if !step.temperature.is_empty() {
        out = out.number("highest", most(&step.temperature));
    }
    let text = format!(
        "Told error {} % of the range of the runs, the worst place of the worst run when it is \
         left out or only tests",
        percent(told)
    );
    // Also when it is no number.
    let is_good = told <= wished;
    out = match is_good {
        true => out.say(Weight::Good, text + "."),
        false => out.say(
            Weight::Critical,
            text + ". That is more than wished: do not use it. Compute more runs, closer together \
                    or without what jumps, such as a contact that opens.",
        ),
    };
    if !is_within {
        out = out.say(
            Weight::Critical,
            "Outside of what it was taught: the told error does not hold here.",
        );
    }
    if testing < FEW {
        out = out.say(
            Weight::Note,
            "Three runs that only test it say more than leaving out alone: let the last ones test.",
        );
    }
    out = out.say(
        Weight::Note,
        "What was the same in all runs is held fixed: material, contacts, and every load that is \
         no input.",
    );
    Ok(Computed {
        values: Values::Form(out),
        elements: first.solution.elements,
        meshes: Vec::new(),
        parts: Parts {
            bodies: first.solution.bodies.clone(),
            ..Parts::default()
        },
        fields: Fields {
            skin: first.fields.skin.clone(),
            steps: vec![step],
        },
    })
}

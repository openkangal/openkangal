// SPDX-License-Identifier: AGPL-3.0-or-later
//! Dies and Screws and Blown Sheet in the window (docs/design/dies.md): plastics
//! and other thick liquids by the formulas of `kangal-dies`. Numbers alone.

mod blown;
mod channels;
mod help;
mod icons;
mod screw;
mod words;

use crate::analysis::{
    FormValues, Load, Settings, StudyForm, Values, BLOWN_SHEET, DIES, DIE_OUTLETS, MEASURED_FLOW,
};
use crate::analysis_fields::Fields;
use crate::engines::{Computed, Engine, Job, Outcome, Parts};
use crate::forms::{load, study, Window};
use kangal_analysis::AnalysisError;
use kangal_dies::{fit, true_rates, DieError, Fit, Shear};

pub(super) static WINDOW: Window = Window {
    form: &DIES,
    engine: Engine::Solutions(dies),
    entries: None,
    create: |_| study(&DIES),
    loads: &[|_| load(&DIE_OUTLETS), |_| load(&MEASURED_FLOW)],
    group: "tb_ana_dies",
    texts: words::DIES,
    help: help::DIES,
    icons: icons::DIES,
};

pub(super) static BLOWN: Window = Window {
    form: &BLOWN_SHEET,
    engine: Engine::Solutions(blown::compute),
    entries: None,
    create: |_| study(&BLOWN_SHEET),
    loads: &[],
    group: "tb_ana_dies",
    texts: words::BLOWN,
    help: help::BLOWN,
    icons: icons::BLOWN,
};

const PERCENT: f64 = 100.0;
/// Pa in MPa.
const MEGA: f64 = 1e-6;
/// mm³ in cm³.
const CUBIC: f64 = 1e3;

fn condition(what: impl Into<String>) -> AnalysisError {
    AnalysisError::Condition(what.into())
}

fn refused(e: DieError) -> AnalysisError {
    condition(e.to_string())
}

fn asked(job: &Job, form: &StudyForm) -> Result<Settings, AnalysisError> {
    let own = job.study.kind.form().filter(|f| f.of.id == form.id);
    let own = own.ok_or(AnalysisError::BadInput("the settings of the study"))?;
    Ok(own.settings)
}

/// Numbers alone: there is nothing to draw.
fn numbers(values: FormValues) -> Outcome {
    Ok(Computed {
        values: Values::Form(values),
        fields: Fields::default(),
        elements: 0,
        meshes: Vec::new(),
        parts: Parts::default(),
    })
}

fn dies(job: &Job) -> Outcome {
    let s = asked(job, &DIES)?;
    numbers(match s.chosen("what") {
        "outlets" => channels::outlets(job, &s)?,
        "screw" => screw::of_screw(&s)?,
        "thread" => screw::of_thread(&s)?,
        _ => channels::opening(job, &s)?,
    })
}

/// The rows of all loads of one kind, with the settings of each.
fn typed<'a>(job: &Job<'a>, id: &str) -> Vec<(Settings, &'a [Vec<f64>])> {
    let of = |l: &'a crate::analysis::Item<Load>| match l.what {
        Load::Form(own) if own.of.id == id => Some((own.settings, &l.rows[..])),
        _ => None,
    };
    job.study.loads.iter().filter_map(of).collect()
}

/// The law of the liquid in MPa and s, and how it was found where it was measured.
struct Liquid {
    law: Shear,
    yields: f64,
    /// Rate and stress as measured, in MPa, and the line through them.
    found: Option<(Vec<[f64; 2]>, Fit)>,
}

fn liquid(job: &Job, s: &Settings) -> Result<Liquid, AnalysisError> {
    let power = |factor: f64, exponent: f64, yields: f64| Shear::Power {
        yields,
        factor,
        exponent,
        most: f64::INFINITY,
    };
    let yields = MEGA * s.get("yields");
    let found = match s.chosen("law") {
        "powers" | "melt" => None,
        _ => Some(measured(job)?),
    };
    let law = match (&found, s.chosen("law")) {
        (Some((_, f)), _) => power(f.factor, f.exponent, 0.0),
        (None, "melt") => Shear::Melt {
            rest: MEGA * s.get("rest"),
            limit: MEGA * s.get("limit"),
            exponent: s.get("melt_exponent"),
        },
        (None, _) => power(MEGA * s.get("factor"), s.get("exponent"), yields),
    };
    Ok(Liquid {
        law,
        yields: if s.chosen("law") == "powers" {
            yields
        } else {
            0.0
        },
        found,
    })
}

fn measured(job: &Job) -> Result<(Vec<[f64; 2]>, Fit), AnalysisError> {
    let mut all = Vec::new();
    for (own, rows) in typed(job, MEASURED_FLOW.id) {
        let rows: Vec<[f64; 2]> = rows.iter().map(|r| [r[0], MEGA * r[1]]).collect();
        all.extend(match own.chosen("by") {
            "bore" => true_rates(&rows).map_err(refused)?,
            _ => rows,
        });
    }
    if all.is_empty() {
        return Err(condition(
            "nothing is measured: add a Measured Flow Curve to the study, or type a law",
        ));
    }
    let line = fit(&all).map_err(refused)?;
    Ok((all, line))
}

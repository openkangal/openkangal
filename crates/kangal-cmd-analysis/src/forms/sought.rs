// SPDX-License-Identifier: AGPL-3.0-or-later
//! What thin parts and frames share in the window: what is looked for, and the
//! tables and words of what was found.

use crate::analysis::{FormCell, FormValues, Settings, StudyForm, Weight};
use crate::engines::{BodyOf, Job};
use kangal_analysis::structure::BucklingShape;
use kangal_analysis::{AnalysisError, Mode, Reaction};

/// What a study looks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Seeks {
    Stresses,
    /// So many of the lowest.
    Frequencies(usize),
    Factors(usize),
}

impl Seeks {
    pub(super) fn of(s: &Settings) -> Seeks {
        match s.chosen("seeks") {
            "frequencies" => Seeks::Frequencies(s.count("modes")),
            "buckling" => Seeks::Factors(s.count("factors")),
            _ => Seeks::Stresses,
        }
    }
}

/// The settings of the study of `job`, which must be of the kind `form`.
pub(super) fn settings(job: &Job, form: &StudyForm) -> Result<Settings, AnalysisError> {
    let own = job.study.kind.form().filter(|f| f.of.id == form.id);
    own.map(|f| f.settings)
        .ok_or(AnalysisError::BadInput("the settings of the study"))
}

/// Stresses and factors need something that holds and something that loads.
pub(super) fn check(job: &Job, seeks: Seeks) -> Result<(), AnalysisError> {
    let lacks = |what: &str| Err(AnalysisError::Condition(what.into()));
    if matches!(seeks, Seeks::Frequencies(_)) {
        return Ok(());
    }
    if job.study.restraints.is_empty() {
        return lacks("nothing holds the part: add a restraint");
    }
    if job.study.acting_loads().next().is_none() {
        return lacks("nothing loads the part: add a load");
    }
    Ok(())
}

fn row(name: String, numbers: impl IntoIterator<Item = f64>) -> Vec<FormCell> {
    let numbers = numbers.into_iter().map(FormCell::from);
    std::iter::once(FormCell::from(name))
        .chain(numbers)
        .collect()
}

pub(super) fn reactions(job: &Job, all: &[Reaction]) -> Vec<Vec<FormCell>> {
    let items = job.study.restraints.iter().zip(all);
    items
        .map(|(i, r)| {
            // N·mm to N·m.
            let both = [r.force, r.moment / 1000.0];
            row(i.name.clone(), both.into_iter().flat_map(|v| v.to_array()))
        })
        .collect()
}

pub(super) fn with_modes(out: FormValues, modes: &[Mode], mass: f64) -> FormValues {
    let rows = modes.iter().map(|m| {
        let shares = m.participation.map(|p| FormCell::from(100.0 * p));
        std::iter::once(FormCell::from(m.frequency))
            .chain(shares)
            .collect()
    });
    let lowest = modes.iter().map(|m| m.frequency).reduce(f64::min);
    out.number("lowest_frequency", lowest.unwrap_or(f64::NAN))
        .number("mass", mass)
        .table("modes", rows.collect())
}

/// `asked`: so many were wanted; `stress`: the largest at factor 1, where it is
/// known.
pub(super) fn with_factors(
    out: FormValues,
    factors: &[BucklingShape],
    asked: usize,
    stress: Option<(f64, &[BodyOf])>,
) -> FormValues {
    let first = factors.first().map(|f| f.factor);
    let rows = factors.iter().map(|f| vec![FormCell::from(f.factor)]);
    let mut out = out
        .number("load_factor", first.unwrap_or(f64::NAN))
        .table("factors", rows.collect());
    out = match first {
        Some(f) if f < 1.0 => out.say(
            Weight::Critical,
            format!("It buckles at {f:.3} times its loads."),
        ),
        Some(f) => out.say(
            Weight::Good,
            format!("It buckles at {f:.3} times its loads, not before."),
        ),
        None => out.say(Weight::Good, "These loads do not make it buckle."),
    };
    let unknown = stress.map_or_else(Vec::new, |(_, bodies)| without_strength(bodies));
    if first.is_some() && !unknown.is_empty() {
        let text = format!(
            "Whether the material yields before that was not judged for {}: no yield strength.",
            unknown.join(", ")
        );
        out = out.say(Weight::Note, text);
    }
    if first.is_some() && stress.is_none() {
        out = out.say(
            Weight::Note,
            "Whether the material yields before that was not judged: look for stresses for it.",
        );
    }
    if factors.len() < asked && first.is_some() {
        let text = format!("Only {} factors were found.", factors.len());
        out = out.say(Weight::Note, text);
    }
    let yields = stress.zip(first).and_then(|((stress, bodies), first)| {
        let weakest = weakest(bodies)?;
        (first > 0.0 && stress * first > weakest).then_some(weakest / stress)
    });
    if let Some(factor) = yields {
        out = out.say(
            Weight::Warning,
            format!("The material yields before that, at {factor:.3} times the loads."),
        );
    }
    out
}

/// The bodies whose material has no yield strength, or that have none.
fn without_strength<'a>(bodies: &[BodyOf<'a>]) -> Vec<&'a str> {
    let known = |b: &&BodyOf| {
        b.material
            .as_deref()
            .is_some_and(|m| m.yield_strength > 0.0)
    };
    let own = bodies.iter().filter(|b| !known(b));
    own.map(|b| b.name).collect()
}

/// The lowest yield strength known, MPa.
fn weakest(bodies: &[BodyOf]) -> Option<f64> {
    let own = bodies.iter().filter_map(|b| b.material.as_deref());
    own.map(|m| m.yield_strength)
        .filter(|s| *s > 0.0)
        .reduce(f64::min)
}

/// Says of each body, by the largest von Mises stress of each, whether it
/// yields.
pub(super) fn judge(mut out: FormValues, bodies: &[BodyOf], stresses: &[f64]) -> FormValues {
    let mut lowest: Option<(f64, &str)> = None;
    let mut lost = false;
    let mut unknown: Vec<&str> = Vec::new();
    for (body, stress) in bodies.iter().zip(stresses) {
        let strength = body.material.as_deref().map_or(0.0, |m| m.yield_strength);
        if stress.is_nan() {
            let text = format!(
                "The stress of {} is not a number: nothing says whether it holds.",
                body.name
            );
            out = out.say(Weight::Critical, text);
            lost = true;
        }
        if strength <= 0.0 && *stress > 0.0 {
            unknown.push(body.name);
        }
        if strength <= 0.0 || *stress <= 0.0 {
            continue;
        }
        let safety = strength / stress;
        if safety < 1.0 {
            let text = format!(
                "{} yields: {stress:.1} MPa for a yield strength of {strength:.1} MPa.",
                body.name
            );
            out = out.say(Weight::Critical, text);
        }
        if lowest.is_none_or(|l| safety < l.0) {
            lowest = Some((safety, body.name));
        }
    }
    if !unknown.is_empty() {
        let text = format!(
            "Whether {} yields was not judged: the material has no yield strength.",
            unknown.join(", ")
        );
        out = out.say(Weight::Warning, text);
        // The others alone are no verdict on all of them.
        lost = true;
    }
    match lowest {
        Some((safety, name)) if safety >= 1.0 && !lost => out.say(
            Weight::Good,
            format!("No body yields; the lowest safety is {safety:.2}, of {name}."),
        ),
        _ => out,
    }
}

/// The texts both kinds use.
pub(super) const TEXT: &[(&str, &str, &str)] = &[
    ("f_ana_seeks", "Look for", ""),
    ("ana_seeks_stresses", "Stresses and displacements", ""),
    ("ana_seeks_frequencies", "Natural frequencies", ""),
    ("ana_seeks_buckling", "Loads it buckles at", ""),
    ("f_ana_sought_modes", "Number of frequencies", ""),
    ("f_ana_sought_factors", "Number of load factors", ""),
    ("ana_sought_frequency", "Lowest frequency", ""),
    ("ana_sought_factor", "First load factor", ""),
    ("f_ana_sought_mode_table", "Frequencies", ""),
    ("f_ana_sought_factor_table", "Load factors", ""),
    ("f_ana_sought_reactions", "Reactions", ""),
    ("ana_col_sought_frequency", "Frequency", ""),
    ("ana_col_mass_x", "Mass along X, %", ""),
    ("ana_col_mass_y", "Mass along Y, %", ""),
    ("ana_col_mass_z", "Mass along Z, %", ""),
    ("ana_col_sought_factor", "Factor", ""),
    ("ana_col_restraint", "Restraint", ""),
    ("ana_col_force_x", "Force X", ""),
    ("ana_col_force_y", "Force Y", ""),
    ("ana_col_force_z", "Force Z", ""),
    ("ana_col_moment_x", "Moment X", ""),
    ("ana_col_moment_y", "Moment Y", ""),
    ("ana_col_moment_z", "Moment Z", ""),
];

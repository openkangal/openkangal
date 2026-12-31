// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sensors (docs/design/analysis-document.md, "Sensors"): the values of a
//! solution watched in the tree and written in the report. A value of a
//! solution is given only while the solution is up to date; the mass is
//! worked out from the part as it is now.

use crate::analysis::{Analysis, SensorKind, Solution, Study, VON_MISES_AWAY};
use crate::analysis_bodies::{has_values_by_place, material_of_body};
use crate::analysis_source::{Source, Sources};
use crate::analysis_state::{current_solution, mass, material};
use crate::units::{NumberFormat, Quantity};

/// 0 °C in K, the unit temperatures are shown from.
pub use crate::analysis::ZERO_CELSIUS;

/// The value of sensor `kind` of `study` in words, in the units of `f`; `None` while there is
/// none that holds.
#[doc(hidden)]
pub fn value(
    a: &Analysis,
    study: &Study,
    sources: &Sources,
    kind: SensorKind,
    f: &NumberFormat,
) -> Option<String> {
    let with = |v: f64, q: Quantity| Some(f.result(q, v));
    let warmth = |celsius: f64| with(celsius + ZERO_CELSIUS, Quantity::Temperature);
    if kind == SensorKind::Mass {
        return with(mass(a, study, sources.source.as_ref()?)?, Quantity::Mass);
    }
    let solution = current_solution(a, study, sources)?;
    let in_si = |v: f64, unit: &str| {
        let v = f.result_number(Quantity::Real, v);
        Some(format!("{v} {unit}"))
    };
    let number = |id| study.number(id)?.first().copied();
    match kind {
        SensorKind::MaxDisplacement => with(number("max_displacement")?, Quantity::Length),
        SensorKind::MaxVonMises => with(number("max_von_mises")?, Quantity::Pressure),
        SensorKind::MaxAcceleration => {
            let g = f.result_number(Quantity::Real, number("max_acceleration")?);
            Some(format!("{g} g"))
        }
        SensorKind::PlasticStrain => {
            let percent = 100.0 * number("plastic_strain")?;
            Some(format!("{} %", f.result_number(Quantity::Real, percent)))
        }
        SensorKind::FloorForce => with(number("blow_force")?, Quantity::Force),
        SensorKind::LoadReached => Some(f.result_number(Quantity::Real, number("load_reached")?)),
        SensorKind::Energy => with(solution.as_static()?.energy?, Quantity::Energy),
        SensorKind::Safety => {
            let safety = safety_of(a, study, solution, sources.source.as_ref()?)?;
            Some(f.result_number(Quantity::Real, safety))
        }
        SensorKind::VonMisesAway => with(number(VON_MISES_AWAY)?, Quantity::Pressure),
        SensorKind::SafetyAway => {
            let safety = safety_away(a, study, sources)?;
            Some(f.result_number(Quantity::Real, safety))
        }
        SensorKind::Error => {
            let error = f.result_number(Quantity::Real, solution.as_static()?.error?);
            Some(format!("{error} %"))
        }
        SensorKind::Frequencies => {
            let modes = &solution.as_frequency()?.modes;
            // The tree lists the modes below; in one line the first ones
            // are enough.
            let more = if modes.len() > 3 { ", ..." } else { "" };
            let first: Vec<f64> = modes.iter().take(3).map(|m| m.frequency).collect();
            let unit = f.result_suffix(Quantity::Frequency);
            let first = f.result_list(Quantity::Frequency, &first);
            Some(format!("{first}{more}{unit}"))
        }
        SensorKind::LoadFactor => {
            let first = solution.as_buckling()?.first()?;
            Some(f.result_number(Quantity::Real, first))
        }
        SensorKind::FatigueSafety => {
            Some(f.result_number(Quantity::Real, solution.as_fatigue()?.safety))
        }
        SensorKind::FatigueLife => {
            // An endless one has no number: the safety says how far it is.
            let life = solution.as_fatigue()?.life?;
            Some(f.result_number(Quantity::Real, life))
        }
        SensorKind::CriticalSpeed => with(solution.as_rotor()?.first()?, Quantity::AngularVelocity),
        SensorKind::PressureLoss => in_si(number("pressure_loss")?, "Pa"),
        SensorKind::FlowRate => in_si(6e4 * number("flow_rate")?, "l/min"),
        SensorKind::Fastest => in_si(number("fastest")?, "m/s"),
        SensorKind::FlowForce => with(number("flow_force")?, Quantity::Force),
        SensorKind::DragNumber => with(number("drag")?, Quantity::Real),
        SensorKind::Highest => warmth(solution.as_heat()?.highest),
        SensorKind::Lowest => warmth(solution.as_heat()?.lowest),
        SensorKind::HeatIn if solution.as_flow().is_some() => {
            with(number("heat")?, Quantity::Power)
        }
        SensorKind::HeatIn => {
            let heat = solution.as_heat()?;
            with(heat.quality.into, heat.measures())
        }
        SensorKind::Form(w) => {
            let given = w.given()?;
            let v = *given.read(&solution.values).first()?;
            with(v, given.quantity)
        }
        SensorKind::Mass => None,
    }
}

/// The mass and the safety factor of `study` when it is computed as it is now
/// and gave `solution`: kept with the numbers of the computation.
pub fn beside(
    a: &Analysis,
    study: &Study,
    solution: &Solution,
    source: &Source,
) -> Vec<(&'static str, f64)> {
    let factor = || safety_of(a, study, solution, source);
    let mass = mass(a, study, source).map(|v| ("mass", v));
    mass.into_iter()
        .chain(factor().map(|v| ("safety", v)))
        .collect()
}

/// The factor `solution` has itself, where the strength follows the place, else
/// that of its largest stress.
fn safety_of(a: &Analysis, study: &Study, solution: &Solution, source: &Source) -> Option<f64> {
    let values = solution.as_static()?;
    if has_values_by_place(a, study, Some(source)) {
        return values.safety;
    }
    safety(
        material(a, study, source)?.yield_strength,
        values.max_von_mises,
    )
}

/// How many times larger the stress could be before the material yields;
/// `None` without a strength or a stress.
pub fn safety(yield_strength: f64, von_mises: f64) -> Option<f64> {
    (yield_strength > 0.0 && von_mises > 0.0).then(|| yield_strength / von_mises)
}

/// The same of the body nearest to its strength, by the stresses away from
/// false peaks; `None` when they were not looked at, a strength lacks or one
/// strength does not hold for a whole body.
pub fn safety_away(a: &Analysis, study: &Study, sources: &Sources) -> Option<f64> {
    if has_values_by_place(a, study, sources.source.as_ref()) {
        return None;
    }
    let source = sources.source.as_ref()?;
    let peaks = current_solution(a, study, sources)?.peaks.as_ref()?;
    let of = |v: &crate::analysis::AwayValue| {
        let own = match v.body {
            Some(body) => material_of_body(a, study, source, a.body(body)?)?,
            None => material(a, study, source)?,
        };
        // A body without stress is no limit.
        match v.von_mises > 0.0 {
            true => safety(own.yield_strength, v.von_mises),
            false => Some(f64::INFINITY),
        }
    };
    let all: Option<Vec<f64>> = peaks.away.iter().map(of).collect();
    let least = all?.into_iter().reduce(f64::min)?;
    least.is_finite().then_some(least)
}

/// `Mode 1 : 123.4 Hz` for each mode of the current solution of `study`.
#[doc(hidden)]
pub fn mode_rows(
    lang: crate::i18n::Lang,
    a: &Analysis,
    study: &Study,
    sources: &Sources,
    f: &NumberFormat,
) -> Vec<String> {
    let solution = current_solution(a, study, sources).and_then(|s| s.as_frequency());
    let modes = solution.map_or(&[][..], |s| &s.modes);
    let name = crate::i18n::tr(lang, "ana_mode");
    (modes.iter().enumerate())
        .map(|(i, m)| {
            let at = f.result(Quantity::Frequency, m.frequency);
            format!("{name} {} : {at}", i + 1)
        })
        .collect()
}

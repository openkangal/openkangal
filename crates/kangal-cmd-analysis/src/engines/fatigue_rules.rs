// SPDX-License-Identifier: AGPL-3.0-or-later
//! By which rules the life of a body is counted (docs/design/study-kinds.md,
//! "Fatigue"): those asked for, else those its kind of material asks for,
//! and what has to be said of them.

use super::fatigue_words::cycles_said;
use crate::analysis::{
    AsMade, BelowCurve, CountedStress, Finish, MeanRule, Reached, Repeating, Reserve,
    StrainMeanRule,
};
use crate::analysis_sensors::ZERO_CELSIUS;
use kangal_analysis::fatigue::{
    Below, Factors, FatigueError, MeanStress, Measure, Overload, Reliability, StrainLife,
    StrainMean, Strength, StressLife, Surface,
};
use kangal_matdata::{Material, Property, ROOM_TEMPERATURE};

/// K: this far from room temperature one value for every temperature is said.
const FAR: f64 = 80.0;

/// What the part is against the bars of the curve.
fn factors(made: AsMade) -> Factors {
    Factors {
        surface: match made.finish {
            Finish::Polished => Surface::Polished,
            Finish::Ground => Surface::Ground,
            Finish::Machined => Surface::Machined,
            Finish::HotRolled => Surface::HotRolled,
            Finish::Forged => Surface::Forged,
            Finish::Rough(rz) => Surface::Roughness(rz),
        },
        size: made.size,
        reliability: match made.reached {
            Reached::Half => Reliability::Half,
            Reached::Percent90 => Reliability::Percent90,
            Reached::Percent95 => Reliability::Percent95,
            Reached::Percent99 => Reliability::Percent99,
            Reached::Percent999 => Reliability::Percent999,
            Reached::Percent9999 => Reliability::Percent9999,
        },
        other: made.factor.unwrap_or(1.0),
    }
}

/// The number made of a state of stress, for loads out of `cases` cases.
/// Brittle materials go by the pull, ductile ones by shear.
pub(super) fn measure(asked: Repeating, data: &Material, cases: usize) -> Measure {
    match asked.judged.stress {
        CountedStress::Proposed if data.is_brittle() => match cases > 1 {
            true => Measure::CriticalNormal,
            false => Measure::LargestPrincipal,
        },
        // The shear of planes says nothing of local strains.
        CountedStress::Proposed if asked.by_strain && cases > 1 => Measure::CriticalNormal,
        CountedStress::Proposed => Measure::proposed(cases),
        CountedStress::VonMises => Measure::SignedVonMises,
        CountedStress::LargestPull => Measure::LargestPrincipal,
        CountedStress::Direction(d) => Measure::Direction(d.into()),
        CountedStress::PlaneByPull => Measure::CriticalNormal,
        CountedStress::PlaneByShear(k) => Measure::CriticalShear(k),
    }
}

pub(super) fn overload(asked: Repeating) -> Overload {
    match asked.judged.reserve {
        Reserve::Loads => Overload::Loads,
        Reserve::Amplitude => Overload::Amplitude,
    }
}

/// What the material stands at `kelvin` in a part as it is made, counted by
/// `measure`.
pub(super) fn strength(
    data: &Material,
    asked: Repeating,
    measure: Measure,
    kelvin: f64,
) -> Result<Strength, FatigueError> {
    let rules = asked.judged;
    let factors = factors(asked.made);
    if asked.by_strain {
        let tensile = data.tensile_strength_at(kelvin).ok();
        return Ok(Strength::Strain(StrainLife {
            factor: factors.total(tensile)?,
            mean: match rules.strain_mean {
                StrainMeanRule::LargestStress => StrainMean::SmithWatsonTopper,
                StrainMeanRule::Morrow => StrainMean::Morrow,
                StrainMeanRule::Ignored => StrainMean::None,
            },
            ..StrainLife::of(data, kelvin)?
        }));
    }
    let own = StressLife::of(data, kelvin)?;
    let mean = match rules.mean {
        MeanRule::Proposed => own.mean,
        _ if matches!(measure, Measure::CriticalShear(_)) => {
            return Err(FatigueError::Together(
                "on the plane of the largest shear the pull across it is the mean stress: leave the rule for the mean stress to the material, or count another stress",
            ))
        }
        MeanRule::Ignored => MeanStress::None,
        MeanRule::Goodman => MeanStress::Goodman,
        MeanRule::Soderberg => MeanStress::Soderberg,
        MeanRule::Gerber => MeanStress::Gerber,
        MeanRule::LargestStress => MeanStress::SmithWatsonTopper,
        MeanRule::Walker(g) => MeanStress::Walker(g),
        MeanRule::Sensitivity(m) => MeanStress::Sensitivity(m),
    };
    Ok(Strength::Stress(StressLife {
        factors,
        mean,
        below: match rules.below {
            BelowCurve::AsCurve => Below::AsCurve,
            BelowCurve::NoDamage => Below::NoDamage,
            BelowCurve::SameSlope => Below::SameSlope,
            BelowCurve::Flatter => Below::Flatter,
        },
        ..own
    }))
}

/// Which stress counts, and why.
pub(super) fn stress_said(asked: Repeating, data: &Material, measure: Measure) -> String {
    let by = match measure {
        Measure::SignedVonMises => "counted by the von Mises stress with a sign".into(),
        Measure::LargestPrincipal => {
            "counted by the stress along the largest principal stress".into()
        }
        Measure::Direction(d) => {
            let d = d.normalize();
            format!(
                "counted by the stress along X {:.3}, Y {:.3}, Z {:.3}",
                d.x, d.y, d.z
            )
        }
        Measure::ShearAlong { .. } => "counted by the shear along a line".into(),
        Measure::CriticalNormal => "counted on the plane whose pull does the most damage".into(),
        Measure::CriticalShear(k) => format!(
            "counted on the plane where the shear and {k} times the pull across it do the most damage"
        ),
    };
    if asked.judged.stress != CountedStress::Proposed {
        return by;
    }
    match data.is_brittle() {
        true => format!(
            "{by}, because it is brittle: it has no yield strength and bears far more pressed than drawn"
        ),
        false => by,
    }
}

/// What holds below the last point of the curve and beyond the tests, when
/// `cycles` are wanted.
fn curve_said(s: &StressLife, data: &Material, cycles: f64) -> Vec<String> {
    let Some(&[last, amplitude]) = s.curve.points.last() else {
        return Vec::new();
    };
    let end = format!("{amplitude:.1} MPa, the last point of its curve");
    let limit = s.curve.limit;
    let mut out = Vec::new();
    let spared = match s.below {
        Below::AsCurve if limit => {
            out.push(format!(
                "amplitudes below its endurance limit do no damage: {amplitude:.1} MPa after {} cycles",
                cycles_said(last)
            ));
            true
        }
        // Said by the engine.
        Below::AsCurve => false,
        Below::NoDamage => {
            let told = if limit {
                ""
            } else {
                ", which its curve does not say"
            };
            out.push(format!(
                "as asked, amplitudes below {end}, do no damage{told}"
            ));
            true
        }
        Below::SameSlope => {
            out.push(format!("as asked, below {end}, its last slope goes on"));
            false
        }
        Below::Flatter => {
            out.push(format!("as asked, below {end}, a flatter slope goes on"));
            false
        }
    };
    if spared && data.has_no_endurance_limit() {
        out.push(
            "alloys of aluminium, copper and magnesium have no endurance limit: a life that is \
             called endless is not; let the last slope go on"
                .into(),
        );
    }
    if !spared && cycles > last {
        out.push(format!(
            "its curve ends at {} cycles: the {} wanted lie beyond what was tested",
            cycles_said(last),
            cycles_said(cycles)
        ));
    }
    out
}

/// What has to be known of the material beside the rules. `cycles` come in
/// all the wanted repeats, `hottest` K is the warmest place.
pub(super) fn material_said(
    asked: Repeating,
    data: &Material,
    strength: &Strength,
    cycles: f64,
    hottest: f64,
) -> Vec<String> {
    let mut out = match strength {
        Strength::Stress(s) => curve_said(s, data, cycles),
        Strength::Strain(_) => Vec::new(),
    };
    let not_known = asked.judged.stress == CountedStress::Proposed
        && !data.is_brittle()
        && data.yield_strength.is_none();
    if not_known {
        out.push(
            "it has no yield strength: if it is brittle, count the stress along the largest pull"
                .into(),
        );
    }
    if data.is_directional(Property::Elasticity) {
        out.push(
            "it is not alike in all directions, but is counted as if it were: a life holds only \
             for the direction its curve was measured in; count the stress along that one"
                .into(),
        );
    }
    if asked.made.finish != Finish::Polished && !data.is_steel() {
        out.push("the influence of its surface is taken from tests of steel".into());
    }
    let property = match asked.by_strain {
        true => Property::StrainLife,
        false => Property::SnCurve,
    };
    let far = (hottest - ROOM_TEMPERATURE).abs() > FAR;
    if far && data.points_of(property).is_empty() {
        out.push(format!(
            "its {} is given without a temperature and used at {:.0} \u{b0}C, where it may stand less",
            if asked.by_strain { "strain life" } else { "S-N curve" },
            hottest - ZERO_CELSIUS
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_matdata::builtin::find;
    use kangal_matdata::{Unit, Value};

    #[test]
    fn the_kind_of_material_proposes_the_stress() {
        let of = |asked, name, cases| measure(asked, &find(name).unwrap(), cases);
        let usual = Repeating::USUAL;
        let (steel, grey) = ("Steel S355", "Cast iron EN-GJL-250");
        assert_eq!(of(usual, steel, 1), Measure::SignedVonMises);
        assert_eq!(of(usual, steel, 2), Measure::CriticalShear(0.3));
        assert_eq!(of(usual, grey, 1), Measure::LargestPrincipal);
        assert_eq!(of(usual, grey, 2), Measure::CriticalNormal);
        let by_strain = Repeating {
            by_strain: true,
            ..usual
        };
        assert_eq!(of(by_strain, steel, 2), Measure::CriticalNormal);
        let mut chosen = usual;
        chosen.judged.stress = CountedStress::VonMises;
        assert_eq!(of(chosen, grey, 1), Measure::SignedVonMises);
    }

    /// An alloy without a limit is never called endless in silence, whether
    /// the curve or the person says so.
    #[test]
    fn an_endurance_limit_of_aluminium_is_doubted() {
        let mut data = find("Steel S355").unwrap();
        data.group = "Aluminium alloys".into();
        let said = |below, data: &Material| {
            let mut asked = Repeating::USUAL;
            asked.judged.below = below;
            let s = strength(data, asked, Measure::SignedVonMises, ROOM_TEMPERATURE).unwrap();
            material_said(asked, data, &s, 1e9, ROOM_TEMPERATURE)
        };
        let doubts = |all: Vec<String>| all.iter().any(|n| n.contains("no endurance limit"));
        assert!(doubts(said(BelowCurve::NoDamage, &data)));
        let on = said(BelowCurve::SameSlope, &data);
        assert!(
            on.iter().any(|n| n.contains("beyond what was tested")),
            "{on:?}"
        );
        assert!(!doubts(on));
        data.group = "Machine steels".into();
        assert!(!doubts(said(BelowCurve::NoDamage, &data)));
    }

    #[test]
    fn values_without_a_temperature_are_said_where_it_is_hot() {
        let data = find("Steel S355").unwrap();
        let asked = Repeating::USUAL;
        let s = strength(&data, asked, Measure::SignedVonMises, ROOM_TEMPERATURE).unwrap();
        let hot = |k| {
            let all = material_said(asked, &data, &s, 1.0, k);
            all.iter().any(|n| n.contains("without a temperature"))
        };
        assert!(hot(600.0) && !hot(320.0));
    }

    #[test]
    fn a_rule_of_the_mean_stress_beside_the_shear_of_planes_is_refused() {
        let mut data = find("Steel S355").unwrap();
        data.mean_sensitivity = Some(Value::constant(0.3, Unit::One));
        let mut asked = Repeating::USUAL;
        asked.judged.mean = MeanRule::Gerber;
        let of = |measure| strength(&data, asked, measure, ROOM_TEMPERATURE);
        assert!(of(Measure::CriticalShear(0.3)).is_err());
        let Ok(Strength::Stress(s)) = of(Measure::SignedVonMises) else {
            panic!("a life by its curve");
        };
        assert_eq!(s.mean, MeanStress::Gerber);
    }
}

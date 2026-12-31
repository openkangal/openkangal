// SPDX-License-Identifier: AGPL-3.0-or-later
//! How much of a turbulent flow hangs on the equations of its turbulence: computed again by
//! others from the same flow in the same cells, and each number told with how far they lie
//! apart. That is a span of opinions and no bound: all may be wrong to the same side, and
//! their mean means nothing (docs/design/flow-turbulence.md).

use super::begins::{in_terms, numbers, short};
use super::case::{Eddies, FlowCase, FluidPlace, Stirred, Warmth};
use super::compute::FlowRoom;
use super::outcome::{named, watched};
use super::zones::ZoneDoes;
use crate::{AnalysisError, Watch};
use kangal_field::WallState;
use kangal_flow::{Corrections, Flow, Rule, Tuning, Turbulence};

/// Forces below this part of the largest are not compared.
const COUNTS: f64 = 0.05;
/// So much of the room has to swirl before the costly equations are asked too, or a word is
/// said of the correction.
const BENT: f64 = 0.05;

pub(super) fn name(by: Turbulence) -> &'static str {
    match by {
        Turbulence::Laminar => "a laminar flow",
        Turbulence::Sst => "the usual equations",
        Turbulence::Quick => "the quick equation",
        Turbulence::Tunable(_) => "the tunable equations",
        Turbulence::Stresses => "an equation for each stress",
        Turbulence::Followed(_) => "following the large eddies in time",
    }
}

/// Refuses equations of the turbulence that do not go with the rest of the case.
pub(super) fn check(case: &FlowCase) -> Result<(), AnalysisError> {
    if matches!(case.turbulence, Stirred::Never | Stirred::Frictionless) {
        return Ok(());
    }
    let own = case.runs.eddies;
    let turns = || {
        case.zones
            .iter()
            .any(|z| matches!(z.does, ZoneDoes::Turns(..)))
    };
    let single = own.by == Turbulence::Stresses;
    let why = if own.by == Turbulence::Quick && case.fire.is_some() {
        "a flame needs to know how fast eddies die away, which the quick equation of the \
         turbulence does not tell: choose another"
    } else if single && case.gas.is_some() {
        "one equation for each stress is not known for a gas that is pressed together: choose \
         other equations of the turbulence"
    } else if single && turns() {
        "one equation for each stress does not go with a zone that turns: choose other equations \
         of the turbulence, and let swirl and bent walls change it"
    } else {
        return Ok(());
    };
    Err(AnalysisError::Condition(why.into()))
}

/// Can the six stresses be followed in this room?
fn takes_stresses(room: &FlowRoom) -> bool {
    let turns = |z: &kangal_flow::Zone| matches!(z.rule, Rule::Turning(_));
    room.case.gas.is_none() && !room.zones.all.iter().any(turns)
}

/// The others to ask beside `own`.
fn others(room: &FlowRoom, own: Turbulence, flow: &Flow) -> Vec<Turbulence> {
    let mut out = vec![Turbulence::Sst, Turbulence::Quick];
    if !matches!(own, Turbulence::Tunable(_)) {
        out.push(Turbulence::Tunable(Tuning::USUAL));
    }
    let bent = flow.turbulence.as_ref().is_some_and(|t| t.bent > BENT);
    if (bent || room.case.runs.eddies.corrections.bends) && takes_stresses(room) {
        out.push(Turbulence::Stresses);
    }
    out.retain(|by| *by != own);
    out
}

/// What of `own` these equations can take in.
fn taken(by: Turbulence, own: Corrections) -> Corrections {
    match by {
        Turbulence::Stresses => Corrections::default(),
        by => Corrections {
            warm_layers: own.warm_layers && by != Turbulence::Quick,
            ..own
        },
    }
}

/// What other equations make of `flow`, in words; nothing when it was not asked for.
pub(super) fn compared(
    room: &FlowRoom,
    walls: Option<&WallState>,
    flow: &Flow,
    watch: &mut Watch,
) -> Result<Vec<String>, AnalysisError> {
    let own = room.case.runs.eddies;
    if !own.compared {
        return Ok(Vec::new());
    }
    if !room.stirred || room.case.fire.is_some() {
        let why = match room.stirred {
            true => "a flame hangs on them in ways of its own",
            false => "it was computed as a laminar one",
        };
        return Ok(vec![format!(
            "The flow was not compared by other equations of the turbulence: {why}"
        )]);
    }
    let mut out = Vec::new();
    let mut all = vec![(own.by, numbers(room, flow))];
    for by in others(room, own.by, flow) {
        let asked = Eddies {
            by,
            corrections: taken(by, own.corrections),
            compared: false,
            // Of where a layer turns only the usual equations know.
            ..Eddies::default()
        };
        let from = Some(in_terms(room, flow.as_start()));
        match room.solve_by(&asked, walls, from, room.case.runs.until, watch) {
            Ok(flow) => all.push((by, numbers(room, &flow))),
            Err(AnalysisError::Stopped) => return Err(AnalysisError::Stopped),
            Err(why) => out.push(format!("By {} no flow came out: {why}", name(by))),
        }
    }
    out.extend(spans(&all, &watched(room)));
    Ok(out)
}

/// One line for each number that counts. `all`: the first is the flow of the study.
fn spans(all: &[(Turbulence, Vec<f64>)], wanted: &[kangal_flow::Watched]) -> Vec<String> {
    let Some(((_, own), rest)) = all.split_first().filter(|(_, rest)| !rest.is_empty()) else {
        return Vec::new();
    };
    let is_force = |k: usize| matches!(wanted[k], kangal_flow::Watched::Force { .. });
    let force = (0..own.len().min(wanted.len()))
        .filter(|k| is_force(*k))
        .map(|k| own[k].abs())
        .fold(0.0, f64::max);
    let one = |k: usize| {
        let value = own[k];
        let counts = value != 0.0 && (!is_force(k) || value.abs() > COUNTS * force);
        let known = rest.iter().all(|(_, v)| v.len() == own.len());
        if !counts || !known {
            return None;
        }
        let (name_of, unit) = named(&wanted[k], k);
        let told: Vec<String> = (rest.iter())
            .map(|(by, v)| format!("{} by {}", short(v[k]), name(*by)))
            .collect();
        let values = || rest.iter().map(|(_, v)| v[k]).chain([value]);
        let low = values().fold(f64::INFINITY, f64::min);
        let high = values().fold(f64::NEG_INFINITY, f64::max);
        Some(format!(
            "The {name_of} is {} {unit}, and {}: they lie {:.1} % apart. That is how much hangs \
             on the equations of the turbulence; all of them may still be wrong to the same side",
            short(value),
            told.join(", "),
            100.0 * (high - low) / value.abs()
        ))
    };
    (0..own.len().min(wanted.len())).filter_map(one).collect()
}

/// By which equations it was computed when not by the usual ones, and whether bends would
/// matter that were left out.
pub(super) fn remarks(room: &FlowRoom, flow: &Flow) -> Vec<String> {
    let own = room.case.runs.eddies;
    let mut out = Vec::new();
    let Some(t) = flow.turbulence.as_ref().filter(|_| room.stirred) else {
        return out;
    };
    if own.by != Turbulence::Sst {
        out.push(format!("The turbulence was told by {}", name(own.by)));
    }
    if t.bent > BENT {
        out.push(format!(
            "In {:.0} % of the room swirl or bent walls would change the turbulence by more than \
             a fifth: switch on that they change it, and compare",
            100.0 * t.bent
        ));
    }
    if own.corrections.warm_layers && !matches!(room.case.warmth, Warmth::Rising(..)) {
        out.push(
            "Warm layers count for the turbulence only where warm fluid rises: here they did \
             nothing"
                .into(),
        );
    }
    let blunt = matches!(room.case.place, FluidPlace::Around(_));
    if own.by == Turbulence::Quick && !blunt {
        out.push(
            "The quick equation is made for layers on bodies in a stream: jets and wide rooms in \
             a passage come out worse than by the usual ones"
                .into(),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;
    use kangal_flow::{Place, Watched};

    #[test]
    fn numbers_are_told_with_how_far_they_lie_apart() {
        let force = |along| Watched::Force {
            walls: Vec::new(),
            along,
        };
        let loss = Watched::PressureLoss(Place::Side(0), Place::Side(1));
        let wanted = [force(DVec3::X), force(DVec3::Y), loss];
        let all = [
            (Turbulence::Sst, vec![10.0, 0.1, 200.0]),
            (Turbulence::Quick, vec![11.0, 0.3, 190.0]),
        ];
        let out = spans(&all, &wanted);
        assert_eq!(out.len(), 2, "{out:?}");
        assert!(out[0].contains("force along X") && out[0].contains("10.0 % apart"));
        assert!(out[1].contains("pressure loss") && out[1].contains("5.0 % apart"));
        assert!(out[1].contains("the quick equation"));
        assert!(spans(&all[..1], &wanted).is_empty());
    }
}

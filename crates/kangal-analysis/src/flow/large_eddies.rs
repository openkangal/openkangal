// SPDX-License-Identifier: AGPL-3.0-or-later
//! The large eddies of a flow followed in time (docs/design/flow-large-eddies.md): what it does
//! not go with, the averaged flow it begins from, and how much of the eddies the cells follow.

use super::begins::short;
use super::case::{Eddies, FlowCase, Stirred, Warmth};
use super::compute::{down, FlowRoom};
use super::PER_MM;
use crate::AnalysisError;
use kangal_flow::{Corrections, Flow, Followed, Marched, Start, Turbulence};

/// Of the energy of the eddies, that is to be followed.
const ENOUGH: f64 = 0.8;
/// So many cells in a large eddy follow that much.
const CELLS: f64 = 11.0;
/// More of the room than this may follow less before a word is said of it.
const LITTLE: f64 = 0.1;
/// The middle of the first cell at a wall, in wall units, at most.
const IN_FILM: f64 = 1.5;
/// Cells the flow may cross in a step.
const CROSSED: f64 = 0.3;
/// The part of the cells that may be crossed faster.
const FEW: f64 = 1e-3;

fn own(eddies: &Eddies) -> Option<Followed> {
    match eddies.by {
        Turbulence::Followed(f) => Some(f),
        _ => None,
    }
}

/// How its eddies are followed, where the flow has any.
pub(super) fn followed(room: &FlowRoom) -> Option<Followed> {
    own(&room.case.runs.eddies).filter(|_| room.stirred)
}

pub(super) fn check(case: &FlowCase) -> Result<(), AnalysisError> {
    let Some(f) = own(&case.runs.eddies) else {
        return Ok(());
    };
    if matches!(case.turbulence, Stirred::Never | Stirred::Frictionless) {
        return Ok(());
    }
    if !(f.small > 0.0 && f.small < 1.0) || f.enters.is_some_and(|l| !(l > 0.0)) {
        return Err(AnalysisError::BadInput("how large eddies are followed"));
    }
    let Some(time) = &case.time else {
        return Err(refused("they swing: let the flow run over time"));
    };
    let why = if time.by_error.is_some() {
        "they want steps that are all alike: choose these"
    } else if case.warmth != Warmth::None
        || case.gas.is_some()
        || case.fire.is_some()
        || case.carried.is_some()
        || case.grains.is_some()
        || case.air != Default::default()
        || !case.matter.is_even()
    {
        "that is known of one fluid with even values, without heat, flames, carried substances, \
         grains, and without what is asked of the air of a room"
    } else if case.cells.section.is_some() {
        "eddies turn in all three directions: compute it in space, not on a section"
    } else if !case.zones.is_empty() {
        "zones, such as filters and fans, were not looked at with them"
    } else {
        return Ok(());
    };
    Err(refused(why))
}

fn refused(why: &str) -> AnalysisError {
    AnalysisError::Condition(format!("the large eddies are not followed here: {why}"))
}

/// The equations of the averaged flow that is computed before.
pub(super) fn averaged(eddies: &Eddies) -> Eddies {
    match own(eddies) {
        None => *eddies,
        Some(_) => Eddies {
            by: Turbulence::Sst,
            corrections: Corrections::default(),
            ..*eddies
        },
    }
}

/// The length of the eddies that enter, m: as typed, or that of the averaged flow `before`.
pub(super) fn enters(room: &FlowRoom, before: Option<&Flow>) -> Result<Option<f64>, AnalysisError> {
    let Some(f) = followed(room) else {
        return Ok(None);
    };
    let told = || before.and_then(|b| b.eddy_length(&room.region.mesh));
    match f.enters.or_else(told) {
        Some(long) => Ok(Some(long)),
        None => Err(refused(
            "the size of the eddies that enter is told by the steady flow before: type it, or do \
             not begin at rest",
        )),
    }
}

/// What to begin from after the averaged flow `before`.
pub(super) fn begins(room: &FlowRoom, before: &Flow) -> Option<Start> {
    let f = followed(room)?;
    let mesh = &room.region.mesh;
    let long = before.eddy_length(mesh)?;
    Some(before.stirred_up(mesh, long, f.seed))
}

/// The part of the volume of the room for which `is` holds.
fn part_of_room(room: &FlowRoom, is: impl Fn(usize) -> bool) -> f64 {
    let volume = &room.region.mesh.volume[..room.region.mesh.fluid];
    let there: f64 = (volume.iter().enumerate())
        .filter(|(i, _)| is(*i))
        .map(|(_, v)| v)
        .sum();
    there / volume.iter().sum::<f64>()
}

/// How fine the cells ought to be, told by the averaged flow.
pub(super) fn before(room: &FlowRoom, flow: &Flow) -> Vec<String> {
    let mesh = &room.region.mesh;
    let (Some(_), Some(long)) = (followed(room), flow.eddy_length(mesh)) else {
        return Vec::new();
    };
    let could = flow.could_follow(mesh);
    let coarse = part_of_room(room, |i| could[i] < ENOUGH);
    let mut out = vec![format!(
        "Large eddies are about {} mm long here, by the averaged flow computed before",
        short(long / PER_MM)
    )];
    if coarse > LITTLE {
        out.push(format!(
            "In {:.0} % of the room the cells are too large to follow four fifths of the energy of \
             the eddies: that wants {CELLS:.0} cells in a large one, here cells of {} mm. Take \
             them, or an averaged flow",
            100.0 * coarse,
            down(long / CELLS / PER_MM)
        ));
    }
    out
}

/// What the cells and the steps made of it.
pub(super) fn after(room: &FlowRoom, ran: &Marched, step: f64) -> Vec<String> {
    let Some(f) = followed(room) else {
        return Vec::new();
    };
    let mut out = vec![format!(
        "The large eddies were followed in time; those smaller than a cell are told by a formula \
         with the factor {}",
        f.small
    )];
    let mesh = &room.region.mesh;
    if let Some(means) = &ran.means {
        let (seen, unseen) = (&means.stir, &means.flow.unseen);
        let all = |v: &[f64]| v.iter().zip(&mesh.volume).map(|(v, w)| v * w).sum::<f64>();
        let (followed, rest) = (all(seen), all(unseen));
        if followed > 0.0 {
            let coarse = part_of_room(room, |i| seen[i] < ENOUGH * (seen[i] + unseen[i]));
            out.push(format!(
                "{:.0} % of the energy of the eddies was followed, and less than four fifths of it \
                 in {:.0} % of the room. A high part is needed, but proves nothing: compute once \
                 more with smaller cells",
                100.0 * followed / (followed + rest),
                100.0 * coarse
            ));
        }
        let swims = means.flow.walls.iter().filter(|w| w.y_plus > 0.0);
        let [far, area] = swims.fold([0.0; 2], |[f, a], w| {
            let size = w.area.length();
            [f + w.y_plus * size, a + size]
        });
        if far > IN_FILM * area {
            out.push(format!(
                "The first cells at the walls stand {:.1} wall units from them on the average: \
                 friction is right only at 1 or below, with cells at most 20 long along the flow \
                 and 10 across it. Take thin layers into the film",
                far / area
            ));
        }
    }
    let crossed = crossed(room, &ran.flow, step);
    if crossed > CROSSED {
        out.push(format!(
            "The flow crosses {crossed:.1} cells in a step: at more than {CROSSED} the steps eat \
             eddies as well. Take {:.0} times as many steps",
            (crossed / CROSSED).ceil()
        ));
    }
    out.push(
        "Eddies that enter are made by chance, and it takes a way until they are real ones and the \
         friction is right; how long is not known for this flow. They also make sound that is \
         none: tell no noise near an inlet"
            .into(),
    );
    out
}

/// Cells the flow crosses in a step, but for the few it crosses fastest.
fn crossed(room: &FlowRoom, flow: &Flow, step: f64) -> f64 {
    let all = flow.velocity.iter().zip(&room.region.mesh.volume);
    let mut all: Vec<f64> = all.map(|(u, v)| u.length() * step / v.cbrt()).collect();
    if all.is_empty() {
        return 0.0;
    }
    let few = (FEW * all.len() as f64) as usize;
    *all.select_nth_unstable_by(few, |a, b| b.total_cmp(a)).1
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! Electric Field study (docs/design/electro.md): voltages and charges on
//! bodies, the field in them and in the room around, and what insulators let
//! through. What it asks for and
//! gives is `kangal_model::analysis::ELECTRIC`.

mod gap;
mod leaks;
mod outcome;
mod values;
mod window;

pub(super) use window::WINDOW;

use super::room::{meshes, on_bodies, space_room};
use crate::analysis::{Item, Load as Kept, Settings, ELECTRIC};
use crate::engines::field_finer::{asked, told};
use crate::engines::{BodyOf, Job, OnBodies, Outcome};
use kangal_analysis::electro::{
    compute_electric, compute_electric_finer, ElectricCase, ElectricSource, Gives, Insulator,
    SpaceRoom, Stands,
};
use kangal_analysis::{AnalysisError, Watch};

struct ElectricEngine;

/// V/mm in a kV/mm.
const KILO: f64 = 1e3;
/// C in a nC.
const NANO: f64 = 1e-9;

/// The room and what fills it, from the settings of the study.
fn room(s: &Settings) -> (SpaceRoom, Insulator) {
    let strength = s.get("strength");
    let around = Insulator {
        permittivity: s.get("permittivity"),
        strength: (strength > 0.0).then_some(KILO * strength),
        ..Insulator::default()
    };
    (space_room(s), around)
}

fn stands(s: &Settings) -> Stands {
    match s.chosen("stands") {
        "settled" => Stands::Settled,
        "alternating" => Stands::Alternating(s.get("frequency")),
        _ => Stands::AtOnce,
    }
}

/// By how many degrees a voltage runs ahead.
fn ahead(load: &Kept) -> f64 {
    match load {
        Kept::Form(f) if f.of.id == ELECTRIC.loads[0].id => f.settings.get("ahead"),
        _ => 0.0,
    }
}

/// What a load gives; `None` for one of another kind.
fn gives(load: &Kept) -> Option<Gives> {
    let Kept::Form(f) = load else { return None };
    let s = &f.settings;
    let [voltage, charge] = [0, 1].map(|i| ELECTRIC.loads[i].id);
    Some(match f.of.id {
        id if id == voltage => Gives::Voltage(s.get("voltage")),
        id if id == charge => match s.chosen("place") {
            "inside" => Gives::ChargeInside(NANO * s.get("charge")),
            _ => Gives::Charge(NANO * s.get("charge")),
        },
        _ => return None,
    })
}

impl OnBodies for ElectricEngine {
    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let own = job.study.kind.form().filter(|f| f.of.id == ELECTRIC.id);
        let own = own.ok_or(AnalysisError::BadInput("the settings of the field"))?;
        let (room, around) = room(&own.settings);
        let kelvin = job.kelvin();
        let source = |l: &Item<Kept>| {
            Some(ElectricSource {
                name: l.name.clone(),
                on: on_bodies(job, bodies, &job.a.with_groups(&l.supports, &l.groups)),
                gives: gives(&l.what)?,
                ahead: ahead(&l.what),
            })
        };
        let stands = stands(&own.settings);
        let mut all = Vec::with_capacity(bodies.len());
        let mut notes = Vec::new();
        for (i, (b, mesh)) in bodies.iter().zip(meshes(job, bodies)).enumerate() {
            let own = values::own_of(job, bodies, i)?;
            let (body, note) = values::electric_body(b, mesh, kelvin, own.as_ref(), stands)?;
            all.push(body);
            notes.extend(note);
        }
        let case = ElectricCase {
            sources: job.study.loads.iter().filter_map(source).collect(),
            bodies: all,
            room,
            around,
            gas: gap::filling(&own.settings),
            second_order: job.parabolic(),
            stands,
        };
        let settling = leaks::settling(&case);
        let mut found = match asked(job) {
            Some(refine) => compute_electric_finer(&case, refine, watch)?,
            None => compute_electric(&case, watch)?,
        };
        notes.extend(told(job, found.finer.take()));
        if matches!(found.start, Some(Ok(_))) {
            notes.extend(case.gas.as_ref().and_then(gap::about_law));
        }
        found.notes.extend(notes);
        let ids: Vec<_> = bodies.iter().filter_map(|b| b.id).collect();
        Ok(outcome::computed(found, &ids, settling.as_deref()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;
    use kangal_analysis::electro::{Cut, RoundEdge, WallEdge};

    #[test]
    fn settings_and_loads_reach_the_engine_in_its_units() {
        let usual = Filled::usual(&ELECTRIC);
        let (r, around) = room(&usual.settings);
        assert_eq!((r.cuts, r.round), ([Cut::Not; 3], RoundEdge::Open));
        assert_eq!(around.strength, Some(3000.0));
        let set = [("strength", 0.0), ("cut_z", 3.0), ("flat", 1.0)];
        let other = set.iter().fold(usual, |f, (id, v)| f.with(id, *v).unwrap());
        let (r, around) = room(&other.settings);
        assert_eq!((r.cuts[2], r.flat), (Cut::Both, WallEdge::Across));
        assert_eq!(around.strength, None);

        let charge = Filled::usual(ELECTRIC.loads[1])
            .with("charge", 5.0)
            .unwrap();
        assert_eq!(gives(&Kept::Form(charge)), Some(Gives::Charge(5.0 * NANO)));
        let inside = charge.with("place", 1.0).unwrap();
        assert!(matches!(
            gives(&Kept::Form(inside)),
            Some(Gives::ChargeInside(_))
        ));
        assert_eq!(gives(&Kept::Pressure(1.0)), None);
        assert_eq!(stands(&usual.settings), Stands::AtOnce);
        let swings = usual.with("stands", 2.0).unwrap();
        assert_eq!(stands(&swings.settings), Stands::Alternating(50.0));
        let late = Filled::usual(ELECTRIC.loads[0]).with("ahead", 120.0);
        assert_eq!(ahead(&Kept::Form(late.unwrap())), 120.0);
        assert_eq!(ahead(&Kept::Form(charge)), 0.0);
    }
}

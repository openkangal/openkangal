// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the document says of the air of a room (docs/design/air-of-rooms.md), as
//! `kangal_analysis::flow` takes it, and what comes of it back as values.

use super::input::{faces, refused};
use super::{BodyOf, Job};
use crate::analysis::{
    AirAge, AirFelt, AirValues, CarriedGas, FlowDraught, Flowing, Load, Settings, GASES_IN,
};
use crate::analysis_sensors::ZERO_CELSIUS;
use glam::DVec3;
use kangal_analysis::flow::{
    vapour_in, AirOutcome, Draught, Mixed, Mixture, People, RoomAir, GASES,
};
use kangal_analysis::structure::BodyFace;
use kangal_analysis::AnalysisError;

/// What each face brings with it, where a load says so.
pub(super) struct Brought<'a> {
    own: Flowing,
    /// The name of each such load, its faces, and what it says.
    loads: Vec<(&'a str, Vec<BodyFace>, &'a Settings)>,
}

impl<'a> Brought<'a> {
    pub fn of(job: &'a Job, own: &Flowing, bodies: &[BodyOf]) -> Brought<'a> {
        let one = |l: &'a crate::analysis::Item<Load>| match &l.what {
            Load::Form(f) if f.of.id == GASES_IN.id => {
                let all = job.a.with_groups(&l.supports, &l.groups);
                Some((l.name.as_str(), faces(bodies, &all), &f.settings))
            }
            _ => None,
        };
        Brought {
            own: *own,
            loads: job.study.loads.iter().filter_map(one).collect(),
        }
    }

    /// The parts of the gases in what enters through `on` at `celsius`; the last load that
    /// names one of these faces holds.
    pub fn at(&self, on: &[BodyFace], celsius: f64) -> Result<[f64; GASES], AnalysisError> {
        let Some(own) = self.own.gases else {
            return Ok([0.0; GASES]);
        };
        let meets = |l: &&(&str, Vec<BodyFace>, &Settings)| l.1.iter().any(|f| on.contains(f));
        let Some((name, _, says)) = self.loads.iter().rev().find(meets) else {
            return Ok([0.0; GASES]);
        };
        let typed = ["first", "second", "third"].map(|id| 0.01 * says.get(id));
        let mut out = [0.0; GASES];
        for (k, kind) in own.used() {
            out[k] = typed[k];
            if kind == CarriedGas::Water {
                out[k] += vapour_in(celsius, 0.01 * says.get("humidity"), self.own.pressure);
            }
        }
        let sum: f64 = out.iter().sum();
        match sum <= 1.0 {
            true => Ok(out),
            false => Err(refused(format!(
                "{name}: its gases make {:.0} % of what enters: together they are no more than all \
                 of it",
                100.0 * sum
            ))),
        }
    }

    /// Those that name no face anything enters by.
    pub fn check(&self, enters: &[Vec<BodyFace>]) -> Result<(), AnalysisError> {
        if self.own.gases.is_none() {
            return Ok(());
        }
        let used = |on: &[BodyFace]| enters.iter().flatten().any(|f| on.contains(f));
        match self.loads.iter().find(|l| !used(&l.1)) {
            None => Ok(()),
            Some((name, ..)) => Err(refused(format!(
                "{name}: nothing enters by its faces. Click the same faces as those of an inlet, \
                 an opening or a blowing wall"
            ))),
        }
    }

    /// What of these loads does nothing, in words.
    pub fn remarks(&self) -> Option<&'static str> {
        match (self.own.gases, self.loads.is_empty()) {
            (None, false) => Some(
                "No gases mix into the air, so what enters with it does nothing: switch them on in \
                 the study",
            ),
            (Some(_), true) => Some(
                "No load says how much of the gases enters, so there is none: put Gases that Enter \
                 on the faces of the inlets",
            ),
            _ => None,
        }
    }
}

pub(super) fn asked(own: &Flowing) -> RoomAir {
    let down = DVec3::from(own.down.direction());
    RoomAir {
        mixture: own.gases.map(|g| Mixture {
            kinds: (g.used())
                .filter_map(|(_, kind)| {
                    Some(Mixed {
                        spreads: kind.spreads(own.temperature + ZERO_CELSIUS, own.pressure)?,
                        molar: kind.molar()?,
                    })
                })
                .collect(),
            weighs: g.weighs.then_some(down * Load::GRAVITY),
            water: g.water(),
            around: own.pressure,
        }),
        age: own.age,
        people: own.people.map(|p| People {
            met: p.met,
            work: p.work,
            clo: p.clo,
            humidity: p.humidity,
            draught: match p.draught {
                FlowDraught::Usual => Draught::Usual,
                FlowDraught::Older => Draught::Older,
            },
            up: -down.normalize_or(DVec3::NEG_Z),
        }),
    }
}

pub(super) fn values(a: &AirOutcome) -> AirValues {
    AirValues {
        age: a.age.map(|g| AirAge {
            mean: g.mean,
            leaves: g.leaves,
            oldest: g.oldest,
            oldest_at: g.oldest_at.into(),
            changes_in: g.changes_in,
            worth: g.worth,
        }),
        dew: a.dew,
        wettest: a.wettest,
        felt: (a.felt.iter())
            .map(|f| AirFelt {
                height: f.height,
                air: f.air,
                speed: f.speed,
                humidity: f.humidity,
                vote: f.vote,
                dissatisfied: f.dissatisfied,
                draught: f.draught,
            })
            .collect(),
        poor: a.poor,
    }
}

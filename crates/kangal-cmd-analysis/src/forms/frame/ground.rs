// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the study says of pipes and of the soil beside bars, as the engine takes it.

use super::super::room::on_bodies;
use crate::analysis::{Load as Kept, Settings, GROUND};
use crate::engines::{BodyOf, Job};
use glam::DVec3;
use kangal_analysis::thin::bars::{Ground, Pipes, Soil};
use kangal_analysis::AnalysisError;

/// MPa/mm in a kPa/m, and N/mm³ in a kN/m³.
const BY_METRE: f64 = 1e-6;
const PERCENT: f64 = 0.01;

pub(super) fn pipes(s: &Settings) -> Pipes {
    if !s.is_on("pipes") {
        return Pipes::default();
    }
    Pipes {
        bent: (s.chosen("corners") == "bent").then(|| s.get("corner_radius")),
        open: s.chosen("pipe_ends") == "open",
        stiffened: s.is_on("pressure_stiffens"),
    }
}

fn soil(s: &Settings) -> Soil {
    let soft = match s.chosen("soil") {
        "soft_clay" => true,
        "stiff_clay" => false,
        _ => return Soil::Even(s.get("bed")),
    };
    let strain = s.get("strain");
    Soil::Clay {
        soft,
        strength: s.get("strength"),
        growth: BY_METRE * s.get("growth"),
        strain: (strain > 0.0).then_some(PERCENT * strain),
        weight: BY_METRE * s.get("weight"),
        firm: s.get("firm"),
    }
}

/// The ground of `s` beside bar `bar`.
fn ground(s: &Settings, bar: usize) -> Ground {
    Ground {
        bar,
        up: match s.chosen("up") {
            "x" => DVec3::X,
            "y" => DVec3::Y,
            _ => DVec3::Z,
        },
        level: s.get("level"),
        soil: soil(s),
        grip: s.get("grip"),
    }
}

/// The soil beside each bar; a bar stands in one ground.
pub(super) fn grounds(job: &Job, bodies: &[BodyOf]) -> Result<Vec<Ground>, AnalysisError> {
    let mut out: Vec<Ground> = Vec::new();
    for l in &job.study.loads {
        let Kept::Form(f) = &l.what else { continue };
        if f.of.id != GROUND.id {
            continue;
        }
        let on = on_bodies(job, bodies, &job.a.with_groups(&l.supports, &l.groups));
        let mut bars: Vec<usize> = on.iter().map(|f| f.body).collect();
        bars.sort_unstable();
        bars.dedup();
        for bar in bars {
            if out.iter().any(|g| g.bar == bar) {
                return Err(AnalysisError::Condition(format!(
                    "{} stands in two grounds: give it one",
                    bodies[bar].name
                )));
            }
            out.push(ground(&f.settings, bar));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Filled, FRAME};

    #[test]
    fn settings_reach_the_engine_in_its_units() {
        let usual = Filled::usual(&FRAME);
        assert_eq!(pipes(&usual.settings), Pipes::default());
        let on = usual.with("pipes", 1.0).unwrap();
        let own = pipes(&on.settings);
        assert_eq!(
            (own.bent, own.open, own.stiffened),
            (Some(1.5), false, true)
        );
        let stiff = on.with("corners", 1.0).unwrap();
        assert_eq!(pipes(&stiff.settings).bent, None);

        let bed = Filled::usual(&GROUND);
        assert_eq!(ground(&bed.settings, 2).soil, Soil::Even(10.0));
        let clay = bed.with("soil", 1.0).unwrap().with("strain", 1.0).unwrap();
        let Soil::Clay {
            soft,
            strain,
            weight,
            ..
        } = soil(&clay.settings)
        else {
            panic!("clay");
        };
        assert!(soft && strain == Some(0.01) && (weight - 8e-6).abs() < 1e-18);
    }
}

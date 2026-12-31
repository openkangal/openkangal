// SPDX-License-Identifier: AGPL-3.0-or-later
//! Piezo Part study: from its settings and loads to the engine and back.

use super::piezo_said::{motions, steady, swing};
use super::{elastic, given, of_bodies, on_each, Solved};
use crate::analysis::{Settings, PIEZO};
use crate::engines::{BodyOf, Job, OnBodies, Outcome};
use crate::forms::sought::settings;
use glam::DVec3;
use kangal_analysis::coupled::{
    compute_piezo, compute_piezo_motions, compute_piezo_swing, Ceramic, Drive, PiezoCase,
    PiezoCeramic, PiezoElectrode, PiezoMade,
};
use kangal_analysis::{AnalysisError, Watch};

pub(super) struct PiezoEngine;

/// F/m.
const EMPTY_SPACE: f64 = 8.854_187_812_8e-12;
/// 1/MPa in a 1e-12 m²/N.
const COMPLIANCE: f64 = 1e-6;
/// mm/V in a 1e-12 C/N.
const CHARGE: f64 = 1e-9;

fn ceramic(s: &Settings) -> PiezoCeramic {
    PiezoCeramic {
        values: Ceramic {
            compliance: ["s11", "s12", "s13", "s33", "s55"].map(|id| COMPLIANCE * s.get(id)),
            charge: ["d31", "d33", "d15"].map(|id| CHARGE * s.get(id)),
            permittivity: ["e11", "e33"].map(|id| EMPTY_SPACE * s.get(id)),
        },
        axis: DVec3::new(s.get("axis_x"), s.get("axis_y"), s.get("axis_z")),
        tangent: s.get("tangent"),
    }
}

fn made(b: &BodyOf, own: Option<&Settings>) -> Result<PiezoMade, AnalysisError> {
    let elastic = elastic(b)?;
    Ok(PiezoMade {
        elastic,
        density: b.material.as_deref().map_or(0.0, |m| m.density),
        loss: own.map_or(0.0, |s| 1.0 / s.get("quality")),
        ceramic: own.map(ceramic),
    })
}

/// Evenly from one to the other, Hz.
fn frequencies(s: &Settings) -> Result<Vec<f64>, AnalysisError> {
    let (from, to, count) = (s.get("from"), s.get("to"), s.count("frequencies"));
    if from >= to && count > 1 {
        let text = "the last frequency has to be above the first one";
        return Err(AnalysisError::Condition(text.into()));
    }
    let step = (to - from) / count.saturating_sub(1).max(1) as f64;
    Ok((0..count).map(|n| from + step * n as f64).collect())
}

impl OnBodies for PiezoEngine {
    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let s = settings(job, &PIEZO)?;
        let own = of_bodies(job, bodies, PIEZO.loads[1])?;
        let electrodes = given(job, bodies, PIEZO.loads[0]).into_iter();
        let electrode = |(name, s, on): (&str, Settings, _)| PiezoElectrode {
            name: name.to_owned(),
            on,
            drive: match s.chosen("state") {
                "open" => Drive::Open,
                _ => Drive::Voltage(s.get("voltage")),
            },
        };
        let case = PiezoCase {
            bodies: on_each(job, bodies)?,
            made: (bodies.iter().zip(&own))
                .map(|(b, s)| made(b, s.as_ref()))
                .collect::<Result<_, _>>()?,
            electrodes: electrodes.map(electrode).collect(),
        };
        let pushed = case.bodies.iter().any(|b| !b.loads.is_empty());
        let (skin, elements, notes, (values, steps)) = match s.chosen("seeks") {
            "motions" => {
                let r = compute_piezo_motions(&case, s.count("modes"), watch)?;
                let told = motions(&r, s.count("modes"), pushed);
                (r.skin, r.elements, r.notes, told)
            }
            "swing" => {
                let r = compute_piezo_swing(&case, &frequencies(&s)?, watch)?;
                let told = swing(&r, pushed);
                (r.skin, r.elements, r.notes, told)
            }
            _ => {
                let r = compute_piezo(&case, watch)?;
                let told = steady(&r, s.get("against"), pushed);
                (r.skin, r.elements, r.notes, told)
            }
        };
        let solved = Solved {
            skin,
            elements,
            notes,
        };
        Ok(solved.with(bodies, values, steps))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;

    #[test]
    fn numbers_of_a_data_sheet_reach_the_engine_in_its_units() {
        let own = ceramic(&Filled::usual(PIEZO.loads[1]).settings);
        let near = |a: f64, b: f64| assert!((a / b - 1.0).abs() < 1e-3, "{a} for {b}");
        near(own.values.compliance[0], 1.21e-5);
        near(own.values.charge[1], 219e-9);
        near(own.values.permittivity[0], 1.06e-8);
        near(own.values.permittivity[1], 0.977e-8);
        assert_eq!(own.axis, DVec3::Z);
    }

    #[test]
    fn frequencies_go_evenly_from_the_first_to_the_last() {
        let usual = Filled::usual(&PIEZO).with("frequencies", 4.0).unwrap();
        let all = frequencies(&usual.settings).unwrap();
        assert_eq!((all.len(), all[0], all[3]), (4, 1e4, 1e5));
        let wrong = usual.with("from", 2e5).unwrap();
        assert!(frequencies(&wrong.settings).is_err());
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! Creep strength and creep rate as the material gives them
//! (docs/design/fatigue.md, "Hot parts").

use super::{LarsonMiller, Norton, Origin, RuptureTest};
use crate::error::FatigueError;
use kangal_matdata::{DataError, Material, Property, RuptureTests};

impl LarsonMiller {
    /// The master curve of the material, else one through its tests: with
    /// the constant they name, or fitted when they name none.
    pub fn of(material: &Material) -> Result<LarsonMiller, FatigueError> {
        let creep = &material.creep_rupture;
        let wrong = |e: DataError| e.of(Property::CreepRupture);
        creep.check().map_err(wrong)?;
        if let Some(m) = &creep.master {
            let out = LarsonMiller {
                constant: m.constant,
                points: m.points_in_mpa(),
                temperatures: m.temperatures,
                scatter: m.scatter,
                origin: Origin::new(m.quality, &m.source),
            };
            out.check()?;
            return Ok(out);
        }
        let tests = creep.tests.as_ref();
        from_tests(tests.ok_or_else(|| wrong(DataError::NotGiven))?)
    }
}

fn from_tests(given: &RuptureTests) -> Result<LarsonMiller, FatigueError> {
    let test = |[temperature, stress, hours]: [f64; 3]| RuptureTest {
        temperature,
        stress,
        hours,
    };
    let tests: Vec<RuptureTest> = given.all().into_iter().map(test).collect();
    let origin = Origin::new(given.quality, &given.source);
    let mut out = match given.constant {
        Some(c) => LarsonMiller::through(&tests, c, origin)?,
        None => LarsonMiller::fitted(&tests, origin)?,
    };
    // What the points do not show themselves comes on top of the fit.
    out.scatter = out.scatter.hypot(given.scatter);
    Ok(out)
}

impl Norton {
    /// The creep rate of the material; `t` (K) only matters where its
    /// constants are given over temperature.
    pub fn of(material: &Material, t: f64) -> Result<Norton, FatigueError> {
        let c = material.creep_rate_at(t)?;
        let sources = material.sources(Property::CreepRate);
        let worst = sources.into_iter().max_by_key(|(q, _)| q.doubt());
        let out = Norton {
            log_factor: c.log_factor,
            stress_exponent: c.stress_exponent,
            activation: c.activation,
            time_exponent: c.time_exponent,
            origin: worst.map_or_else(Origin::default, |(q, s)| Origin::new(q, s)),
        };
        out.check()?;
        Ok(out)
    }
}

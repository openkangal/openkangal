// SPDX-License-Identifier: AGPL-3.0-or-later
//! A gas that is pressed together in the passage: it comes from rest at a known pressure
//! and temperature and leaves against a pressure, which decides how much passes.

use super::super::compute::told;
use super::super::fast::{as_flow, FastGas};
use super::super::RoomError;
use super::builder::Medium;
use super::case::{Blown, Pressed};
use super::moments::Moments;
use super::outcome::RingPoint;
use super::spread::{direction, Height, Level, Spread};
use super::{Beside, Passage, FRONT, INNER};
use crate::structure::BodyFace;
use crate::told_stages::flow_rounds;
use crate::{AnalysisError, Watch};
use glam::DVec3;
use kangal_flow::{
    solve_gas, ByPlace, Comes, ComesBy, Gas, GasCase, GasCondition, GasEntering, GasFlow, Motion,
    Options, Place, Start, Turbulence, Wall, WallHeat,
};
use std::sync::Arc;

/// Rounds of a gas are short ones: it takes more of them.
pub(super) const TIMES: usize = 4;
const SETTLED: f64 = 1e-5;
/// Swirls of what is blown in, over its speed: few.
const STILL: f64 = 0.01;

/// What is told of a gas beside the numbers of a liquid. All of the wheel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PressedPoint {
    /// kg/s.
    pub mass: f64,
    /// Total pressure behind over that in front.
    pub ratio: f64,
    /// How much warmer the gas is behind, brought to rest, K.
    pub warmer: f64,
    /// The mean speed in front, and behind, over that of sound.
    pub mach: [f64; 2],
    /// Total pressure, Pa, and total temperature, K, in front and behind.
    pub total: [[f64; 2]; 2],
    /// From all walls into the gas, W; below 0 the gas warms them.
    pub heat: f64,
    /// Through walls, kg/s. Ratio and efficiency count only what comes in front.
    pub blown: f64,
}

/// Work of a change without losses over that found, or the other way round where the
/// gas gives its work away. `warm`: the total temperature in front, K; `ratio`: of the
/// total pressures; `work`: given to the gas, J/kg.
pub(super) fn efficiency(gas: &Gas, warm: f64, ratio: f64, work: f64) -> Option<f64> {
    let best = gas.enthalpy(gas.after_pressing(warm, ratio)) - gas.enthalpy(warm);
    let own = if work > 0.0 { best / work } else { work / best };
    (best * work > 0.0 && own <= 1.0).then_some(own)
}

impl Passage<'_> {
    /// `behind`: the pressure the gas leaves against, Pa, unless another row holds it.
    fn gas_case(
        &self,
        gas: &Pressed,
        behind: f64,
        beside: &Beside,
    ) -> Result<GasCase, AnalysisError> {
        let (mesh, way) = (&self.region.mesh, self.way);
        let mut out = GasCase::new(gas.gas);
        if self.stirred {
            out.turbulence = Turbulence::Sst;
        }
        out.turning = Some(self.turning());
        let enters = GasEntering::at(gas.temperature);
        for place in mesh.places() {
            let heat = self.warmed(place, beside);
            let motion = match self.turns(place) {
                true => Motion::Turning(self.turning()),
                // Without a condition a wall is still and takes no heat.
                false if heat.is_none() => continue,
                false => Motion::Still,
            };
            let wall = Wall {
                motion,
                heat: heat.unwrap_or_default(),
                ..Wall::default()
            };
            out.conditions.push((place, GasCondition::Wall(wall)));
        }
        out.conditions.extend(self.blowing());
        out.jets = self.jets()?;
        if self.outline.bore == 0.0 {
            out.conditions.push((INNER, GasCondition::Symmetry));
        }
        let still = GasCondition::Wall(Wall::default());
        let leaves = match &beside.leaves {
            None => GasCondition::Pressure(behind, enters),
            Some(s) => {
                let by = s.by_place(way, Height::of(mesh, &way, self.exit()));
                let by = ByPlace(Arc::new(move |p| by(p).pressure));
                GasCondition::PressureBy(by, enters)
            }
        };
        let even = Spread::even(Level {
            total_pressure: gas.pressure,
            total_temperature: gas.temperature,
            speed: DVec3::new(1.0, 0.0, self.swirl()),
            ..Level::default()
        });
        let by =
            (beside.comes.as_ref().unwrap_or(&even)).by_place(way, Height::of(mesh, &way, FRONT));
        let comes = ComesBy(Arc::new(move |p| {
            let level = by(p);
            Comes {
                pressure: level.total_pressure,
                temperature: level.total_temperature,
                along: direction(&way, p, &level),
            }
        }));
        let front = GasCondition::TotalBy(comes, enters);
        (out.conditions).extend([(self.exit(), leaves), (FRONT, front)]);
        out.conditions.extend(self.end_wall().map(|w| (w, still)));
        Ok(out)
    }

    /// How warm the wall at `place` is. Where hub and pipe only go on straight, it takes
    /// no heat.
    fn warmed(&self, place: Place, beside: &Beside) -> Option<WallHeat> {
        let wall = match place {
            Place::Wall(w) if w < self.more[0] => w,
            _ => return None,
        };
        let told = beside.walls.as_ref();
        told.and_then(|t| t.heat(self.rows.whose(wall)))
            .or_else(|| {
                let even = self.case.pressed.as_ref()?.walls?;
                Some(WallHeat::Temperature(even))
            })
    }

    /// The walls of this passage that `faces` are; every face may be none of its.
    pub(super) fn places(&self, faces: &[BodyFace]) -> Vec<Place> {
        let there = self.region.mesh.places();
        let of = |f: &BodyFace| self.rows.wall(f.body, f.face).map(Place::Wall);
        let mut places: Vec<Place> = faces.iter().filter_map(of).collect();
        places.retain(|p| there.contains(p));
        places.sort_unstable();
        places.dedup();
        places
    }

    /// The walls of this passage gas is blown in through evenly. A row may have its own.
    fn blowing(&self) -> Vec<(Place, GasCondition)> {
        let mut out = Vec::new();
        let Some(gas) = &self.case.pressed else {
            return out;
        };
        for b in gas.blows.iter().filter(|b| b.holes.is_none()) {
            let places = self.places(&b.faces);
            let own = self.region.mesh.bounds.iter();
            let own = own.filter(|x| places.contains(&x.place));
            let area: f64 = own.map(|x| x.area.length()).sum();
            if area == 0.0 {
                continue;
            }
            let rate = match b.amount {
                Blown::Mass(m) => m / (f64::from(self.case.blades) * area),
                // Without holes a pressure behind them says nothing: `check` refuses it.
                Blown::From { .. } => continue,
                Blown::Speed(v) => v * gas.pressure / (gas.gas.gas_constant * b.temperature),
            };
            let enters = GasEntering {
                turbulence: STILL,
                ..GasEntering::at(b.temperature)
            };
            out.extend(places.into_iter().map(|p| {
                let turns = self.turns(p).then(|| self.turning());
                (p, GasCondition::Blows(rate, turns, enters))
            }));
        }
        out
    }

    /// Gas at rest halfway between the pressures in front and behind.
    fn still(&self, gas: &Pressed, behind: f64, beside: &Beside) -> Start {
        let cells = self.region.mesh.fluid;
        let comes = beside.comes.as_ref().map(Spread::mean);
        let [front, warm] = comes.map_or([gas.pressure, gas.temperature], |l| {
            [l.total_pressure, l.total_temperature]
        });
        let behind = beside.leaves.as_ref().map_or(behind, |s| s.mean().pressure);
        Start {
            pressure: vec![0.5 * (front + behind); cells],
            temperature: vec![warm; cells],
            ..Start::default()
        }
    }

    pub(super) fn solve_gas(
        &self,
        gas: &Pressed,
        behind: f64,
        beside: &Beside,
        start: Option<Start>,
        rounds: usize,
        watch: &mut Watch,
    ) -> Result<GasFlow, AnalysisError> {
        let options = Options {
            rounds,
            tolerance: SETTLED,
            start: Some(start.unwrap_or_else(|| self.still(gas, behind, beside))),
            ..Options::default()
        };
        let stopped = watch.stopped;
        let mut inner = kangal_flow::Watch {
            stopped: &stopped,
            round: &mut flow_rounds(options.tolerance),
        };
        let case = self.gas_case(gas, behind, beside)?;
        solve_gas(&self.region.mesh, &case, &options, &mut inner)
            .map_err(|e| told(RoomError::Flow(e)))
    }

    pub(super) fn gas_point(&self, gas: &Gas, found: GasFlow) -> RingPoint {
        let blades = f64::from(self.case.blades);
        let read = |p: Place| found.opening(p).copied();
        let (before, behind) = (read(FRONT), read(self.exit()));
        let mass = before.map_or(0.0, |o| o.mass_flow);
        let ratio = before
            .zip(behind)
            .map_or(1.0, |(a, b)| b.total_pressure / a.total_pressure);
        let whole = FastGas {
            gas: *gas,
            around: 0.0,
            quiet: None,
        };
        let density = self.case.fluid.density;
        let heat = found.heat;
        let medium = Medium::Gas(&found, *gas);
        let shares = self.shares(&medium);
        let loading = self.loading(&medium, &shares);
        let holes = self.holes_seen(&found.jets);
        // With its own density; what its walls do is known below.
        let moments = self.moments(&medium, 0.0);
        // What the walls blow in brings heat of its own.
        let blown = (found.openings.iter()).filter(|o| matches!(o.place, Place::Wall(_)));
        let blown = blown.fold([0.0; 2], |s, o| {
            let held = o.mass_flow * gas.enthalpy(o.total_temperature);
            [s[0] + o.mass_flow, s[1] + held]
        });
        let mut out = self.point(blades * mass / density, &as_flow(found, &whole, density));
        (out.shares, out.loading, out.holes) = (shares, loading, holes);
        out.moments = Moments {
            walls: out.moments.walls,
            ..moments
        };
        // What the wheel gives warms the gas.
        let work = out.power / blades;
        let total = [before, behind]
            .map(|o| o.map_or([1.0; 2], |o| [o.total_pressure, o.total_temperature]));
        let warm = total[0][1];
        let given = if mass > 0.0 { work / mass } else { 0.0 };
        let warmer = gas.at_enthalpy(gas.enthalpy(warm) + given) - warm;
        out.efficiency = efficiency(gas, warm, ratio, given);
        out.found_again = before.zip(behind).and_then(|(a, b)| {
            let held = |o: kangal_flow::GasOpening| gas.enthalpy(o.total_temperature);
            let gained = -b.mass_flow * held(b) - mass * held(a) - blown[1] - heat;
            (work != 0.0).then_some(gained / work)
        });
        out.pressed = Some(PressedPoint {
            mass: blades * mass,
            ratio,
            warmer,
            mach: [before, behind].map(|o| o.map_or(0.0, |o| o.mach)),
            total,
            heat: blades * heat,
            blown: blades * blown[0],
        });
        out
    }
}

#[cfg(test)]
mod tests {
    use super::efficiency;
    use kangal_flow::Gas;

    /// Pressed together twice, k = 1.4: 21.9 % warmer at best.
    #[test]
    fn a_change_without_losses_is_whole() {
        let gas = Gas {
            gas_constant: 1.0,
            heat_capacity: 3.5,
            ..Gas::AIR
        };
        let of = |ratio: f64, warmer: f64| efficiency(&gas, 300.0, ratio, 3.5 * 300.0 * warmer);
        let best = 2f64.powf(0.4 / 1.4) - 1.0;
        assert!((best - 0.219).abs() < 1e-3);
        assert!((of(2.0, best / 0.8).unwrap() - 0.8).abs() < 1e-12);
        let expands = 0.5f64.powf(0.4 / 1.4) - 1.0;
        assert!((of(0.5, 0.9 * expands).unwrap() - 0.9).abs() < 1e-12);
        // It gets warm and loses pressure.
        assert_eq!(of(0.9, 0.05), None);
    }
}

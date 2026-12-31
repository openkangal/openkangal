// SPDX-License-Identifier: AGPL-3.0-or-later
//! The settings of a Blade Passage study in the units of the engine.

use super::HOURS;
use crate::analysis::Settings;
use crate::analysis_case::per_second;
use crate::forms::flame::fuel;
use glam::DVec3;
use kangal_analysis::flow::{Cells, Fluid, Gas, Leaves, Pressed, RingCase, Stirred};
use kangal_analysis::AnalysisError;
use kangal_burn::{flame_complete, Feed};
use kangal_kernel::brep::Solid;

/// Pa in a MPa.
const MPA: f64 = 1e6;
/// Rounds at most for each flow.
const ROUNDS: usize = 2500;

/// The gas that is pressed together; `None`: the fluid is none.
fn gas(s: &Settings) -> Result<Option<Gas>, AnalysisError> {
    Ok(match s.chosen("fluid") {
        "fast_air" => Some(Gas::AIR),
        "burnt_gas" => {
            // How warm the flame gets does not matter: the temperature is told.
            let feed = Feed::new(fuel(s), s.get("air_ratio"));
            let burnt = flame_complete(&feed, MPA * s.get("total"))
                .map_err(|e| AnalysisError::Condition(e.to_string()))?;
            let none = AnalysisError::BadInput("the burnt gas");
            Some(Gas::of_mixture(&burnt.mixture).ok_or(none)?)
        }
        _ => None,
    })
}

fn fluid(s: &Settings, gas: Option<&Gas>) -> Fluid {
    if let Some(gas) = gas {
        let kelvin = s.get("warmth");
        return Fluid {
            density: MPA * s.get("total") / (gas.gas_constant * kelvin),
            viscosity: gas.viscosity_at(kelvin),
            ..Fluid::AIR
        };
    }
    match s.chosen("fluid") {
        "water" => Fluid::WATER,
        "air" => Fluid::AIR,
        _ => Fluid {
            density: s.get("density"),
            // mPa s.
            viscosity: 1e-3 * s.get("viscosity"),
            ..Fluid::WATER
        },
    }
}

/// The flows of the curve from the largest on, m³/s; that of the study is one of them.
/// A wheel is steadiest where much passes, and each flow begins from the one before.
fn flows(s: &Settings) -> Vec<f64> {
    let own = s.get("flow") / HOURS;
    let points = s.count("points");
    if points < 2 {
        return vec![own];
    }
    let [low, high] = ["lowest", "highest"].map(|id| 0.01 * s.get(id));
    let step = (high - low) / (points - 1) as f64;
    let mut all: Vec<f64> = (0..points).map(|i| high - step * i as f64).collect();
    let off = |p: &f64| (p - 1.0).abs();
    if let Some(near) = all.iter_mut().min_by(|a, b| off(a).total_cmp(&off(b))) {
        *near = 1.0;
    }
    all.iter().map(|part| part * own).collect()
}

/// Of a gas that is pressed together, from the least pressure behind on: there most
/// passes and the flow is steadiest.
fn pressed(s: &Settings, gas: Gas) -> Pressed {
    let total = MPA * s.get("total");
    let last = s.get("back");
    let points = s.count("points").max(1);
    let first = if points > 1 {
        s.get("back_least")
    } else {
        last
    };
    let step = (last - first) / (points - 1).max(1) as f64;
    Pressed {
        gas,
        pressure: total,
        temperature: s.get("warmth"),
        behind: (0..points)
            .map(|i| total * (first + step * i as f64))
            .collect(),
        walls: s.is_on("warm_walls").then(|| s.get("wall_warmth")),
        blows: Vec::new(),
    }
}

/// Parts of the speed of the study a map is computed for; the whole one last.
pub(super) fn speeds(s: &Settings) -> Vec<f64> {
    let lines = s.count("lines");
    let least = 0.01 * s.get("slowest");
    let step = (1.0 - least) / lines.saturating_sub(1).max(1) as f64;
    let mut out: Vec<f64> = (1..lines).map(|i| 1.0 - step * i as f64).collect();
    out.reverse();
    out.push(1.0);
    out
}

pub(super) fn case<'a>(
    s: &Settings,
    bodies: Vec<&'a Solid>,
    still: Vec<bool>,
) -> Result<RingCase<'a>, AnalysisError> {
    let size = s.get("cell_size");
    let gas = gas(s)?;
    Ok(RingCase {
        bodies,
        still,
        fluid: fluid(s, gas.as_ref()),
        through: DVec3::ZERO,
        axis: DVec3::AXES[s.count("axis")],
        speed: per_second(s.get("speed")),
        blades: s.count("blades") as u32,
        along: s.chosen("comes") == "from_below",
        leaves: match s.chosen("leaves") {
            "outwards" => Leaves::Outwards,
            _ => Leaves::Along,
        },
        before: s.get("before"),
        behind: s.get("behind"),
        cut: [None; 2],
        gap: s.get("gap"),
        gap_cells: s.count("gap_cells") as u32,
        hub_goes_on: s.is_on("hub_goes_on"),
        flows: flows(s),
        pressed: gas.map(|g| pressed(s, g)),
        swirl: s.get("swirl"),
        turbulence: Stirred::Told,
        cells: Cells {
            size: (size > 0.0).then_some(size),
            finer: match s.chosen("cells") {
                "coarse" => 0.6,
                "fine" => 1.6,
                _ => 1.0,
            },
            at_walls: s.count("at_walls") as u32,
            ..Cells::default()
        },
        rounds: ROUNDS,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Filled, PASSAGE};

    #[test]
    fn the_flow_of_the_study_is_a_point_of_its_curve() {
        let usual = Filled::usual(&PASSAGE);
        assert_eq!(flows(&usual.settings), [100.0 / HOURS]);
        let many = usual.with("points", 5.0).unwrap();
        let all = flows(&many.settings);
        assert_eq!(all.len(), 5);
        assert!(all.windows(2).all(|w| w[0] > w[1]), "{all:?}");
        assert!(all.contains(&(100.0 / HOURS)));
        assert!((all[0] * HOURS - 130.0).abs() < 1e-9 && (all[4] * HOURS - 60.0).abs() < 1e-9);
    }

    #[test]
    fn settings_reach_the_engine_in_its_units() {
        let usual = Filled::usual(&PASSAGE);
        let c = case(&usual.settings, Vec::new(), Vec::new()).unwrap();
        assert!((c.speed - 157.08).abs() < 0.01 && !c.along);
        assert_eq!((c.axis, c.leaves), (DVec3::Z, Leaves::Along));
        assert_eq!(c.cells.size, None);
        assert_eq!(c.pressed, None);
        let gas = [("fluid", 3.0), ("points", 3.0), ("back", 1.5)];
        let gas = gas.iter().fold(usual, |f, (id, v)| f.with(id, *v).unwrap());
        let c = case(&gas.settings, Vec::new(), Vec::new()).unwrap();
        let behind: Vec<f64> = c.pressed.unwrap().behind;
        let ratios: Vec<f64> = behind.iter().map(|p| p / 101_325.0).collect();
        assert!((ratios[0] - 1.0).abs() < 1e-9 && (ratios[1] - 1.25).abs() < 1e-9);
        assert!((c.fluid.density - 1.204).abs() < 2e-3);
        let set = [("fluid", 2.0), ("viscosity", 20.0), ("leaves", 1.0)];
        let other = set.iter().fold(usual, |f, (id, v)| f.with(id, *v).unwrap());
        let c = case(&other.settings, Vec::new(), Vec::new()).unwrap();
        assert_eq!((c.fluid.viscosity, c.leaves), (0.02, Leaves::Outwards));
    }

    /// Burnt gas is lighter and takes more heat than air, the more so the warmer.
    #[test]
    fn burnt_gas_has_its_own_values() {
        let usual = Filled::usual(&PASSAGE);
        let set = [
            ("fluid", 4.0),
            ("fuel", 3.0),
            ("warmth", 1200.0),
            ("warm_walls", 1.0),
        ];
        let own = set.iter().fold(usual, |f, (id, v)| f.with(id, *v).unwrap());
        let c = case(&own.settings, Vec::new(), Vec::new()).unwrap();
        let p = c.pressed.unwrap();
        assert!(
            (p.gas.gas_constant - 288.0).abs() < 4.0,
            "{}",
            p.gas.gas_constant
        );
        let [cold, warm] = [300.0, 1200.0].map(|t| p.gas.heat_capacity_at(t));
        assert!(cold > 1000.0 && warm > 1.1 * cold, "{cold} {warm}");
        assert_eq!(p.walls, Some(900.0));
    }

    #[test]
    fn a_map_ends_with_the_speed_of_the_study() {
        let usual = Filled::usual(&PASSAGE);
        assert_eq!(speeds(&usual.settings), [1.0]);
        let all = speeds(&usual.with("lines", 3.0).unwrap().settings);
        assert_eq!(all.len(), 3);
        assert!((all[0] - 0.5).abs() < 1e-12 && (all[1] - 0.75).abs() < 1e-12);
        assert_eq!(all[2], 1.0);
    }
}

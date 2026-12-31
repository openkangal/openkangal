// SPDX-License-Identifier: AGPL-3.0-or-later
//! Boiling Wall as convection that follows the temperature of the wall (docs/design/heat.md,
//! "Boiling walls"), and the warning when the bubbles cannot carry the heat off.

use crate::analysis::{Item, Load, Settings, BOILING_WALL};
use kangal_analysis::heat::{warmest_on, Boiling, BoilingLiquid, Coefficient, FaceAction};
use kangal_analysis::structure::BodyFace;
use kangal_analysis::{AnalysisError, Meshed};

/// Saturated water, which the library has only to 100 °C: K, mPa·s, W/(m·K), J/(kg·K)
/// (IAPWS values, rounded).
const WATER: [[f64; 4]; 9] = [
    [313.15, 0.653, 0.630, 4180.0],
    [333.15, 0.466, 0.654, 4185.0],
    [353.15, 0.354, 0.670, 4197.0],
    [373.15, 0.282, 0.679, 4217.0],
    [393.15, 0.232, 0.683, 4246.0],
    [413.15, 0.197, 0.684, 4286.0],
    [433.15, 0.170, 0.680, 4339.0],
    [453.15, 0.150, 0.673, 4408.0],
    [473.15, 0.135, 0.663, 4497.0],
];
/// Boiling nearer to the most than this is worth a word.
const NEAR: f64 = 0.7;
const ZERO: f64 = 273.15;

/// A load under which a liquid boils, to be judged once the temperatures are known.
pub(super) struct Judged {
    name: String,
    faces: Vec<BodyFace>,
    boiling: Boiling,
}

fn water(pressure: f64) -> Option<(f64, BoilingLiquid)> {
    let at = kangal_matdata::water_boiling_under(pressure)?;
    let t = at.temperature.clamp(WATER[0][0], WATER[8][0]);
    let k = WATER.partition_point(|r| r[0] <= t).clamp(1, 8);
    let (a, b) = (WATER[k - 1], WATER[k]);
    let part = (t - a[0]) / (b[0] - a[0]);
    let [viscosity, conductivity, heat_capacity] = [1, 2, 3].map(|i| a[i] + part * (b[i] - a[i]));
    let liquid = BoilingLiquid {
        liquid: at.liquid,
        vapour: at.vapour,
        latent: at.latent,
        tension: at.tension,
        viscosity: 1e-3 * viscosity,
        conductivity,
        heat_capacity,
    };
    Some((at.temperature, liquid))
}

fn boiling(s: &Settings) -> Option<Boiling> {
    let own = s.chosen("liquid") == "own";
    let (boils, liquid) = match own {
        true => (
            s.get("boils"),
            BoilingLiquid {
                liquid: s.get("density"),
                vapour: s.get("vapour_density"),
                latent: 1e3 * s.get("latent"),
                tension: 1e-3 * s.get("tension"),
                viscosity: 1e-3 * s.get("viscosity"),
                conductivity: s.get("conductivity"),
                heat_capacity: s.get("capacity"),
            },
        ),
        false => water(1e6 * s.get("pressure"))?,
    };
    Some(Boiling {
        film: s.get("film"),
        around: s.get("around"),
        boils,
        liquid,
        surface: match s.chosen("surface") {
            "steel" => 0.0132,
            "copper" => 0.0128,
            "brass" => 0.0060,
            _ => s.get("factor"),
        },
        exponent: if own { s.get("exponent") } else { 1.0 },
    })
}

/// What `l` does to `faces` when it is a Boiling Wall.
pub(super) fn action(
    l: &Item<Load>,
    faces: &[BodyFace],
) -> Result<Option<(FaceAction, Judged)>, AnalysisError> {
    let Load::Form(form) = l.what else {
        return Ok(None);
    };
    if form.of.id != BOILING_WALL.id {
        return Ok(None);
    }
    let refused = |why: String| Err(AnalysisError::Condition(format!("{}: {why}", l.name)));
    let Some(boiling) = boiling(&form.settings) else {
        return refused("its water does not boil at this pressure".into());
    };
    if boiling.around > boiling.boils + 0.05 {
        return refused(format!(
            "the liquid is warmer than it boils, {:.1} °C at this pressure",
            boiling.boils - ZERO
        ));
    }
    let boiling = Boiling {
        around: boiling.around.min(boiling.boils),
        ..boiling
    };
    let curve = boiling.is_usable().then(|| boiling.curve()).flatten();
    let Some(curve) = curve else {
        return refused("its values make no liquid that boils".into());
    };
    let action = FaceAction::Convection {
        film: Coefficient::OverTemperature(curve),
        around: boiling.around.into(),
    };
    let judged = Judged {
        name: l.name.clone(),
        faces: faces.to_vec(),
        boiling,
    };
    Ok(Some((action, judged)))
}

/// The warmest place of `faces` with `temperature` at the nodes of all bodies, K.
pub(super) fn warmest_at(
    faces: &[BodyFace],
    meshed: &[&Meshed],
    temperature: &[f64],
) -> Option<f64> {
    let mut from = 0;
    let mut out: Option<f64> = None;
    for (body, own) in meshed.iter().enumerate() {
        let here = faces.iter().filter(|f| f.body == body);
        let here: Vec<BodyFace> = here.copied().collect();
        if !here.is_empty() {
            let warm = warmest_on(own, &here, from, temperature)?;
            out = Some(out.map_or(warm, |o| o.max(warm)));
        }
        from += own.nodes();
    }
    out
}

impl Judged {
    /// The warmest place of its faces with `temperature` at the nodes of all bodies, K.
    pub fn warmest(&self, meshed: &[&Meshed], temperature: &[f64]) -> Option<f64> {
        warmest_at(&self.faces, meshed, temperature)
    }

    /// What is to be said of a wall that gets as warm as `warmest`, K.
    pub fn said(&self, warmest: f64) -> String {
        let b = &self.boiling;
        let (name, most) = (&self.name, 1e-3 * b.critical());
        let part = b.bubbles(warmest) / b.critical();
        let (at, limit) = (warmest - ZERO, b.limit() - ZERO);
        match part {
            p if p >= 1.0 => format!(
                "Warning: {name}: the bubbles would have to take {p:.1} times the {most:.0} kW/m² \
                 they can. A film of vapour lies on the wall from {limit:.0} °C on, and it gets \
                 far hotter than the {at:.0} °C told here"
            ),
            p if p >= NEAR => format!(
                "Warning: {name}: the bubbles take {:.0} % of the {most:.0} kW/m² they can at \
                 most; the formula may be off by a quarter, so leave more room",
                100.0 * p
            ),
            p if p > 0.0 => format!(
                "{name}: the liquid boils on a wall of up to {at:.1} °C; the bubbles take {:.0} % \
                 of the {most:.0} kW/m² they can at most",
                100.0 * p
            ),
            _ => format!(
                "{name}: the wall stays below the {:.1} °C at which the liquid boils",
                b.boils - ZERO
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn water_is_taken_where_it_boils() {
        let (t, l) = water(101_325.0).unwrap();
        assert!((t - 373.12).abs() < 0.05);
        assert!((l.viscosity / 2.82e-4 - 1.0).abs() < 1e-3);
        let (t, l) = water(1e6).unwrap();
        assert!((t - 453.03).abs() < 0.1, "{t}");
        assert!((l.vapour / 5.145 - 1.0).abs() < 0.01, "{}", l.vapour);
    }
}

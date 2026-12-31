// SPDX-License-Identifier: AGPL-3.0-or-later
//! The values of a material a study of heat reads, over temperature
//! (docs/design/heat.md).

use crate::analysis_sensors::ZERO_CELSIUS;
use crate::material::Material;
use glam::DMat3;
use kangal_analysis::heat::{Conductivity, Curve, HeatMaterial, Melting};
use kangal_analysis::AnalysisError;
use kangal_matdata::{Property, ROOM_TEMPERATURE};

const NO_CONDUCTIVITY: AnalysisError =
    AnalysisError::BadInput("the thermal conductivity of a material");
const NO_CAPACITY: AnalysisError = AnalysisError::BadInput("the heat capacity of a material");

/// `m` as the engine takes it; with `over_time` also what warms it.
pub(crate) fn heat_material(m: &Material, over_time: bool) -> Result<HeatMaterial, AnalysisError> {
    let data = m.full_data();
    let along = |axis: usize| {
        curve(&data, Property::Conductivity, |t| {
            Some(data.conductivity_at(t).ok()?[axis])
        })
        .ok_or(NO_CONDUCTIVITY)
    };
    let conductivity = if data.is_directional(Property::Conductivity) {
        let axes = DMat3::IDENTITY.to_cols_array_2d();
        Conductivity::Along {
            axes,
            values: [along(0)?, along(1)?, along(2)?],
        }
    } else {
        Conductivity::Same(along(0)?)
    };
    // mJ/(kg·K) times kg/mm³.
    let density = m.density_per_mm3();
    let capacity = curve(&data, Property::HeatCapacity, |t| {
        Some(data.heat_capacity_at(t).ok()? * density)
    });
    if over_time && capacity.is_none() {
        return Err(NO_CAPACITY);
    }
    let own = HeatMaterial {
        conductivity,
        capacity,
    };
    Ok(match melting(m).filter(|_| over_time) {
        Some(melting) => own.clone().with_melting(melting).unwrap_or(own),
        None => own,
    })
}

/// A pure metal melts at one temperature; its heat is spread over this much,
/// K.
const AT_ONCE: f64 = 1.0;

/// How `m` melts, when it says at what temperature and with what heat.
fn melting(m: &Material) -> Option<Melting> {
    let data = m.full_data();
    let latent = data.latent_heat().ok()?;
    let (begins, ends) = data.melting_range().ok()?;
    let short = (AT_ONCE - (ends - begins)).max(0.0) / 2.0;
    Some(Melting {
        begins: begins - short,
        ends: ends + short,
        heat: latent * m.density_per_mm3(),
    })
}

/// What to know when `m` gets as warm as `kelvin` and melts: that it does,
/// and whether its heat of melting is counted.
pub(super) fn melting_note(m: &Material, kelvin: f64, over_time: bool) -> Option<String> {
    let (begins, _) = m.full_data().melting_range().ok()?;
    if kelvin <= begins {
        return None;
    }
    let celsius = begins - ZERO_CELSIUS;
    let name = &m.name;
    Some(match (over_time, melting(m)) {
        (true, Some(_)) => {
            format!("{name} melts from {celsius:.0} \u{b0}C on; the heat of melting is counted")
        }
        (true, None) => format!(
            "{name} melts from {celsius:.0} \u{b0}C on, but its latent heat is not given: \
             the heat of melting is not counted"
        ),
        _ => format!("{name} melts from {celsius:.0} \u{b0}C on"),
    })
}

/// The electrical conductivity of `m` over its temperature, S/mm; `None`
/// when the material has no resistivity: it does not conduct.
pub(super) fn electric(m: &Material) -> Option<Curve> {
    /// Straight in the resistivity is not straight in its reciprocal.
    const BETWEEN: usize = 8;
    /// Ω·mm: from here on a body carries no current worth its heat.
    const INSULATES: f64 = 1e9;
    let data = m.full_data();
    let at = |t: f64| Some(1.0 / data.resistivity_at(t).ok()?);
    if at(ROOM_TEMPERATURE).is_some_and(|k| k < 1.0 / INSULATES) {
        return None;
    }
    let given = data.points_of(Property::Resistivity);
    if given.len() < 2 {
        return Some(Curve::constant(at(ROOM_TEMPERATURE)?));
    }
    let parts = given.windows(2).flat_map(|w| {
        let step = (w[1] - w[0]) / BETWEEN as f64;
        (0..BETWEEN).map(move |i| w[0] + i as f64 * step)
    });
    let points = parts.chain(given.last().copied());
    let points = points.map(|t| Some([t, at(t)?]));
    Curve::new(points.collect::<Option<Vec<_>>>()?)
}

/// The conductivity of a bolt along itself at `kelvin`.
pub(crate) fn along(m: &HeatMaterial, kelvin: f64) -> f64 {
    match &m.conductivity {
        Conductivity::Same(c) => c.at(kelvin),
        Conductivity::Along { values, .. } => values[2].at(kelvin),
        // The bolt is the line the three directions turn round.
        Conductivity::Round { turn, values, .. } => {
            let parts = turn.iter().zip(values);
            parts.map(|(t, c)| t[2] * t[2] * c.at(kelvin)).sum()
        }
    }
}

/// The values `at` gives at the temperatures `property` is given for.
fn curve(
    data: &kangal_matdata::Material,
    property: Property,
    at: impl Fn(f64) -> Option<f64>,
) -> Option<Curve> {
    let kelvins = data.points_of(property);
    if kelvins.len() < 2 {
        return Some(Curve::constant(at(ROOM_TEMPERATURE)?));
    }
    let points = kelvins.into_iter().map(|t| Some([t, at(t)?]));
    Curve::new(points.collect::<Option<Vec<_>>>()?)
}

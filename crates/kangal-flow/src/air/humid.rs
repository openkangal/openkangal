// SPDX-License-Identifier: AGPL-3.0-or-later
//! Water vapour in air. The pressure of saturation is that of the standard on the comfort of
//! rooms (ISO 7730), Antoine's form: within 0.5 % of the steam tables from 0 to 100 °C.

/// kg/kmol.
pub const MOLAR_WATER: f64 = 18.015;
pub const MOLAR_AIR: f64 = 28.964;

const A: f64 = 16.6536;
const B: f64 = 4030.183;
const C: f64 = 235.0;

/// Pressure of water vapour over water at `t` °C, Pa.
pub fn saturated(t: f64) -> f64 {
    // Below the pole of the formula there is no vapour to speak of.
    if t <= -C + 1.0 {
        return 0.0;
    }
    1000.0 * (A - B / (t + C)).exp()
}

/// The part of the mass that is vapour where it has the pressure `vapour` of `whole`, both Pa.
pub fn share_of(vapour: f64, whole: f64) -> f64 {
    let x = (vapour / whole).clamp(0.0, 1.0);
    x * MOLAR_WATER / (x * MOLAR_WATER + (1.0 - x) * MOLAR_AIR)
}

/// The pressure of a vapour that is this part of the mass, Pa.
pub fn vapour_pressure(share: f64, whole: f64) -> f64 {
    let y = share.clamp(0.0, 1.0);
    let (water, air) = (y / MOLAR_WATER, (1.0 - y) / MOLAR_AIR);
    whole * water / (water + air)
}

/// Relative humidity, 0 to 1 and more where drops would form.
pub fn relative(share: f64, t: f64, whole: f64) -> f64 {
    vapour_pressure(share, whole) / saturated(t).max(f64::MIN_POSITIVE)
}

/// kg of vapour for each kg of dry air, with the vapour at this pressure, Pa.
pub fn moisture(vapour: f64, whole: f64) -> f64 {
    MOLAR_WATER / MOLAR_AIR * vapour / (whole - vapour)
}

/// Where vapour of this pressure begins to settle, °C; `None`: there is none.
pub fn dew_point(vapour: f64) -> Option<f64> {
    (vapour > 0.0).then(|| B / (A - (vapour / 1000.0).ln()) - C)
}

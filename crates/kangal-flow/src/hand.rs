// SPDX-License-Identifier: AGPL-3.0-or-later
//! What an engineer checks a flow with: public formulas, each with its source
//! and the range it holds in. Outside its range a formula gives `None`.
//!
//! None of them is used by the solver.

use crate::Fluid;
use std::f64::consts::PI;

/// `density * speed * size / viscosity`
pub fn reynolds(fluid: &Fluid, speed: f64, size: f64) -> f64 {
    fluid.density * speed.abs() * size / fluid.viscosity
}

/// Friction factor of a round pipe (Darcy): `64 / Re` below 2300, Colebrook's
/// formula above 4000, between them a straight line. `rough`: height of the
/// sand grains over the diameter.
pub fn pipe_friction(re: f64, rough: f64) -> Option<f64> {
    if !(re > 0.0 && (0.0..=0.05).contains(&rough) && re <= 1e8) {
        return None;
    }
    let laminar = |re: f64| 64.0 / re;
    let turbulent = |re: f64| {
        // Haaland's value is within 2 %; a few rounds make it exact.
        let start = -1.8 * ((rough / 3.7).powf(1.11) + 6.9 / re).log10();
        (0..20)
            .fold(start, |x, _| -2.0 * (rough / 3.7 + 2.51 * x / re).log10())
            .powi(-2)
    };
    Some(if re <= 2300.0 {
        laminar(re)
    } else if re >= 4000.0 {
        turbulent(re)
    } else {
        let t = (re - 2300.0) / 1700.0;
        laminar(2300.0) * (1.0 - t) + turbulent(4000.0) * t
    })
}

/// Loss of pressure in a straight round pipe, Pa (Darcy & Weisbach). `rough`
/// in m, as all lengths.
pub fn pipe_loss(fluid: &Fluid, speed: f64, length: f64, bore: f64, rough: f64) -> Option<f64> {
    let f = pipe_friction(reynolds(fluid, speed, bore), rough / bore)?;
    Some(f * length / bore * 0.5 * fluid.density * speed * speed)
}

/// Loss of pressure between wide parallel walls `gap` apart, Pa; laminar:
/// `12 viscosity * speed * length / gap²`.
pub fn gap_loss(fluid: &Fluid, speed: f64, length: f64, gap: f64) -> Option<f64> {
    (reynolds(fluid, speed, 2.0 * gap) <= 2300.0)
        .then(|| 12.0 * fluid.viscosity * speed * length / (gap * gap))
}

/// Loss of total pressure where a pipe widens at once, over the pressure of
/// the motion before it (Borda & Carnot). `areas`: before over after.
pub fn widening_loss(areas: f64) -> Option<f64> {
    (0.0..=1.0).contains(&areas).then(|| (1.0 - areas).powi(2))
}

/// Loss of total pressure into the branch and into the straight arm of a tee, over
/// the pressure of the motion before it: three equal round pipes, square branch,
/// sharp edges. `share`: of the flow that takes the branch. Friction of the pipes is
/// not in it. A fit to measurements with air at Reynolds numbers from 60,000 to
/// 375,000 (A. Christian, thesis, Ohio State University, table B.1).
pub fn tee_loss(share: f64) -> Option<[f64; 2]> {
    let into_branch = (1.1483 * share - 0.9508) * share + 1.0;
    let straight_on = (0.8937 * share - 0.4715) * share;
    (0.0..=1.0)
        .contains(&share)
        .then_some([into_branch, straight_on])
}

/// Loss of total pressure of a fitting over the pressure of the motion: what a
/// table of valves and bends gives as K or zeta.
pub fn loss_number(fluid: &Fluid, loss: f64, speed: f64) -> f64 {
    loss / (0.5 * fluid.density * speed * speed)
}

/// Mean friction of one side of a flat plate in the stream over the pressure
/// of the motion. Laminar to 5e5: `1.328 / sqrt(Re)` (Blasius); turbulent from
/// the front edge on: `0.455 / log10(Re)^2.58` (Prandtl & Schlichting), to 1e9.
pub fn plate_friction(re: f64, turbulent: bool) -> Option<f64> {
    if turbulent {
        (1e5..=1e9)
            .contains(&re)
            .then(|| 0.455 / re.log10().powf(2.58))
    } else {
        (1e3..=5e5).contains(&re).then(|| 1.328 / re.sqrt())
    }
}

/// Drag of a ball over the pressure of the motion and its shadow: Schiller &
/// Naumann to 1000, 0.44 to 2e5, where the layer turns turbulent.
pub fn ball_drag(re: f64) -> Option<f64> {
    if !(re > 0.0 && re <= 2e5) {
        return None;
    }
    Some((24.0 / re * (1.0 + 0.15 * re.powf(0.687))).max(if re > 1000.0 { 0.44 } else { 0.0 }))
}

/// Drag of a long round rod across the stream over the pressure of the motion
/// and its shadow: `1 + 10 Re^(-2/3)` (White), from 1 to 2e5; about 10 % off.
pub fn rod_drag(re: f64) -> Option<f64> {
    (1.0..=2e5)
        .contains(&re)
        .then(|| 1.0 + 10.0 / re.powf(2.0 / 3.0))
}

/// How often eddies leave a round rod, as `frequency * diameter / speed`:
/// `0.212 - 4.5 / Re` from 50 to 150 (Roshko), `0.212 - 2.7 / Re` from 300 to
/// 2000.
pub fn rod_shedding(re: f64) -> Option<f64> {
    if (50.0..=150.0).contains(&re) {
        Some(0.212 - 4.5 / re)
    } else if (300.0..=2000.0).contains(&re) {
        Some(0.212 - 2.7 / re)
    } else {
        None
    }
}

/// Torque on both sides of a disc that turns in still fluid, N m (von Kármán;
/// Cochran): `3.87 / sqrt(Re)` over `density w² R⁵ / 2`, laminar to 3e5.
pub fn disc_torque(fluid: &Fluid, rate: f64, radius: f64) -> Option<f64> {
    let re = reynolds(fluid, rate * radius, radius);
    (re > 0.0 && re <= 3e5)
        .then(|| 3.87 / re.sqrt() * 0.5 * fluid.density * rate * rate * radius.powi(5))
}

/// What the wall of a round pipe is held at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    Temperature,
    Flux,
}

/// Heat between pipe and fluid as `film * bore / conductivity` where the flow
/// is developed: laminar 3.66 and 4.36, turbulent Gnielinski's formula from
/// 4000 to 5e6.
pub fn pipe_nusselt(re: f64, prandtl: f64, held: Held) -> Option<f64> {
    if re > 0.0 && re <= 2300.0 {
        return Some(match held {
            Held::Temperature => 3.657,
            Held::Flux => 4.364,
        });
    }
    if !(4000.0..=5e6).contains(&re) || !(0.5..=2000.0).contains(&prandtl) {
        return None;
    }
    let f = pipe_friction(re, 0.0)? / 8.0;
    Some(f * (re - 1000.0) * prandtl / (1.0 + 12.7 * f.sqrt() * (prandtl.powf(2.0 / 3.0) - 1.0)))
}

/// The same for wide parallel walls, over twice the gap: 7.541 and 8.235.
pub fn gap_nusselt(held: Held) -> f64 {
    match held {
        Held::Temperature => 7.541,
        Held::Flux => 8.235,
    }
}

/// Above it the laws of the turbulent plate were not measured: oils.
const PLATE_PRANDTL: f64 = 60.0;

/// Mean over a flat plate: laminar `0.664 Re^½ Pr^⅓` to 5e5, turbulent
/// `0.037 Re^0.8 Pr^⅓` to 1e7 and for Prandtl numbers up to 60.
pub fn plate_nusselt(re: f64, prandtl: f64, turbulent: bool) -> Option<f64> {
    if prandtl < 0.6 {
        return None;
    }
    if turbulent {
        (prandtl <= PLATE_PRANDTL && (5e5..=1e7).contains(&re))
            .then(|| 0.037 * re.powf(0.8) * prandtl.cbrt())
    } else {
        (1e3..=5e5)
            .contains(&re)
            .then(|| 0.664 * re.sqrt() * prandtl.cbrt())
    }
}

/// The same where the layer starts even and turns turbulent at 5e5:
/// `(0.037 Re^0.8 - 871) Pr^⅓` to 1e7, for the same fluids.
pub fn plate_tripped_nusselt(re: f64, prandtl: f64) -> Option<f64> {
    ((0.6..=PLATE_PRANDTL).contains(&prandtl) && (5e5..=1e7).contains(&re))
        .then(|| (0.037 * re.powf(0.8) - 871.0) * prandtl.cbrt())
}

/// Mean over a ball in a stream (S. Whitaker, AIChE Journal 18, 1972, 361).
/// The numbers are those of the fluid at its own temperature; `thins`: its
/// viscosity there over that at the face. Measured from 1 to 3.2; below, where
/// the fluid at the face is the thicker one, the same power is taken on down
/// to 0.5, which is ours.
pub fn ball_nusselt(re: f64, prandtl: f64, thins: f64) -> Option<f64> {
    let known = (3.5..=7.6e4).contains(&re)
        && (0.7..=380.0).contains(&prandtl)
        && (0.5..=3.2).contains(&thins);
    known.then(|| {
        let stirs = 0.4 * re.sqrt() + 0.06 * re.powf(2.0 / 3.0);
        2.0 + stirs * prandtl.powf(0.4) * thins.powf(0.25)
    })
}

/// Mean over a round rod across the stream (Churchill & Bernstein).
pub fn rod_nusselt(re: f64, prandtl: f64) -> Option<f64> {
    (re * prandtl > 0.2 && re <= 1e7).then(|| {
        let pr = (1.0 + (0.4 / prandtl).powf(2.0 / 3.0)).powf(0.25);
        0.3 + 0.62 * re.sqrt() * prandtl.cbrt() / pr
            * (1.0 + (re / 282_000.0).powf(0.625)).powf(0.8)
    })
}

/// Mean over an upright warm plate in still fluid (Churchill & Chu).
/// `rayleigh`: with the height of the plate.
pub fn upright_plate_nusselt(rayleigh: f64, prandtl: f64) -> Option<f64> {
    (rayleigh > 0.0 && rayleigh <= 1e12).then(|| {
        let pr = (1.0 + (0.492 / prandtl).powf(9.0 / 16.0)).powf(8.0 / 27.0);
        (0.825 + 0.387 * rayleigh.powf(1.0 / 6.0) / pr).powi(2)
    })
}

/// How much warmer the fluid leaves than it enters, K, for this heat, W, and
/// volume, m³/s.
pub fn warming(fluid: &Fluid, heat: f64, volume_flow: f64) -> f64 {
    heat / (fluid.density * fluid.heat_capacity * volume_flow)
}

/// Mean speed of this volume per second in a round pipe, m/s.
pub fn pipe_speed(volume_flow: f64, bore: f64) -> f64 {
    volume_flow / (0.25 * PI * bore * bore)
}

/// How far from the wall the middle of the first cell should be for this
/// distance in wall units, m, in a flow of this speed over this length
/// (friction of the turbulent plate, `0.026 / Re^(1/7)` at a place).
pub fn first_cell(fluid: &Fluid, speed: f64, length: f64, y_plus: f64) -> f64 {
    let friction = 0.026 / reynolds(fluid, speed, length).powf(1.0 / 7.0);
    let star = speed * (0.5 * friction).sqrt();
    y_plus * fluid.viscosity / (fluid.density * star)
}

/// The friction velocity in a smooth round bore, m/s: the root of the stress at the wall over
/// the density.
pub fn bore_star(fluid: &Fluid, speed: f64, bore: f64) -> Option<f64> {
    let f = pipe_friction(reynolds(fluid, speed, bore), 0.0)?;
    Some(speed * (f / 8.0).sqrt())
}

/// The same on a plate, `x` m behind its front edge: `0.664 / sqrt(Re)` for a laminar layer
/// (Blasius), `0.0594 / Re^(1/5)` for a turbulent one.
pub fn plate_star(fluid: &Fluid, speed: f64, x: f64, turbulent: bool) -> Option<f64> {
    let re = reynolds(fluid, speed, x);
    if !(re > 0.0 && re.is_finite()) {
        return None;
    }
    let friction = match turbulent {
        true => 0.0594 / re.powf(0.2),
        false => 0.664 / re.sqrt(),
    };
    Some(speed * (0.5 * friction).sqrt())
}

/// How thick the layer is there that the friction slows down, m.
pub fn plate_layer(fluid: &Fluid, speed: f64, x: f64, turbulent: bool) -> Option<f64> {
    let re = reynolds(fluid, speed, x);
    (re > 0.0 && re.is_finite()).then(|| match turbulent {
        true => 0.382 * x / re.powf(0.2),
        false => 4.91 * x / re.sqrt(),
    })
}

#[cfg(test)]
#[path = "hand_tests.rs"]
mod tests;

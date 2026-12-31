// SPDX-License-Identifier: AGPL-3.0-or-later
//! The refrigerant R134a from one function of density and temperature, after R. Tillner-Roth
//! and H. D. Baehr, J. Phys. Chem. Ref. Data 23 (1994). Its boiling line is found from equal
//! pressure and equal Gibbs energy of both phases, once, and read from a table.
//!
//! Viscosity, conduction of heat and surface tension on the boiling line: points of the
//! NIST Chemistry WebBook, SRD 69. Beside the line a liquid has those of its temperature; a
//! vapour that is warmer grows thicker with its temperature and leads heat with its square,
//! a choice of our own.

use super::{Edges, Phase};
use std::sync::OnceLock;

/// J/(kg K); K and kg/m³ the function is told by.
const R: f64 = 8.314_471 / 0.102_032;
const WARM: f64 = 374.18;
const DENSE: f64 = 4978.830_171 * 0.102_032;
/// The table of the boiling line ends five kelvins below the critical point.
const LINE: [f64; 2] = [200.0, 369.0];
/// The coldest and the hottest the function is used for, K.
pub(super) const TEMPERATURES: [f64; 2] = [200.0, 455.0];
const STEPS: usize = 256;

/// Of the ideal gas: a constant, by 1/T, by its logarithm, and two powers.
const IDEAL: [f64; 3] = [-1.019_535, 9.047_135, -1.629_789];
const IDEAL_POWERS: [(f64, f64); 2] = [(-9.723_916, -0.5), (-3.927_17, -0.75)];

/// `n d^i t^j exp(-d^l)`: n, j, i, l.
const TERMS: [(f64, f64, i32, i32); 21] = [
    (0.055_868_17, -0.5, 2, 0),
    (0.498_223, 0.0, 1, 0),
    (0.024_586_98, 0.0, 3, 0),
    (0.000_857_014_5, 0.0, 6, 0),
    (0.000_478_858_4, 1.5, 6, 0),
    (-1.800_808, 1.5, 1, 0),
    (0.267_164_1, 2.0, 1, 0),
    (-0.047_816_52, 2.0, 2, 0),
    (0.014_239_87, 1.0, 5, 1),
    (0.332_406_2, 3.0, 2, 1),
    (-0.007_485_907, 5.0, 2, 1),
    (0.000_101_726_3, 1.0, 4, 2),
    (-0.518_456_7, 5.0, 1, 2),
    (-0.086_922_88, 5.0, 4, 2),
    (0.205_714_4, 6.0, 1, 2),
    (-0.005_000_457, 10.0, 2, 2),
    (0.000_460_326_2, 10.0, 4, 2),
    (-0.003_497_836, 10.0, 1, 3),
    (0.006_995_038, 18.0, 5, 3),
    (-0.014_521_84, 22.0, 3, 3),
    (-0.000_128_545_8, 50.0, 10, 4),
];

/// The Helmholtz energy over R T, each slope times its variable: by density once and twice,
/// by temperature once and twice, by both.
struct Energy {
    own: f64,
    d: f64,
    dd: f64,
    t: f64,
    tt: f64,
    dt: f64,
    /// The part of the ideal gas alone: own, t, tt.
    ideal: [f64; 3],
}

fn energy(density: f64, temperature: f64) -> Energy {
    let (d, t) = (density / DENSE, WARM / temperature);
    let [a, b, c] = IDEAL;
    let mut ideal = [d.ln() + a + b * t + c * t.ln(), b * t + c, -c];
    for (n, e) in IDEAL_POWERS {
        let y = n * t.powf(e);
        ideal[0] += y;
        ideal[1] += e * y;
        ideal[2] += e * (e - 1.0) * y;
    }
    let mut out = Energy {
        own: 0.0,
        d: 0.0,
        dd: 0.0,
        t: 0.0,
        tt: 0.0,
        dt: 0.0,
        ideal,
    };
    let warm = t.ln();
    for &(n, j, i, l) in &TERMS {
        let c = if l > 0 { d.powi(l) } else { 0.0 };
        let y = n * d.powi(i) * (j * warm - c).exp();
        let l = f64::from(l);
        let k = f64::from(i) - l * c;
        out.own += y;
        out.d += y * k;
        out.dd += y * (k * (k - 1.0) - l * l * c);
        out.t += y * j;
        out.tt += y * j * (j - 1.0);
        out.dt += y * k * j;
    }
    out
}

/// Pressure, Pa, and its slope with the density.
fn pressure(density: f64, t: f64) -> (f64, f64) {
    let e = energy(density, t);
    (
        density * R * t * (1.0 + e.d),
        R * t * (1.0 + 2.0 * e.d + e.dd),
    )
}

/// The density at `p` and `t` next to `near`, kg/m³.
fn density(p: f64, t: f64, near: f64) -> f64 {
    let mut rho = near;
    for _ in 0..60 {
        let (q, slope) = pressure(rho, t);
        // Between the phases the pressure falls with the density: go on as if it rose.
        let part = ((p - q) / (slope.abs().max(1.0) * rho)).clamp(-0.3, 0.3);
        rho *= part.exp();
        if part.abs() < 1e-12 {
            break;
        }
    }
    rho
}

fn told(rho: f64, t: f64) -> Phase {
    let e = energy(rho, t);
    let [own, by_t, by_tt] = e.ideal;
    let push = 1.0 + e.d - e.dt;
    Phase {
        temperature: t,
        volume: 1.0 / rho,
        enthalpy: R * t * (1.0 + by_t + e.t + e.d),
        entropy: R * (by_t + e.t - own - e.own),
        heat: R * (push * push / (1.0 + 2.0 * e.d + e.dd) - by_tt - e.tt),
    }
}

/// The phase at `p` and `t` that `near` belongs to.
pub(super) fn phase(p: f64, t: f64, near: &Phase) -> Phase {
    let guess = 1.0 / near.volume;
    // A vapour thins as it warms; a liquid hardly does.
    let guess = match guess < DENSE {
        true => guess * near.temperature / t,
        false => guess,
    };
    told(density(p, t, guess), t)
}

/// Pressure and both densities where it boils at `t`, from those of a neighbour.
fn boil(t: f64, [mut p, mut liquid, mut vapour]: [f64; 3]) -> [f64; 3] {
    let gibbs = |rho: f64| {
        let e = energy(rho, t);
        R * t * (e.ideal[0] + e.own + 1.0 + e.d)
    };
    for _ in 0..60 {
        liquid = density(p, t, liquid);
        vapour = density(p, t, vapour);
        let off = gibbs(liquid) - gibbs(vapour);
        let step = -off / (1.0 / liquid - 1.0 / vapour);
        p += step.clamp(-0.5 * p, 0.5 * p);
        if step.abs() < 1e-11 * p {
            break;
        }
    }
    [p, liquid, vapour]
}

/// The boiling line at even steps of the logarithm of the pressure.
struct Line {
    /// Of the lowest pressure, and the step.
    first: f64,
    step: f64,
    all: Vec<[Phase; 2]>,
}

fn line() -> &'static Line {
    static MADE: OnceLock<Line> = OnceLock::new();
    MADE.get_or_init(|| {
        let start = |t: f64, p: f64, liquid: f64| boil(t, [p, liquid, p / (R * t)]);
        let low = start(LINE[0], 6313.0, 1510.0);
        let high = boil(LINE[1], [3.6534e6, 758.7, 278.6]);
        let first = low[0].ln();
        let step = (high[0].ln() - first) / STEPS as f64;
        let (mut at, mut t) = (low, LINE[0]);
        let mut all = vec![[told(low[1], t), told(low[2], t)]];
        for k in 1..=STEPS {
            let wanted = first + step * k as f64;
            for _ in 0..20 {
                let [a, b] = [told(at[1], t), told(at[2], t)];
                // The law of Clausius and Clapeyron.
                let rises = (b.enthalpy - a.enthalpy) / (t * (b.volume - a.volume) * at[0]);
                let off = (wanted - at[0].ln()) / rises;
                t += off;
                at = boil(t, at);
                if off.abs() < 1e-9 {
                    break;
                }
            }
            all.push([told(at[1], t), told(at[2], t)]);
        }
        Line { first, step, all }
    })
}

pub(super) fn pressures() -> [f64; 2] {
    let l = line();
    [l.first, l.first + l.step * STEPS as f64].map(f64::exp)
}

/// Through four neighbours of the table, the outer ones at its ends.
fn between(p: f64, side: usize, of: fn(&Phase) -> f64) -> f64 {
    let l = line();
    let place = ((p.ln() - l.first) / l.step).clamp(0.0, STEPS as f64);
    let i = (place as usize).clamp(1, STEPS - 2) - 1;
    let x = place - i as f64;
    let y = |k: usize| of(&l.all[i + k][side]);
    let [a, b, c, d] = [x, x - 1.0, x - 2.0, x - 3.0];
    -b * c * d / 6.0 * y(0) + a * c * d / 2.0 * y(1) - a * b * d / 2.0 * y(2)
        + a * b * c / 6.0 * y(3)
}

pub(super) fn edges(p: f64) -> Edges {
    let side = |side: usize| Phase {
        temperature: between(p, 0, |f| f.temperature),
        volume: between(p, side, |f| f.volume.ln()).exp(),
        enthalpy: between(p, side, |f| f.enthalpy),
        entropy: between(p, side, |f| f.entropy),
        heat: between(p, side, |f| f.heat),
    };
    Edges {
        liquid: side(0),
        vapour: side(1),
        boils: true,
    }
}

pub(super) fn boils_under(t: f64) -> Option<f64> {
    if !(LINE[0]..=LINE[1]).contains(&t) {
        return None;
    }
    let l = line();
    let after = l.all.partition_point(|s| s[0].temperature < t);
    let near = &l.all[after.min(STEPS)];
    let p = (l.first + l.step * after.min(STEPS) as f64).exp();
    Some(boil(t, [p, 1.0 / near[0].volume, 1.0 / near[1].volume])[0])
}

/// K; of the liquid µPa s and W/(m K); of the vapour the same; N/m.
const MOVES: [[f64; 6]; 10] = [
    [201.67, 835.71, 0.126_85, 8.0791, 0.005_631_6, 0.022_195],
    [240.65, 416.15, 0.106_96, 9.5446, 0.008_785_3, 0.016_153],
    [259.92, 316.90, 0.097_958, 10.245, 0.010_383, 0.013_312],
    [279.98, 244.40, 0.089_003, 10.979, 0.012_117, 0.010_477],
    [300.05, 190.33, 0.080_318, 11.773, 0.014_017, 0.007_782_5],
    [320.05, 147.70, 0.071_761, 12.737, 0.016_309, 0.005_269_9],
    [339.94, 111.91, 0.063_101, 14.158, 0.019_698, 0.002_985_8],
    [350.03, 95.041, 0.058_567, 15.304, 0.022_536, 0.001_936_8],
    [359.96, 78.222, 0.054_081, 17.130, 0.027_336, 0.001_005_2],
    [370.00, 57.956, 0.051_767, 21.336, 0.040_137, 0.000_221_31],
];

/// Column `of` at `t`: its logarithm goes straight between the points, and on past the first.
fn on_line(t: f64, of: usize) -> f64 {
    let after = MOVES.partition_point(|r| r[0] < t);
    let i = after.clamp(1, MOVES.len() - 1);
    let (a, b) = (&MOVES[i - 1], &MOVES[i]);
    let x = (t.min(MOVES[MOVES.len() - 1][0]) - a[0]) / (b[0] - a[0]);
    a[of] * (b[of] / a[of]).powf(x)
}

pub(super) fn moves(at: &Phase, liquid: bool) -> [f64; 2] {
    let t = at.temperature;
    if liquid {
        return [1e-6 * on_line(t, 1), on_line(t, 2)];
    }
    // The boiling point of this vapour, had it stayed what it is while it cooled: where the
    // line is as dense as it, or as warm.
    let l = line();
    let thinner = |s: &[Phase; 2]| (s[1].volume * t / (at.volume * s[1].temperature)).ln();
    let i = l.all.partition_point(|s| thinner(s) > 0.0).clamp(1, STEPS);
    let [a, b] = [&l.all[i - 1], &l.all[i]];
    let x = (thinner(a) / (thinner(a) - thinner(b))).clamp(0.0, 1.0);
    let from = a[1].temperature + x * (b[1].temperature - a[1].temperature);
    let from = from.min(t);
    let warmer = t / from;
    [
        1e-6 * on_line(from, 3) * warmer,
        on_line(from, 4) * warmer * warmer,
    ]
}

pub(super) fn tension(t: f64) -> f64 {
    on_line(t, 5)
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! A first layout of a machine from what it has to do: torque, speed,
//! voltage and size. By the formulas of the textbooks (J. Pyrhönen, T.
//! Jokinen, V. Hrabovcová, Design of Rotating Electrical Machines, ch. 3 and
//! 7; the gap under slots after F. W. Carter, Electrician 47 (1901) 925).
//! Magnets on the surface of a rotor inside. It is where a design begins:
//! the field study says what it really does.

mod shape;

pub use shape::{Drawn, Edge, Role};

use crate::field::PHASES;
use crate::winding::Winding;
use crate::MachineError;
use kangal_electro::MU_0;
use std::f64::consts::{FRAC_PI_2, PI, SQRT_2, TAU};

/// What is wanted. mm, V·s/mm², A/mm².
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wishes {
    /// N·m, over time.
    pub torque: f64,
    /// 1/min, at which that torque is still there.
    pub speed: f64,
    /// Steady, of the supply.
    pub voltage: f64,
    /// The outside of the stator; `None`: found.
    pub outside: Option<f64>,
    /// The iron at most.
    pub longest: Option<f64>,
    pub gap: f64,
    /// Effective, in the metal.
    pub density: f64,
    /// The part of the conductors as drawn that is metal.
    pub filled: f64,
    pub remanence: f64,
    pub permeability: f64,
    /// Found when `None`.
    pub pairs: Option<usize>,
    pub slots: Option<usize>,
}

/// Flux densities the iron is laid out for: teeth and yokes.
const IN_TOOTH: f64 = 1.5e-6;
const IN_YOKE: f64 = 1.3e-6;
/// The part of a stack that is iron.
const STACKED: f64 = 0.97;
/// Of the flux of a magnet this part reaches the stator.
const REACHES: f64 = 0.95;
/// Of the way round, magnet.
const COVERED: f64 = 0.85;
/// Hz: above it thin wires and thin sheets are needed.
const FASTEST: f64 = 600.0;
/// Of the voltage of the supply, what is left for the machine.
const USED: f64 = 0.95;
/// Shear stress in the shaft, N/mm².
const SHAFT: f64 = 25.0;
/// Ohm mm, of copper at 80 °C.
const COPPER: f64 = 2.1e-5;
/// W/kg at 1.5 T and 50 Hz, and kg/mm³.
const STEEL: [f64; 2] = [2.7, 7.65e-6];
/// The iron at most over the outside, when nothing is said of either.
const SLIM: f64 = 0.7;

#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub pairs: usize,
    pub slots: usize,
    /// Slots from side to side of a coil.
    pub span: usize,
    pub factor: f64,
    /// Radii: inside of the rotor, under and over the magnets.
    pub turning: [f64; 3],
    /// Radii: bore, top and bottom of the slots, outside.
    pub standing: [f64; 4],
    /// Of the way round, magnet.
    pub covered: f64,
    pub tooth: f64,
    pub opening: f64,
    /// Between conductors and iron.
    pub liner: f64,
    /// The coil sides lie beside each other: coils about one tooth.
    pub is_beside: bool,
    pub long: f64,
    /// Conductors in a slot, and branches side by side.
    pub in_slot: usize,
    pub paths: usize,
    /// Of a phase, effective.
    pub current: f64,
    /// Expected: V·s peak of a phase; H of a phase; W; 1.
    pub linkage: f64,
    pub inductance: f64,
    pub copper: f64,
    pub iron: f64,
    pub efficiency: f64,
}

fn gcd(a: usize, b: usize) -> usize {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}

/// Up to the next step of `by`.
fn up(v: f64, by: f64) -> f64 {
    (v / by - 1e-9).ceil() * by
}

/// The slots and poles tried: every third number of slots with a good
/// winding of coils about one tooth, or one, two or three slots for each pole
/// and phase.
fn pairings(w: &Wishes) -> Vec<(usize, usize, Winding)> {
    let most = (60.0 * FASTEST / w.speed).floor().max(1.0) as usize;
    let mut out = Vec::new();
    let pairs = match w.pairs {
        Some(p) => p..=p,
        None => 1..=most.min(25),
    };
    for p in pairs {
        for q in (3..=144).step_by(3) {
            if w.slots.is_some_and(|own| own != q) {
                continue;
            }
            let each = q as f64 / (6 * p) as f64;
            let is_toothed = (0.25..=0.5).contains(&each);
            let is_spread = [1.0, 2.0, 3.0].contains(&each);
            // Without a partner across, the rotor is pulled to one side.
            let is_even = gcd(q, 2 * p) >= 2;
            let asked = w.slots.is_some() && w.pairs.is_some();
            if !(asked || is_even && (is_toothed || is_spread)) {
                continue;
            }
            let Ok(winding) = Winding::new(q, p, None, true) else {
                continue;
            };
            if asked || winding.factor(1) > 0.86 {
                out.push((p, q, winding));
            }
        }
    }
    out
}

struct Sized {
    layout: Layout,
    heat: f64,
}

/// The layout with outside radius `rs` and bore radius `bore`; `None` when
/// something does not fit.
fn sized(
    w: &Wishes,
    (p, q, winding): &(usize, usize, Winding),
    rs: f64,
    bore: f64,
) -> Option<Sized> {
    let (pairs, slots) = (*p as f64, *q as f64);
    let factor = winding.factor(1);
    let step = TAU * bore / slots;
    let pole = PI * bore / pairs;
    let opening = (0.2 * step).clamp(1.2, 4.0).min(0.4 * step);
    // Slots make the gap seem longer.
    let wide = opening / w.gap;
    let seen = w.gap * step / (step - wide / (5.0 + wide) * opening);
    let magnet = (4.0 * w.gap).clamp(1.5, 0.35 * pole.max(5.0));
    let over = bore - w.gap;
    let under = over - magnet;
    // Between two circles the flux thins out towards the larger one.
    let middle = (over - 0.5 * magnet) / bore;
    let flux = REACHES * w.remanence * middle / (middle + w.permeability * seen / magnet);
    let first = 4.0 / PI * flux * (0.5 * PI * COVERED).sin();
    let tooth = flux * step / (IN_TOOTH * STACKED);
    // Half the flux of a pole goes each way.
    let yoke = (0.5 * COVERED * pole * flux / (IN_YOKE * STACKED)).max(2.0);
    let tip = (0.06 * step).clamp(0.8, 3.0);
    let bore_of_rotor = under - yoke;
    let shaft = 0.5 * (16.0 * 1000.0 * w.torque / (PI * SHAFT)).cbrt();
    let mut l = Layout {
        pairs: *p,
        slots: *q,
        span: winding.span,
        factor,
        turning: [shaft.max(0.35 * bore_of_rotor), under, over],
        standing: [bore, bore + tip, rs - yoke, rs],
        covered: COVERED,
        tooth,
        opening,
        liner: 0.3,
        is_beside: winding.span == 1,
        long: 0.0,
        in_slot: 0,
        paths: 1,
        current: 0.0,
        linkage: 0.0,
        inductance: 0.0,
        copper: 0.0,
        iron: 0.0,
        efficiency: 0.0,
    };
    let depth = l.standing[2] - l.standing[1];
    let is_open = |r: f64| TAU * r / slots - tooth > opening + 2.0 * l.liner;
    let fits = shaft + 1.0 < bore_of_rotor
        && under > 2.0
        && depth > 2.0
        && depth < 0.6 * bore
        && tooth > 1.5
        && is_open(l.standing[1]);
    if !fits {
        return None;
    }
    let area = l.slot_area();
    if area < 1.0 {
        return None;
    }
    // Ampere conductors of a phase, effective, half of them each way: N I.
    let turns = area * w.filled * w.density * slots / (2 * PHASES) as f64;
    // Of one turn and one mm of length: V·s.
    let one = factor * 2.0 / PI * first * pole;
    l.long = up(w.torque / (1.5 * pairs * one * SQRT_2 * turns), 0.5).max(3.0);

    // The inductance of one turn: the gap, and across the slots.
    let across = {
        let mean = PI * (l.standing[1] + l.standing[2]) / slots - tooth;
        depth / (3.0 * mean) + tip / opening
    };
    let of_gap = 3.0 * MU_0 * 2.0 * bore * l.long * factor * factor
        / (PI * pairs * pairs * (seen + magnet / w.permeability));
    let of_slots = 12.0 * MU_0 * l.long * across / slots;
    let inductance = of_gap + of_slots;
    // The voltage goes with the turns when the ampere turns stay.
    let speed = TAU * w.speed / 60.0 * pairs;
    let linked = one * l.long;
    let each = speed * linked.hypot(inductance * SQRT_2 * turns);
    let limit = USED * w.voltage / 3.0_f64.sqrt();
    // Round the ends half a circle.
    let end = FRAC_PI_2 * TAU * 0.5 * (l.standing[1] + l.standing[2]) / slots * winding.span as f64;
    let resistive = COPPER * 2.0 * (l.long + end) * w.density;
    let wanted = limit / (each + resistive);
    // Branches side by side where the winding repeats, when one conductor in
    // series is too much.
    let mut found = None;
    for a in (1..=gcd(*q, *p)).filter(|a| gcd(*q, *p) % a == 0) {
        let sides = wanted * (2 * PHASES * a) as f64 / slots;
        let two = 2 * (sides / 2.0).floor() as usize;
        if two >= 2 {
            found = Some((a, two));
            // Fine enough to come near the voltage.
            if two >= 8 {
                break;
            }
        }
    }
    let (a, in_slot) = found?;
    let n = in_slot as f64 * slots / (2 * PHASES * a) as f64;
    l.paths = a;
    l.in_slot = in_slot;
    l.linkage = n * linked;
    l.inductance = n * n * inductance;
    l.current = w.torque / (1.5 * pairs * l.linkage * SQRT_2);

    let metal = area * w.filled * slots * (l.long + end);
    let density = l.current * in_slot as f64 / a as f64 / (area * w.filled);
    l.copper = COPPER * density * density * metal;
    let hertz = pairs * w.speed / 60.0;
    let mass = {
        let [_, top, bottom, out] = l.standing;
        let teeth = slots * tooth * (bottom - top);
        STEEL[1] * STACKED * l.long * (teeth + PI * (out * out - bottom * bottom))
    };
    // Between the currents in the sheets and the rest, which go with other
    // powers of the frequency.
    l.iron = mass * STEEL[0] * (IN_TOOTH / 1.5e-6).powi(2) * (hertz / 50.0).powf(1.4);
    let power = TAU * w.speed / 60.0 * w.torque;
    let heat = l.copper + l.iron;
    l.efficiency = power / (power + heat);
    Some(Sized { layout: l, heat })
}

/// The best for one outside radius.
fn best(w: &Wishes, all: &[(usize, usize, Winding)], rs: f64) -> Option<Layout> {
    let ratios = || (0..=30).map(|i| 0.38 + 0.015 * f64::from(i));
    let every = all
        .iter()
        .flat_map(|own| ratios().filter_map(move |x| sized(w, own, rs, x * rs)));
    // The least heat; what is long costs as much as what is warm.
    let cost = |s: &Sized| s.heat * s.layout.long.sqrt();
    let least = every.min_by(|a, b| cost(a).total_cmp(&cost(b)))?;
    Some(least.layout)
}

/// The layout with the least heat among all that do what is wanted.
pub fn layout(w: &Wishes) -> Result<Layout, MachineError> {
    let above = [
        (w.torque, "torque"),
        (w.speed, "speed"),
        (w.voltage, "voltage"),
        (w.gap, "gap"),
        (w.density, "current density"),
        (w.filled, "part of the conductors that is metal"),
        (w.remanence, "remanence"),
        (w.permeability, "permeability of the magnets"),
        (w.outside.unwrap_or(1.0), "outside diameter"),
        (w.longest.unwrap_or(1.0), "largest length"),
    ];
    for (v, name) in above {
        if !(v > 0.0 && v.is_finite()) {
            return MachineError::refuse(format!("the {name} has to be above 0"));
        }
    }
    let all = pairings(w);
    if all.is_empty() {
        return MachineError::refuse(
            "these poles and slots make no winding of three phases: leave one of them open",
        );
    }
    let fits = |l: &Layout, rs: f64| match w.longest {
        Some(most) => l.long <= most,
        None => w.outside.is_some() || l.long <= SLIM * 2.0 * rs,
    };
    if let Some(d) = w.outside {
        let found = best(w, &all, 0.5 * d).ok_or_else(|| {
            MachineError::Refused(
                "nothing fits: the machine is too small for this torque, or the voltage too low \
                 for this speed"
                    .into(),
            )
        })?;
        return match fits(&found, 0.5 * d) {
            true => Ok(found),
            false => MachineError::refuse(format!(
                "with this outside diameter the iron has to be {:.0} mm long: allow more length, \
                 a larger diameter or more current density",
                found.long
            )),
        };
    }
    // Steps of 4 %, from 20 mm to 2 m.
    let sizes = (0..118).map(|i| 10.0 * 1.04_f64.powi(i));
    for rs in sizes {
        let rs = 0.5 * up(2.0 * rs, 1.0);
        if let Some(l) = best(w, &all, rs).filter(|l| fits(l, rs)) {
            return Ok(l);
        }
    }
    MachineError::refuse(
        "no size up to 2 m does this: lower the speed or raise the voltage or the length",
    )
}

#[cfg(test)]
mod tests;

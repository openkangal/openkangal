// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the field in the gap does to the stator: the pull on every tooth over
//! time, its waves round the axis, and the pull of a rotor that stands off the
//! middle (docs/design/machines.md, "Forces for vibration and sound").

use crate::drawing::Machine;
use crate::field::{Field, State};
use kangal_electro::MU_0;
use std::f64::consts::{PI, TAU};

/// N/mm² in a J/mm³.
const NEWTON: f64 = 1e3;
/// Places looked at from slot to slot.
const PLACES: usize = 32;

/// On one tooth: away from the axis and to the left, N, and to the left about
/// the middle of its face, N mm.
pub type OnTooth = [f64; 3];

/// A pull that goes round: `size cos(order θ - wave 2ωt + phase)`. Below 0 it
/// goes against the rotor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Push {
    pub order: i32,
    /// In twice the frequency of the currents.
    pub wave: usize,
    /// N/mm², outwards.
    pub size: f64,
    pub phase: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Forces {
    /// Where the first tooth has its middle, rad; the others follow evenly.
    pub first: f64,
    /// Over half a period of the currents, then for each tooth.
    pub teeth: Vec<Vec<OnTooth>>,
    /// As the teeth pass them on, the strongest first; the steady even pull
    /// is not among them.
    pub pushes: Vec<Push>,
    /// The mean pull between the irons, N/mm².
    pub mean: f64,
    /// Of the radial flux density all round and over time, (V·s/mm²)².
    pub square: f64,
    /// Of the circle looked at, mm.
    pub radius: f64,
}

/// The waves of `values[step][place]`, both even and over whole periods.
pub fn waves(values: &[Vec<f64>], first: f64, orders: i32, most: usize) -> Vec<Push> {
    let steps = values.len();
    let places = values.first().map_or(0, Vec::len);
    if places == 0 {
        return Vec::new();
    }
    let half = (places as i32 / 2).min(orders);
    let mut out = Vec::new();
    for order in -half..=half {
        // One of two that cannot be told apart.
        if places.is_multiple_of(2) && order == -(places as i32) / 2 {
            continue;
        }
        let round: Vec<[f64; 2]> = values
            .iter()
            .map(|row| {
                let mut sum = [0.0; 2];
                for (i, v) in row.iter().enumerate() {
                    let at = first + TAU * i as f64 / places as f64;
                    let (s, c) = (f64::from(order) * at).sin_cos();
                    sum[0] += v * c;
                    sum[1] -= v * s;
                }
                sum.map(|v| v / places as f64)
            })
            .collect();
        // Below half the steps: there both ways round look alike.
        for wave in 0..steps.div_ceil(2).min(most + 1) {
            // A standing pattern is its own mirror.
            if wave == 0 && order <= 0 {
                continue;
            }
            let mut sum = [0.0; 2];
            for (j, [x, y]) in round.iter().enumerate() {
                let (s, c) = (TAU * (wave * j % steps) as f64 / steps as f64).sin_cos();
                sum[0] += x * c - y * s;
                sum[1] += x * s + y * c;
            }
            let own = sum.map(|v| 2.0 * v / steps as f64);
            out.push(Push {
                order,
                wave,
                size: own[0].hypot(own[1]),
                phase: own[1].atan2(own[0]),
            });
        }
    }
    out.sort_by(|a, b| b.size.total_cmp(&a.size));
    out
}

/// The middle of the slots nearest to 0, rad.
fn slot_at(field: &Field, slots: usize) -> f64 {
    let mut sum = [0.0; 2];
    for r in field.plan.inner.iter().chain(&field.plan.outer) {
        if r.filling.turns.iter().any(|t| *t != 0.0) {
            let (area, middle) = r.outline.area();
            let at = slots as f64 * crate::plane::angle_of(middle);
            sum[0] += area * at.cos();
            sum[1] += area * at.sin();
        }
    }
    sum[1].atan2(sum[0]) / slots as f64
}

impl Forces {
    /// `slices`: over half a period each, all of one length; `long`: of the
    /// whole iron, mm. `orders` and `most` waves are looked at.
    pub fn of(
        machine: &Machine,
        field: &Field,
        slices: &[&[State]],
        long: f64,
        orders: i32,
        most: usize,
    ) -> Forces {
        let slots = match machine.slots {
            0 => 6 * machine.pairs,
            slots => slots,
        };
        let radius = field.gap_radius();
        let step = TAU / (slots * PLACES) as f64;
        // Tooth 0 lies between the first two slots.
        let begin = if machine.slots > 0 {
            slot_at(field, slots)
        } else {
            0.0
        };
        let steps = slices.first().map_or(0, |s| s.len());
        let at: Vec<f64> = (0..slots * PLACES)
            .map(|i| begin + step * (i as f64 + 0.5))
            .collect();
        let mut out = Forces {
            first: begin + PI / slots as f64,
            teeth: vec![vec![[0.0; 3]; slots]; steps],
            radius,
            ..Forces::default()
        };
        let count = (slices.len() * steps * at.len()) as f64;
        let share = long / slices.len().max(1) as f64;
        for slice in slices {
            for (state, teeth) in slice.iter().zip(&mut out.teeth) {
                let flux = field.gap_flux(state, &at, 8 * slots);
                for (i, [radial, along]) in flux.into_iter().enumerate() {
                    out.square += radial * radial / count;
                    let pull = NEWTON * (radial * radial - along * along) / (2.0 * MU_0);
                    let drag = NEWTON * radial * along / MU_0;
                    let area = share * radius * step;
                    let tooth = &mut teeth[i / PLACES];
                    let aside = radius * step * ((i % PLACES) as f64 + 0.5 - 0.5 * PLACES as f64);
                    tooth[0] += area * pull;
                    tooth[1] += area * drag;
                    tooth[2] -= area * pull * aside;
                    out.mean += pull / count;
                }
            }
        }
        // The stator inside is pulled outwards; one outside, inwards.
        let face = long * radius * TAU / slots as f64;
        let sign = if field.plan.inner_turns { -1.0 } else { 1.0 };
        for t in out.teeth.iter_mut().flatten() {
            t[0] *= sign;
            t[1] *= sign;
            t[2] *= sign;
        }
        let rows: Vec<Vec<f64>> = (out.teeth.iter())
            .map(|r| r.iter().map(|t| t[0] / face).collect())
            .collect();
        out.pushes = waves(&rows, out.first, orders, most);
        out
    }

    /// The most a rotor is pulled aside that stands `off` mm from the middle
    /// of a gap of `gap` mm, N: its iron taken as stiff, slots and what the
    /// windings do against it left out. For two pairs of poles or more.
    pub fn pull_aside(&self, off: f64, gap: f64, long: f64) -> f64 {
        NEWTON * PI * self.radius * long * self.square / MU_0 * off / gap
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 0.9 T of order 5 forwards and 0.1 T of order 7 backwards.
    fn known(places: usize) -> Vec<Vec<f64>> {
        let steps = 12;
        let one = |j: usize, i: usize| {
            let x = PI * j as f64 / steps as f64;
            let at = TAU * i as f64 / places as f64;
            let b = 0.9e-6 * (5.0 * at - x).cos() + 0.1e-6 * (7.0 * at + x).cos();
            NEWTON * b * b / (2.0 * MU_0)
        };
        let row = |j| (0..places).map(|i| one(j, i)).collect();
        (0..steps).map(row).collect()
    }

    #[test]
    fn two_waves_of_flux_make_the_known_waves_of_force() {
        let all = waves(&known(96), 0.0, 20, 6);
        let of = |order: i32, wave: usize| {
            let own = all.iter().find(|p| (p.order, p.wave) == (order, wave));
            own.unwrap().size
        };
        assert!((of(10, 1) - 0.161_144).abs() < 1e-6);
        // Of both: 12 stands still, 2 goes backwards.
        assert!((of(12, 0) - 0.035_809_9).abs() < 1e-6);
        assert!((of(-2, 1) - 0.035_809_9).abs() < 1e-6);
        assert!(of(3, 1) < 1e-12);
    }

    /// 12 teeth see order 10 as -2.
    #[test]
    fn teeth_take_a_short_wave_for_a_long_one() {
        let all = waves(&known(12), 0.0, 20, 6);
        assert_eq!((all[0].order, all[0].wave), (-2, 1));
        assert!(all.iter().all(|p| p.order.abs() <= 6));
    }

    #[test]
    fn a_rotor_off_the_middle_is_pulled_as_known() {
        let own = Forces {
            radius: 50.0,
            square: 0.5 * 0.9e-6 * 0.9e-6,
            ..Forces::default()
        };
        let pull = own.pull_aside(0.1, 1.0, 100.0);
        assert!((pull - 506.25).abs() < 0.01, "{pull}");
    }
}

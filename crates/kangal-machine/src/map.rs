// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a machine does over its whole range: fluxes and losses computed for
//! currents of several sizes and angles, and between them by smooth curves;
//! from these the best angle, the torque a supply allows at each speed and
//! the efficiency (docs/design/machines.md, "The whole range").

use crate::losses::Sheets;
use crate::running::{Axes, Bench, Idle};
use crate::MachineError;
use std::f64::consts::{FRAC_PI_2, SQRT_2, TAU};

/// Sizes of current from nothing to the largest, and angles from the `q` axis
/// to that against the magnets.
const SIZES: usize = 5;
const ANGLES: usize = 7;
/// Places looked at for the best angle.
const TRIED: usize = 91;

/// What supplies the machine.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Supply {
    /// The largest peak of the current of a phase, A.
    pub current: f64,
    /// The largest peak of the voltage of a phase, V.
    pub voltage: f64,
}

impl Supply {
    /// From a steady voltage by an inverter that uses all of it: in a star a
    /// phase gets `U / √3`, in a delta all of it.
    pub fn of_steady(volts: f64, current: f64, is_delta: bool) -> Supply {
        let part = if is_delta { 1.0 } else { 3.0_f64.sqrt() };
        Supply {
            current,
            voltage: volts / part,
        }
    }
}

/// At one current: fluxes in V·s, heat of the iron in W for each Hz and Hz².
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Node {
    linkage: Axes,
    iron: [f64; 2],
}

/// The fluxes and losses for all currents.
#[derive(Clone, Debug)]
pub struct Map {
    pub pairs: f64,
    /// Ohm.
    pub resistance: f64,
    /// A, the largest computed.
    pub current: f64,
    /// Of the ends of the coils, H of a phase: it is in all linkages told.
    pub ends: f64,
    /// By size, then by angle.
    nodes: Vec<Node>,
}

/// One way to run it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Running {
    /// 1/min.
    pub speed: f64,
    /// N·m, made in the gap, positive as a motor.
    pub torque: f64,
    pub current: Axes,
    /// The peak voltage of a phase, V.
    pub voltage: f64,
    /// W in the windings and in the iron.
    pub copper: f64,
    pub iron: f64,
}

impl Running {
    /// W at the shaft: what the field gives less the heat of the iron, which
    /// brakes the rotor.
    pub fn power(&self) -> f64 {
        self.torque * TAU * self.speed / 60.0 - self.iron
    }

    pub fn efficiency(&self) -> f64 {
        let out = self.power();
        if out <= 0.0 {
            return 0.0;
        }
        out / (out + self.copper + self.iron)
    }

    /// The cosine between voltage and current.
    pub fn power_factor(&self) -> f64 {
        let taken = self.power() + self.copper + self.iron;
        let seen = 1.5 * self.voltage * self.current.size();
        if seen > 0.0 {
            (taken / seen).clamp(-1.0, 1.0)
        } else {
            0.0
        }
    }
}

/// The four weights of a cubic through evenly spaced values at `x` (in steps),
/// and the first of the four.
fn cubic(x: f64, count: usize) -> (usize, [f64; 4]) {
    let first = (x.floor() as isize - 1).clamp(0, count as isize - 4) as usize;
    let t = x - first as f64;
    let w = [
        -(t - 1.0) * (t - 2.0) * (t - 3.0) / 6.0,
        t * (t - 2.0) * (t - 3.0) / 2.0,
        -t * (t - 1.0) * (t - 3.0) / 2.0,
        t * (t - 1.0) * (t - 2.0) / 6.0,
    ];
    (first, w)
}

impl Map {
    /// Computes it: `steps` angles of the rotor over half a period for each
    /// current. Mirrored currents give mirrored fluxes, so braking needs none of
    /// its own.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        bench: &Bench,
        idle: &Idle,
        current: f64,
        resistance: f64,
        steps: usize,
        sheets: Option<&Sheets>,
        stopped: &(dyn Fn() -> bool + Sync),
        done: &mut dyn FnMut(usize, usize) -> bool,
    ) -> Result<Map, MachineError> {
        let mut nodes = Vec::with_capacity(SIZES * ANGLES);
        let all = 1 + (SIZES - 1) * ANGLES;
        let mut count = 0;
        for i in 0..SIZES {
            let size = current * i as f64 / (SIZES - 1) as f64;
            for k in 0..ANGLES {
                if i == 0 && k > 0 {
                    nodes.push(nodes[0]);
                    continue;
                }
                let own = Axes::ahead(size, FRAC_PI_2 * k as f64 / (ANGLES - 1) as f64);
                let at = bench.loaded(idle, own, steps, None, sheets, stopped)?;
                let iron = [0, 1].map(|n| bench.long * (at.iron.standing[n] + at.iron.turning[n]));
                nodes.push(Node {
                    linkage: at.linkage,
                    iron,
                });
                count += 1;
                if !done(count, all) {
                    return Err(MachineError::Stopped);
                }
            }
        }
        Ok(Map {
            pairs: bench.machine.pairs as f64,
            resistance,
            current,
            ends: 0.0,
            nodes,
        })
    }

    /// Flux and heat of the iron at any current up to the largest.
    fn at(&self, size: f64, advance: f64) -> Node {
        let (i, wi) = cubic(size / self.current * (SIZES - 1) as f64, SIZES);
        let (k, wk) = cubic(advance / FRAC_PI_2 * (ANGLES - 1) as f64, ANGLES);
        let mut out = Node::default();
        for (a, wa) in wi.iter().enumerate() {
            for (b, wb) in wk.iter().enumerate() {
                let (n, w) = (self.nodes[(i + a) * ANGLES + k + b], wa * wb);
                out.linkage.d += w * n.linkage.d;
                out.linkage.q += w * n.linkage.q;
                (0..2).for_each(|j| out.iron[j] += w * n.iron[j]);
            }
        }
        let own = Axes::ahead(size, advance);
        out.linkage.d += self.ends * own.d;
        out.linkage.q += self.ends * own.q;
        out.iron = out.iron.map(|p| p.max(0.0));
        out
    }

    /// How it runs with this current at this speed (1/min).
    pub fn running(&self, size: f64, advance: f64, speed: f64) -> Running {
        let n = self.at(size, advance);
        let i = Axes::ahead(size, advance);
        let hertz = self.pairs * speed / 60.0;
        let w = TAU * hertz;
        let u = Axes {
            d: self.resistance * i.d - w * n.linkage.q,
            q: self.resistance * i.q + w * n.linkage.d,
        };
        Running {
            speed,
            torque: 1.5 * self.pairs * (n.linkage.d * i.q - n.linkage.q * i.d),
            current: i,
            voltage: u.size(),
            copper: 1.5 * self.resistance * size * size,
            iron: n.iron[0] * hertz + n.iron[1] * hertz * hertz,
        }
    }

    fn angles() -> impl Iterator<Item = f64> {
        (0..TRIED).map(|k| FRAC_PI_2 * k as f64 / (TRIED - 1) as f64)
    }

    /// The angle with the most torque for a current.
    pub fn best(&self, size: f64) -> Running {
        let all = Map::angles().map(|a| self.running(size, a, 0.0));
        all.max_by(|a, b| a.torque.total_cmp(&b.torque))
            .expect("there are angles")
    }

    /// The most torque at a speed; `None` when no current keeps the voltage
    /// within its limit.
    pub fn most(&self, supply: &Supply, speed: f64) -> Option<Running> {
        let most = supply.current.min(self.current);
        let sizes = (0..=60).map(|i| most * f64::from(i) / 60.0);
        let all = sizes.flat_map(|s| Map::angles().map(move |a| (s, a)));
        all.map(|(s, a)| self.running(s, a, speed))
            .filter(|r| r.voltage <= supply.voltage)
            .max_by(|a, b| a.torque.total_cmp(&b.torque))
    }

    /// The way to make `torque` at a speed with the least heat.
    pub fn least_heat(&self, supply: &Supply, torque: f64, speed: f64) -> Option<Running> {
        let most = supply.current.min(self.current);
        Map::angles()
            .filter_map(|a| {
                if self.running(most, a, speed).torque < torque {
                    return None;
                }
                let [mut low, mut high] = [0.0, most];
                for _ in 0..30 {
                    let middle = 0.5 * (low + high);
                    if self.running(middle, a, speed).torque < torque {
                        low = middle;
                    } else {
                        high = middle;
                    }
                }
                let r = self.running(high, a, speed);
                (r.voltage <= supply.voltage).then_some(r)
            })
            .min_by(|a, b| (a.copper + a.iron).total_cmp(&(b.copper + b.iron)))
    }

    /// Up to which speed all of the torque is there, 1/min.
    pub fn corner(&self, supply: &Supply) -> f64 {
        let full = self.best(supply.current.min(self.current));
        let angle = (-full.current.d).atan2(full.current.q);
        let size = full.current.size();
        let volts = |speed: f64| self.running(size, angle, speed).voltage;
        let mut high = 100.0;
        while volts(high) < supply.voltage && high < 1e7 {
            high *= 2.0;
        }
        let mut low = 0.0;
        for _ in 0..50 {
            let middle = 0.5 * (low + high);
            if volts(middle) < supply.voltage {
                low = middle;
            } else {
                high = middle;
            }
        }
        low
    }

    /// The flux of the magnets alone, V·s, and `[L_d, L_q]` in H as flux over
    /// current at `size` A in one axis alone.
    pub fn constants(&self, size: f64) -> (f64, [f64; 2]) {
        let magnets = self.nodes[0].linkage.d;
        let size = size.clamp(1e-9, self.current);
        let (d, q) = (self.at(size, FRAC_PI_2), self.at(size, 0.0));
        let along = (magnets - d.linkage.d) / size;
        (magnets, [along, q.linkage.q / size])
    }

    /// The current that flows when the windings are joined at speed, A (peak):
    /// it cancels the flux of the magnets. `None`: more than was computed.
    pub fn when_joined(&self) -> Option<f64> {
        let flux = |size: f64| self.at(size, FRAC_PI_2).linkage.d;
        if flux(self.current) > 0.0 {
            return None;
        }
        let [mut low, mut high] = [0.0, self.current];
        for _ in 0..50 {
            let middle = 0.5 * (low + high);
            if flux(middle) > 0.0 {
                low = middle;
            } else {
                high = middle;
            }
        }
        Some(high)
    }
}

/// The peak of a current whose effective value is given.
pub fn peak(effective: f64) -> f64 {
    SQRT_2 * effective
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A machine without saturation, whose answers are known in closed form.
    fn straight(ld: f64, lq: f64) -> Map {
        let (magnets, current) = (0.1, 20.0);
        let nodes = (0..SIZES)
            .flat_map(|i| (0..ANGLES).map(move |k| (i, k)))
            .map(|(i, k)| {
                let size = current * i as f64 / (SIZES - 1) as f64;
                let a = Axes::ahead(size, FRAC_PI_2 * k as f64 / (ANGLES - 1) as f64);
                Node {
                    linkage: Axes {
                        d: magnets + ld * a.d,
                        q: lq * a.q,
                    },
                    iron: [0.1, 1e-3],
                }
            })
            .collect();
        Map {
            pairs: 4.0,
            resistance: 0.05,
            current,
            ends: 0.0,
            nodes,
        }
    }

    #[test]
    fn the_constants_come_back() {
        let m = straight(2e-3, 5e-3);
        let (magnets, [ld, lq]) = m.constants(12.0);
        assert!((magnets - 0.1).abs() < 1e-12);
        assert!((ld / 2e-3 - 1.0).abs() < 2e-2 && (lq / 5e-3 - 1.0).abs() < 2e-2);
        assert_eq!(m.when_joined(), None);
        let joined = straight(8e-3, 8e-3).when_joined().unwrap();
        assert!((joined - 12.5).abs() < 0.1, "{joined}");
    }

    /// T. M. Jahns et al., IEEE Trans. Ind. Appl. 22 (1986) 738: the best angle
    /// of a machine with two inductances.
    #[test]
    fn the_best_angle_is_that_of_the_formula() {
        let (ld, lq, i) = (2e-3, 5e-3, 20.0_f64);
        let best = straight(ld, lq).best(i);
        let d = (0.1 - (0.01 + 8.0 * (lq - ld).powi(2) * i * i).sqrt()) / (4.0 * (lq - ld));
        assert!((best.current.d - d).abs() < 0.4, "{} {d}", best.current.d);
        let q = (i * i - d * d).sqrt();
        let torque = 6.0 * (0.1 * q + (ld - lq) * d * q);
        assert!(
            (best.torque / torque - 1.0).abs() < 3e-3,
            "{} {torque}",
            best.torque
        );
    }

    #[test]
    fn beyond_the_corner_the_voltage_holds() {
        let m = straight(4e-3, 4e-3);
        let supply = Supply::of_steady(100.0, 20.0, false);
        let corner = m.corner(&supply);
        // Without reluctance: all current in q.
        let w: f64 = corner / 60.0 * TAU * 4.0;
        let u = (0.05 * 20.0 + w * 0.1).hypot(w * 0.08);
        assert!((u - supply.voltage).abs() < 0.3, "{u}");
        let below = m.most(&supply, 0.9 * corner).unwrap();
        let above = m.most(&supply, 1.6 * corner).unwrap();
        assert!((below.torque - 12.0).abs() < 0.05);
        assert!(above.torque < below.torque && above.current.d < 0.0);
        assert!(above.voltage <= supply.voltage);
        let part = m.least_heat(&supply, 5.0, 0.5 * corner).unwrap();
        assert!((part.torque - 5.0).abs() < 1e-3);
        assert!(part.efficiency() > 0.5 && part.efficiency() < 1.0);
        assert!(m.least_heat(&supply, 50.0, 100.0).is_none());
    }
}

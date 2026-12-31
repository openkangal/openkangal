// SPDX-License-Identifier: AGPL-3.0-or-later
//! Motors whose rotor carries a cage, running steadily at a slip
//! (docs/design/machines.md, "Cage motors"). Each side of the gap swings at its
//! own frequency and is computed in its own frame; the one wave of the gap that
//! goes round with the field joins them. All other waves end at the opposite
//! iron.

mod side;

use crate::field::{Field, State, PHASES};
use crate::losses::{over_iron, IronLosses, Sheets};
use crate::spread::spread;
use crate::MachineError;
use kangal_linsolve::c64;
use side::{at_first, peaks, InBars, Side, Way};
use std::f64::consts::{PI, SQRT_2, TAU};

/// Of the iron: the change of its answer that is the last one, and the part of
/// the way it is taken each time.
const SETTLED: f64 = 1e-4;
const PART: f64 = 0.6;
const ROUNDS: usize = 120;
/// Slips of a whole curve, as parts of the synchronous speed.
const SLIPS: [f64; 13] = [
    0.0, 0.005, 0.01, 0.02, 0.035, 0.06, 0.1, 0.15, 0.22, 0.33, 0.5, 0.72, 1.0,
];

/// A meshed motor with what the section does not tell.
pub struct CageBench<'a> {
    pub field: &'a Field,
    pub pairs: usize,
    /// The regions of the bars, and how many the whole rotor has.
    pub regions: &'a [u32],
    pub count: usize,
    /// Of the bars, 1/(ohm mm).
    pub conductivity: f64,
    /// Of the iron, mm.
    pub long: f64,
    /// Branches of a phase beside each other.
    pub paths: usize,
    /// Of a phase, ohm; and of the ends of its coils, H.
    pub resistance: f64,
    pub ends: f64,
    /// Of one ring from bar to bar: ohm and H.
    pub ring: [f64; 2],
    /// The peak of the voltage of a phase, V, and its frequency, Hz.
    pub voltage: f64,
    pub hertz: f64,
}

/// The motor at one slip. Peaks of a phase.
#[derive(Clone, Debug, Default)]
pub struct AtSlip {
    pub slip: f64,
    /// A, and the angle it is behind the voltage by, rad.
    pub current: f64,
    pub behind: f64,
    /// N·m in the gap, with the field when positive.
    pub torque: f64,
    /// W: in the bars, in both rings, in the winding.
    pub bars: f64,
    pub rings: f64,
    pub winding: f64,
    /// W taken from the supply; the iron is not in it.
    pub taken: f64,
    /// The largest of the bars, and of the rings, A.
    pub bar_current: f64,
    pub ring_current: f64,
    /// Both sides, in the order of the field.
    swings: [Vec<c64>; 2],
    by_triangle: Vec<(usize, f64)>,
}

impl AtSlip {
    /// The cosine between voltage and current.
    pub fn power_factor(&self) -> f64 {
        self.behind.cos()
    }
}

type Stop<'a> = &'a (dyn Fn() -> bool + Sync);

impl CageBench<'_> {
    /// Of the field, 1/min.
    pub fn synchronous(&self) -> f64 {
        60.0 * self.hertz / self.pairs as f64
    }

    /// Of the rings for one bar, ohm, at `w` rad/s in the rotor: the currents of
    /// neighbouring bars are alike but for the way round.
    fn rings(&self, w: f64) -> c64 {
        let s = (PI * self.pairs as f64 / self.count as f64).sin();
        c64::new(self.ring[0], w * self.ring[1]) / (2.0 * s * s)
    }

    fn sides(&self) -> Result<[Side; 2], MachineError> {
        let link = (self.field.ring.link(self.pairs as f64)).ok_or(MachineError::Refused(
            "the computed part does not hold whole poles".into(),
        ))?;
        let inner = self.field.plan.inner_turns;
        let bars = |turns: bool| if turns { self.regions } else { &[] };
        Ok([
            Side::new(self.field, 0, link, bars(inner))?,
            Side::new(self.field, 1, link, bars(!inner))?,
        ])
    }

    /// The motor at these slips, each by itself.
    pub fn at(&self, slips: &[f64], stopped: Stop) -> Result<Vec<AtSlip>, MachineError> {
        let sides = self.sides()?;
        spread(slips, stopped, |slip, stopped| {
            self.one(&sides, *slip, stopped)
        })
    }

    /// The whole way from the synchronous speed to standing still, and at
    /// `own`; by rising slip.
    pub fn curve(&self, own: f64, stopped: Stop) -> Result<Vec<AtSlip>, MachineError> {
        let mut slips: Vec<f64> = SLIPS.to_vec();
        slips.retain(|s| (s - own).abs() > 1e-9);
        slips.push(own);
        slips.sort_by(f64::total_cmp);
        self.at(&slips, stopped)
    }

    fn one(
        &self,
        sides: &[Side; 2],
        slip: f64,
        stopped: &dyn Fn() -> bool,
    ) -> Result<AtSlip, MachineError> {
        let f = self.field;
        let w = TAU * self.hertz;
        let way = Way {
            conductivity: self.conductivity,
            back: self.rings(slip * w) / self.long,
            w: slip * w,
        };
        let turning = usize::from(!f.plan.inner_turns);
        let standing = 1 - turning;
        let link = f.ring.link(self.pairs as f64);
        let link = link.ok_or(MachineError::Refused("no wave for the poles".into()))?;
        // One ampere in phase A, in each of its branches a part of it.
        let paths = self.paths as f64;
        let third = |k: f64| {
            let (s, c) = (TAU * k / 3.0).sin_cos();
            c64::new(c, -s) / paths
        };
        let unit: [c64; PHASES] = [third(0.0), third(1.0), third(2.0)];
        let whole = f.plan.sectors as f64 * self.long / paths;

        let mut nu = at_first(f);
        let mut swings = [Vec::new(), Vec::new()];
        let mut before = f64::INFINITY;
        for round in 0.. {
            if stopped() {
                return Err(MachineError::Stopped);
            }
            if round == ROUNDS {
                return Err(MachineError::NotSettled(before));
            }
            let s = sides[standing].solve(f, &nu, None, stopped)?;
            let r = sides[turning].solve(f, &nu, Some(&way), stopped)?;
            let driven = sides[standing].of_currents(f, &s, &unit)?;
            // What passes on both sides: P_s (1 + a_s own) - a_s cross P_r = b
            // and P_r (1 + a_r own) = a_r cross P_s.
            let over = r.answer * link.cross / (r.answer * link.own + 1.0);
            let b = sides[standing].found(&driven);
            let on_standing = b / (s.answer * link.own + 1.0 - s.answer * link.cross * over);
            let on_turning = over * on_standing;
            let from = |own: c64, other: c64| own * link.own - other * link.cross;
            let (by_s, by_r) = (from(on_standing, on_turning), from(on_turning, on_standing));
            let of_standing = driven.iter().zip(&s.of_wave).map(|(a, v)| a - v * by_s);
            let of_standing: Vec<c64> = of_standing.collect();
            let of_turning: Vec<c64> = r.of_wave.iter().map(|v| -(v * by_r)).collect();
            // The supply sets the current.
            let linked = sides[standing].linkages(f, &of_standing)[0] * whole + self.ends;
            let current = self.voltage / (linked * c64::new(0.0, w) + self.resistance);
            swings[standing] = of_standing.iter().map(|a| a * current).collect();
            swings[turning] = of_turning.iter().map(|a| a * current).collect();
            let changes = [0, 1].map(|k| sides[k].bend(f, &swings[k], &mut nu, PART));
            before = kangal_field::larger(changes[0], changes[1]);
            if !before.is_finite() {
                return Err(MachineError::Solve("the numbers broke down".into()));
            }
            if before > SETTLED {
                continue;
            }

            let [inner, outer] = [0, 1].map(|k| sides[k].found(&swings[k]));
            let pull = 0.25 * link.order * 2.0 * link.cross * (inner.conj() * outer).im;
            let pull = if f.plan.inner_turns { pull } else { -pull };
            let in_bars = match slip == 0.0 {
                true => InBars::default(),
                false => sides[turning].in_bars(f, &swings[turning], &way),
            };
            let sectors = f.plan.sectors as f64;
            let squares: f64 = in_bars.currents.iter().map(|c| c.1.norm().powi(2)).sum();
            let bar_current = in_bars.currents.iter().map(|c| c.1.norm());
            let bar_current = kangal_field::largest(bar_current);
            let size = current.norm();
            return Ok(AtSlip {
                slip,
                current: size,
                behind: -current.im.atan2(current.re),
                torque: sectors * self.long * pull,
                bars: sectors * self.long * in_bars.heat,
                rings: sectors * 0.5 * way.back.re * self.long * squares,
                winding: 1.5 * self.resistance * size * size,
                taken: 1.5 * self.voltage * current.re,
                bar_current,
                ring_current: bar_current
                    / (2.0 * (PI * self.pairs as f64 / self.count as f64).sin()),
                swings,
                by_triangle: in_bars.by_triangle,
            });
        }
        unreachable!("the rounds have an end")
    }

    fn state(&self, sides: &[Side; 2], of: &AtSlip, turn: f64) -> State {
        let mut potential = vec![0.0; self.field.unknowns];
        for (k, side) in sides.iter().enumerate() {
            let is_turning = (k == 0) == self.field.plan.inner_turns;
            let own = if is_turning { of.slip * turn } else { turn };
            side.place(&of.swings[k], own, &mut potential);
        }
        let paths = self.paths as f64;
        let phase = |k: f64| of.current / paths * (turn - of.behind - TAU * k / 3.0).cos();
        State {
            angle: (1.0 - of.slip) * turn / self.pairs as f64,
            currents: [phase(0.0), phase(1.0), phase(2.0)],
            potential,
            lowest: 0.0,
            energy: 0.0,
        }
    }

    /// The field at `count` moments over half a period of the supply.
    pub fn states(&self, of: &AtSlip, count: usize) -> Result<Vec<State>, MachineError> {
        let sides = self.sides()?;
        let at = |i: usize| PI * i as f64 / count as f64;
        Ok((0..count).map(|i| self.state(&sides, of, at(i))).collect())
    }

    /// The heat of the iron that stands: every part of it swings at the
    /// frequency of the supply. That of the rotor swings slowly and is left out.
    pub fn in_iron(&self, of: &AtSlip, sheets: &Sheets) -> Result<IronLosses, MachineError> {
        let f = self.field;
        let sides = self.sides()?;
        let two = [0.0, 0.5 * PI].map(|turn| f.flux(&self.state(&sides, of, turn)));
        let peaks = peaks(&two[0], &two[1]);
        Ok(over_iron(f, sheets, |t| {
            (!f.is_turning(t)).then(|| sheets.swinging(peaks[t]))
        }))
    }

    /// The heat of the cage in the triangles of its bars, W/mm³, that of the
    /// rings spread over them.
    pub fn in_cage<'b>(&self, of: &'b AtSlip) -> impl Iterator<Item = (usize, f64)> + 'b {
        let share = if of.bars > 0.0 {
            1.0 + of.rings / of.bars
        } else {
            1.0
        };
        of.by_triangle.iter().map(move |(t, q)| (*t, share * q))
    }
}

/// The most torque of a curve and its slip, by a parabola over the logarithm of
/// the slip; `None`: it lies at an end of the curve.
pub fn pull_out(curve: &[AtSlip]) -> Option<(f64, f64)> {
    let own: Vec<[f64; 2]> = curve
        .iter()
        .filter(|p| p.slip > 0.0)
        .map(|p| [p.slip.ln(), p.torque])
        .collect();
    let most = (0..own.len()).max_by(|a, b| own[*a][1].total_cmp(&own[*b][1]))?;
    let [a, b, c] = [most.checked_sub(1)?, most, most + 1].map(|i| own.get(i));
    let ([a, fa], [b, fb], [c, fc]) = (*a?, *b?, *c?);
    let left = (fb - fa) / (b - a);
    let bend = ((fc - fb) / (c - b) - left) / (c - a);
    if bend >= 0.0 {
        return Some((b.exp(), fb));
    }
    let at = 0.5 * (a + b) - 0.5 * left / bend;
    let torque = fa + (at - a) * (left + bend * (at - b));
    Some((at.exp(), torque))
}

/// The peak of a phase of a voltage from line to line.
pub fn of_a_phase(line: f64, is_delta: bool) -> f64 {
    let part = if is_delta { 1.0 } else { 3.0_f64.sqrt() };
    SQRT_2 * line / part
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_most_torque_lies_between_the_slips() {
        // 2 Tk / (s/sk + sk/s)
        let (sk, most) = (0.13, 40.0);
        let of = |slip: f64| AtSlip {
            slip,
            torque: if slip > 0.0 {
                2.0 * most / (slip / sk + sk / slip)
            } else {
                0.0
            },
            ..AtSlip::default()
        };
        let curve: Vec<AtSlip> = SLIPS.iter().map(|s| of(*s)).collect();
        let (slip, torque) = pull_out(&curve).unwrap();
        assert!((slip / sk - 1.0).abs() < 0.03, "{slip}");
        assert!((torque / most - 1.0).abs() < 2e-3, "{torque}");
        assert!(pull_out(&curve[..3]).is_none());
        assert!(pull_out(&[]).is_none());
    }

    /// Every part of the iron that stands swings as a sine: at 1.5 T and 50 Hz it
    /// has the loss it is named after, at 1 T and 400 Hz 16.691659 W/kg.
    #[test]
    fn iron_that_stands_has_its_named_loss() {
        use crate::losses::tests::{even, per_kilogram, rings, M270};
        let field = rings();
        let bench = CageBench {
            field: &field,
            pairs: 1,
            regions: &[],
            count: 12,
            conductivity: 1.0,
            long: 1.0,
            paths: 1,
            resistance: 1.0,
            ends: 0.0,
            ring: [0.0; 2],
            voltage: 1.0,
            hertz: 50.0,
        };
        let sides = bench.sides().unwrap();
        let of = |along: [f64; 2], across: [f64; 2], hertz: f64| {
            let two = [along, across].map(|b| even(&field, b.map(|v| 1e-6 * v)));
            let swings = sides.each_ref().map(|s| {
                let own = s.own(&two[0]).iter().zip(s.own(&two[1]));
                own.map(|(re, im)| c64::new(*re, *im)).collect()
            });
            let at = AtSlip {
                slip: 0.02,
                swings,
                ..AtSlip::default()
            };
            let found = bench.in_iron(&at, &M270).unwrap();
            assert_eq!(found.turning, [0.0; 2]);
            per_kilogram(&field, &found, false, hertz)
        };
        let near = |is: f64, wanted: f64| assert!((is / wanted - 1.0).abs() < 1e-6, "{is}");
        near(of([1.5, 0.0], [0.0; 2], 50.0), 2.7);
        near(of([0.6, 0.0], [0.8, 0.0], 400.0), 16.691_658_9);
        near(of([0.9, 1.2], [0.0; 2], 50.0), 2.7);
        // One that turns has it along both axes.
        near(of([1.5, 0.0], [0.0, 1.5], 50.0), 5.4);
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! From stress histories to a damage sum: a strength made ready to be asked
//! at every node.

use crate::curve::SnCurve;
use crate::error::FatigueError;
use crate::events::Met;
use crate::line::Line;
use crate::mean::{Limits, MeanStress};
use crate::rainflow::{closed_loop, walk, Cycle};
use crate::ratio_curves::RatioCurves;
use crate::strain::{Local, StrainLife};
use crate::strength::{Strength, StressLife};

/// The damage of one repeat of the loading.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Judged {
    pub damage: f64,
    /// Grows with the worst cycle also where nothing is damaged.
    pub severity: f64,
    /// The cycle that does most of the damage; the largest one when none
    /// does any.
    pub worst: Cycle,
    /// What the worst cycle does, count included.
    share: f64,
    /// A cycle lies above the first point of the S-N curve.
    pub above: bool,
    /// A cycle did no damage.
    pub spared: bool,
}

/// What one cycle does.
struct Outcome {
    cycles: f64,
    severity: f64,
    above: bool,
}

impl Judged {
    pub fn nothing() -> Judged {
        Judged {
            damage: 0.0,
            severity: 0.0,
            worst: Cycle::between(0.0, 0.0, 0.0),
            share: 0.0,
            above: false,
            spared: false,
        }
    }

    fn add(&mut self, cycle: Cycle, out: Outcome) {
        let share = cycle.count / out.cycles;
        self.damage += share;
        self.above |= out.above;
        self.spared |= share == 0.0;
        if (share, out.severity) > (self.share, self.severity) || self.worst.count == 0.0 {
            self.share = share;
            self.worst = cycle;
        }
        self.severity = self.severity.max(out.severity);
    }

    /// Whether this is a worse place or plane than `other`.
    pub fn beats(&self, other: &Judged) -> bool {
        // Where the mean alone breaks several, that with the largest pull.
        let pull = |j: &Judged| match j.damage.is_infinite() {
            true => j.worst.max,
            false => 0.0,
        };
        (self.damage, self.severity, pull(self)) > (other.damage, other.severity, pull(other))
    }
}

/// A strength ready to judge.
pub(crate) enum Judge {
    /// A fully reversed curve; every cycle is turned into a reversed one.
    Reversed {
        line: Line,
        mean: MeanStress,
        limits: Limits,
    },
    Ratios(RatioCurves),
    Strain(StrainLife),
}

impl Judge {
    /// `shear`: the part of the normal stress when planes are judged by their
    /// shear; it takes the place of the mean stress correction.
    pub fn new(strength: &Strength, shear: Option<f64>) -> Result<Judge, FatigueError> {
        match strength {
            Strength::Stress(s) => Self::of_stress(s, shear),
            Strength::Strain(_) if shear.is_some() => Err(FatigueError::Together(
                "strain life works with a normal stress or the von Mises stress, not with the shear of a plane",
            )),
            Strength::Strain(s) => {
                s.check()?;
                Ok(Judge::Strain(*s))
            }
        }
    }

    fn of_stress(s: &StressLife, shear: Option<f64>) -> Result<Judge, FatigueError> {
        s.check()?;
        let factor = s.factors.total(s.tensile)?;
        let limits = s.limits();
        let line = |curve: &SnCurve| Line::new(&lowered(curve, factor), s.below);
        if let (MeanStress::Curves(more), None) = (&s.mean, shear) {
            if s.curve.stress_ratio.is_none() {
                return Err(FatigueError::BadInput(
                    "a stress ratio for every S-N curve of the mean stress",
                ));
            }
            let lines = std::iter::once(&s.curve).chain(more);
            let lines = lines.map(|c| (c.mean_over_amplitude(), line(c)));
            return Ok(Judge::Ratios(RatioCurves::new(lines.collect())?));
        }
        // The curve itself as a fully reversed one.
        let slope = s.curve.mean_over_amplitude();
        let mut curve = s.curve.clone();
        for p in &mut curve.points {
            let (amplitude, mean) = (p[1], slope * p[1]);
            p[1] = match shear {
                Some(k) => on_shear_plane(amplitude, mean, k),
                None => s.mean.reversed(amplitude, mean, limits),
            };
            if !(p[1].is_finite() && p[1] > 0.0) {
                return Err(FatigueError::CurveOverStrength { stress: mean });
            }
        }
        curve.check()?;
        Ok(Judge::Reversed {
            line: line(&curve),
            mean: s.mean.clone(),
            limits,
        })
    }

    /// Adds the damage of `values`, run `times` times in a repeat. The
    /// amplitudes are taken `stretch` times.
    pub fn history(&self, values: &[f64], times: f64, stretch: f64, out: &mut Judged) {
        if let Judge::Strain(s) = self {
            return strain_history(s, values, times, out);
        }
        each_cycle(values, |c| {
            let cycle = stretched(c, times, stretch);
            out.add(cycle, self.cycle(cycle.amplitude(), cycle.mean()));
        });
    }

    /// Adds the damage of the shear `values` on a plane whose largest normal
    /// stress is `normal`, with the part `k` of it.
    pub fn shear(&self, values: &[f64], normal: f64, k: f64, times: f64, out: &mut Judged) {
        each_cycle(values, |c| {
            let cycle = stretched(c, times, 1.0);
            let reversed = reversed_of_shear(cycle.amplitude(), normal, k);
            out.add(cycle, self.fully_reversed(reversed));
        });
    }

    /// The damage of each of `all`, cycles of events that meet. `shear`: the
    /// part of the normal stress and its largest value in each event, on a
    /// plane judged by its shear.
    pub fn met(
        &self,
        all: &[Met],
        stretch: f64,
        shear: Option<(f64, &[f64])>,
        out: &mut Judged,
    ) -> Vec<f64> {
        let one = |m: &Met| {
            let cycle = stretched(m.cycle, 1.0, stretch);
            let does = match shear {
                None => self.cycle(cycle.amplitude(), cycle.mean()),
                Some((k, normal)) => {
                    let normal = normal[m.from[0]].max(normal[m.from[1]]);
                    self.fully_reversed(reversed_of_shear(cycle.amplitude(), normal, k))
                }
            };
            let damage = cycle.count / does.cycles;
            out.add(cycle, does);
            damage
        };
        all.iter().map(one).collect()
    }

    /// Cycles to failure of a cycle by amplitude and mean.
    pub fn cycles(&self, amplitude: f64, mean: f64) -> f64 {
        match self {
            Judge::Strain(_) => {
                let mut out = Judged::nothing();
                self.history(&[mean - amplitude, mean + amplitude], 1.0, 1.0, &mut out);
                1.0 / out.damage
            }
            _ => self.cycle(amplitude, mean).cycles,
        }
    }

    fn cycle(&self, amplitude: f64, mean: f64) -> Outcome {
        match self {
            Judge::Reversed {
                mean: rule, limits, ..
            } => self.fully_reversed(rule.reversed(amplitude, mean, *limits)),
            Judge::Ratios(_) if amplitude <= 0.0 => self.fully_reversed(0.0),
            Judge::Ratios(curves) => {
                let slope = mean / amplitude;
                Outcome {
                    cycles: curves.cycles(amplitude, mean),
                    severity: amplitude / curves.amplitude(1e7, slope),
                    above: amplitude > curves.amplitude(curves.first(), slope),
                }
            }
            Judge::Strain(_) => unreachable!("strain life judges a history as a whole"),
        }
    }

    fn fully_reversed(&self, amplitude: f64) -> Outcome {
        let (cycles, above) = match self {
            Judge::Reversed { line, .. } if amplitude > 0.0 => {
                (line.cycles(amplitude), amplitude > line.top())
            }
            _ => (f64::INFINITY, false),
        };
        Outcome {
            cycles,
            severity: amplitude,
            above,
        }
    }
}

/// `curve` with the factors of the part: in full at the last point, not at
/// all at 1000 cycles, on the logarithmic scale between.
fn lowered(curve: &SnCurve, factor: f64) -> SnCurve {
    const FREE: f64 = 1e3;
    let mut out = curve.clone();
    let knee = curve.points[curve.points.len() - 1][0];
    if factor == 1.0 || knee <= FREE {
        return out;
    }
    if curve.points[0][0] < FREE && curve.points.iter().all(|p| p[0] != FREE) {
        // The factor starts to act here: a corner of the lowered curve.
        let at = curve.points.partition_point(|p| p[0] < FREE);
        let line = Line::new(curve, crate::Below::NoDamage);
        out.points.insert(at, [FREE, line.amplitude(FREE)]);
    }
    for p in &mut out.points {
        let share = (p[0] / FREE).ln() / (knee / FREE).ln();
        p[1] *= factor.powf(share.max(0.0));
    }
    out
}

fn stretched(c: Cycle, times: f64, stretch: f64) -> Cycle {
    let (mean, amplitude) = (c.mean(), c.amplitude() * stretch);
    Cycle {
        min: mean - amplitude,
        max: mean + amplitude,
        count: c.count * times,
    }
}

/// The closed cycles of a history that is repeated.
fn each_cycle(values: &[f64], mut run: impl FnMut(Cycle)) {
    if let [a, b] = *values {
        if a != b {
            run(Cycle::between(a, b, 1.0));
        }
        return;
    }
    walk(
        &closed_loop(values),
        |_, _| (),
        |a, b| run(Cycle::between(a.0, b.0, 1.0)),
    );
}

fn strain_history(s: &StrainLife, values: &[f64], times: f64, out: &mut Judged) {
    walk(
        &closed_loop(values),
        |x, tip: Option<(f64, Local)>| s.reach(x, tip),
        |a, b| {
            let outcome = Outcome {
                cycles: s.cycles(a.1, b.1),
                severity: 0.5 * (a.1.strain - b.1.strain).abs(),
                above: false,
            };
            out.add(Cycle::between(a.0, b.0, times), outcome);
        },
    );
}

/// The fully reversed pull with the same value of `shear + k * normal` on its
/// worst plane.
fn reversed_of_shear(shear: f64, normal: f64, k: f64) -> f64 {
    2.0 * (shear + k * normal.max(0.0)) / (k + k.hypot(1.0))
}

/// The same for a pull of `amplitude` about `mean`, on its own worst plane.
fn on_shear_plane(amplitude: f64, mean: f64, k: f64) -> f64 {
    let max = k * (amplitude + mean).max(0.0);
    (max + max.hypot(amplitude)) / (k + k.hypot(1.0))
}

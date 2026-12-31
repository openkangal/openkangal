// SPDX-License-Identifier: AGPL-3.0-or-later
//! The whirling over the speed: the Campbell diagram, the critical speeds and
//! where the rotor stops being stable.

use crate::whirl::alike;
use crate::{Rotor, RotorError, Whirl};

/// A motion at one speed on its way through the diagram.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LinePoint {
    /// rad/s.
    pub omega: f64,
    /// 1/s.
    pub growth: f64,
    pub sense: f64,
}

/// A speed at which something that comes `order` times a turn meets a motion
/// of the rotor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Critical {
    /// rad/s.
    pub speed: f64,
    pub order: f64,
    /// The number of its line.
    pub line: usize,
    pub sense: f64,
    /// Of the critical damping; the peak is about `1 / (2 ratio)` times as
    /// high as at rest.
    pub damping_ratio: f64,
}

impl Critical {
    /// How far `running` is from it, as a part of `running`; above zero when
    /// the critical speed is higher.
    pub fn margin(&self, running: f64) -> f64 {
        (self.speed - running) / running
    }

    /// Whether unbalance drives it: once a turn, and not a circle against the
    /// turning.
    pub fn is_driven_by_unbalance(&self) -> bool {
        self.order == 1.0 && self.sense > -0.99
    }
}

/// The whirling over the speed.
#[derive(Clone, Debug)]
pub struct Campbell {
    /// rad/s.
    pub speeds: Vec<f64>,
    /// Per motion its points at all speeds; `None` where it does not swing.
    pub lines: Vec<Vec<Option<LinePoint>>>,
    /// By rising speed.
    pub criticals: Vec<Critical>,
    /// From this speed on a motion grows by itself.
    pub stable_up_to: Option<f64>,
    /// The largest remainder of all solutions.
    pub remainder: f64,
}

/// Motions looked at beyond those followed, for lines that change places at
/// the end.
const MORE: usize = 4;
/// How often the piece between two speeds is halved to follow a motion that
/// changes much in it; one still lost then has stopped swinging.
const HALVINGS: usize = 12;
/// Steps of the search for a crossing: each halves the piece at least.
const STEPS: usize = 60;
/// A crossing is found when its place is known to this part of the speed.
const FOUND: f64 = 1e-9;

impl Rotor {
    /// Follows the lowest `count` motions through `speeds` (rising, two at
    /// least) and finds where they meet the engine `orders`.
    pub fn campbell(
        &self,
        speeds: &[f64],
        count: usize,
        orders: &[f64],
        stopped: &dyn Fn() -> bool,
    ) -> Result<Campbell, RotorError> {
        let rising = speeds.windows(2).all(|w| w[1] > w[0]);
        if speeds.len() < 2 || !rising || !(speeds[0] >= 0.0) || count == 0 {
            return Err(RotorError::BadValue("the speeds"));
        }
        if !orders.iter().all(|o| *o > 0.0 && o.is_finite()) {
            return Err(RotorError::BadValue("an engine order"));
        }
        let mut out = Campbell {
            speeds: speeds.to_vec(),
            lines: vec![Vec::with_capacity(speeds.len()); count],
            criticals: Vec::new(),
            stable_up_to: None,
            remainder: 0.0,
        };
        let mut before: Vec<Option<Whirl>> = Vec::new();
        for (i, speed) in speeds.iter().enumerate() {
            if stopped() {
                return Err(RotorError::Stopped);
            }
            // At rest the motions in two planes have no circles yet: a
            // little speed sorts them.
            let speed = speed.max(1e-4 * speeds[1]);
            let piece = [speeds[i.saturating_sub(1)].max(1e-4 * speeds[1]), speed];
            let found = self.whirls(speed, count + MORE)?;
            out.remainder = found
                .iter()
                .map(|w| w.remainder)
                .fold(out.remainder, kangal_field::larger);
            let now = if i == 0 {
                let mut first: Vec<_> = found.into_iter().map(Some).collect();
                first.resize(count, None);
                first
            } else {
                self.followed(piece, &before, found, HALVINGS)?
            };
            if i > 0 {
                self.cross(piece, [&before, &now], orders, &mut out)?;
            }
            for (line, w) in out.lines.iter_mut().zip(&now) {
                line.push(w.as_ref().map(|w| LinePoint {
                    omega: w.omega,
                    growth: w.growth,
                    sense: w.sense,
                }));
            }
            before = now;
        }
        out.criticals.sort_by(|a, b| a.speed.total_cmp(&b.speed));
        Ok(out)
    }

    /// The motions `found` at the second speed in the order of the lines they
    /// continue. A line that finds none, for a bearing that stiffens between
    /// both speeds carries it far, is followed by way of the middle.
    fn followed(
        &self,
        [from, to]: [f64; 2],
        before: &[Option<Whirl>],
        found: Vec<Whirl>,
        halvings: usize,
    ) -> Result<Vec<Option<Whirl>>, RotorError> {
        let now = follow(before, &found);
        let lost = (before.iter().zip(&now)).any(|(a, b)| a.is_some() && b.is_none());
        if !lost || halvings == 0 {
            return Ok(now);
        }
        let middle = 0.5 * (from + to);
        let between = self.whirls(middle, before.len() + MORE)?;
        let half = self.followed([from, middle], before, between, halvings - 1)?;
        self.followed([middle, to], &half, found, halvings - 1)
    }

    /// Adds what is crossed between two speeds.
    fn cross(
        &self,
        speeds: [f64; 2],
        [before, now]: [&[Option<Whirl>]; 2],
        orders: &[f64],
        out: &mut Campbell,
    ) -> Result<(), RotorError> {
        let among = before.len() + MORE;
        for (line, ends) in before.iter().zip(now).enumerate() {
            let (Some(a), Some(b)) = ends else {
                continue;
            };
            for &order in orders {
                let above = |speed: f64, w: &Whirl| w.omega - order * speed;
                if let Some((speed, w)) = self.root(speeds, [a, b], among, &above)? {
                    out.criticals.push(Critical {
                        speed,
                        order,
                        line,
                        sense: w.sense,
                        damping_ratio: w.damping_ratio(),
                    });
                }
            }
            // Rounding of an undamped rotor is no growth.
            let grows = |w: &Whirl| w.growth > 1e-9 * w.omega;
            if grows(a) {
                let first = out.stable_up_to.get_or_insert(speeds[0]);
                *first = first.min(speeds[0]);
            } else if grows(b) {
                let growth = |_: f64, w: &Whirl| w.growth - 1e-9 * w.omega;
                let speed = self.root(speeds, [a, b], among, &growth)?;
                let speed = speed.map_or(speeds[1], |s| s.0);
                let first = out.stable_up_to.get_or_insert(speed);
                *first = first.min(speed);
            }
        }
        Ok(())
    }

    /// Where `value` goes through zero on the line from `ends[0]` to
    /// `ends[1]`, looked for in the lowest `among` motions; `None` when it has
    /// one sign at both.
    fn root(
        &self,
        speeds: [f64; 2],
        ends: [&Whirl; 2],
        among: usize,
        value: &dyn Fn(f64, &Whirl) -> f64,
    ) -> Result<Option<(f64, Whirl)>, RotorError> {
        let [mut a, mut b] = [0, 1].map(|i| (speeds[i], value(speeds[i], ends[i])));
        if a.1 == 0.0 {
            // Counted by the piece before.
            return Ok(None);
        }
        if a.1.signum() == b.1.signum() && b.1 != 0.0 {
            return Ok(None);
        }
        let mut last = (b.0, ends[1].clone());
        for step in 0..STEPS {
            if (b.0 - a.0).abs() <= FOUND * b.0 || b.1 == 0.0 {
                break;
            }
            // The straight line between both, every third time the middle.
            let part = if step % 3 == 2 {
                0.5
            } else {
                (a.1 / (a.1 - b.1)).clamp(1e-3, 1.0 - 1e-3)
            };
            let speed = a.0 + part * (b.0 - a.0);
            let found = self.whirls(speed, among)?;
            let near = |w: &Whirl| alike(w, ends[0]).max(alike(w, ends[1]));
            let Some(w) = found.into_iter().max_by(|x, y| near(x).total_cmp(&near(y))) else {
                return Ok(None);
            };
            let v = value(speed, &w);
            if v.signum() == a.1.signum() {
                a = (speed, v);
            } else {
                b = (speed, v);
            }
            let settled = v.abs() <= FOUND * w.omega;
            last = (speed, w);
            if settled {
                break;
            }
        }
        Ok(Some(last))
    }
}

/// The motions `found` in the order of the lines they continue: the most
/// alike first.
fn follow(before: &[Option<Whirl>], found: &[Whirl]) -> Vec<Option<Whirl>> {
    let mut pairs = Vec::new();
    for (line, a) in before.iter().enumerate() {
        for (i, b) in found.iter().enumerate() {
            if let Some(a) = a {
                // Alike shapes at a far frequency are other motions.
                let near = (-((b.omega / a.omega).ln().powi(2)) * 4.0).exp();
                pairs.push((alike(a, b) * near, line, i));
            }
        }
    }
    pairs.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut out: Vec<Option<Whirl>> = vec![None; before.len()];
    let mut used = vec![false; found.len()];
    for (likeness, line, i) in pairs {
        if likeness > 0.1 && out[line].is_none() && !used[i] {
            out[line] = Some(found[i].clone());
            used[i] = true;
        }
    }
    out
}

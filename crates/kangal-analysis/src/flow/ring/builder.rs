// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a builder of blades reads from the flow of a passage (docs/design/blade-passage.md,
//! "What a builder reads"): before and behind the row by equal shares of the flow, and the
//! pressure round the blades at some heights.

use super::super::PER_MM;
use super::{Leaves, Passage, FRONT};
use glam::DVec3;
use kangal_flow::{Flow, Gas, GasFlow, Place};

/// Shares the flow is parted into.
const SHARES: usize = 15;
/// Heights the pressure round the blades is told at, and places along them.
const HEIGHTS: [f64; 3] = [0.1, 0.5, 0.9];
const PLACES: usize = 25;
/// Pieces of wall that look outwards or inwards more than this belong to hub and tip.
const LEVEL: f64 = 0.6;

/// A flow with what is needed of its state.
#[derive(Clone, Copy)]
pub(super) enum Medium<'a> {
    /// kg/m³
    Liquid(&'a Flow, f64),
    Gas(&'a GasFlow, Gas),
}

/// A state brought to rest: total pressure, Pa, and total temperature, K, 0 in a liquid.
type Rest = [f64; 2];

impl Medium<'_> {
    pub fn velocity(&self, cell: usize) -> DVec3 {
        match self {
            Medium::Liquid(f, _) => f.velocity[cell],
            Medium::Gas(f, _) => f.velocity[cell],
        }
    }

    /// Density and pressure.
    pub fn state(&self, cell: usize) -> [f64; 2] {
        match self {
            Medium::Liquid(f, density) => [*density, f.pressure[cell]],
            Medium::Gas(f, _) => [f.density[cell], f.pressure[cell]],
        }
    }

    /// What is in the cell brought to rest from this speed.
    fn rest(&self, cell: usize, speed: f64) -> Rest {
        let half = 0.5 * speed * speed;
        match self {
            Medium::Liquid(f, density) => [f.pressure[cell] + density * half, 0.0],
            Medium::Gas(f, gas) => {
                let t = f.temperature[cell];
                let warm = gas.at_enthalpy(gas.enthalpy(t) + half);
                [f.pressure[cell] * gas.pressed_by(t, warm), warm]
            }
        }
    }

    /// `from` with so much more in a kg, J, and no losses.
    fn given(&self, from: Rest, more: f64) -> Rest {
        match self {
            Medium::Liquid(_, density) => [from[0] + density * more, 0.0],
            Medium::Gas(_, gas) => {
                let warm = gas.at_enthalpy(gas.enthalpy(from[1]) + more);
                [from[0] * gas.pressed_by(from[1], warm), warm]
            }
        }
    }

    /// The pressure at a wall over what the flow before the row can do: for a liquid what it
    /// lies above that before the row, over the push of the speed there; for a gas the speed
    /// over that of sound it would have there without losses.
    fn at_wall(&self, pressure: f64, before: &Side) -> f64 {
        match self {
            Medium::Liquid(..) => {
                let push = (before.rest[0] - before.pressure).max(f64::MIN_POSITIVE);
                (pressure - before.pressure) / push
            }
            Medium::Gas(_, gas) => {
                let [total, warm] = before.rest;
                let ratio = (pressure / total).min(1.0);
                let t = gas.after_pressing(warm, ratio);
                let speed = (2.0 * (gas.enthalpy(warm) - gas.enthalpy(t)))
                    .max(0.0)
                    .sqrt();
                speed / gas.sound(t)
            }
        }
    }

    fn walls(&self) -> &[kangal_flow::WallValue] {
        match self {
            Medium::Liquid(f, _) => &f.walls,
            Medium::Gas(f, _) => &f.walls,
        }
    }
}

/// A share of the flow before the row or behind it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Side {
    /// Its mean radius, m.
    pub radius: f64,
    /// Pa.
    pub pressure: f64,
    /// Total pressure, Pa, by the mass, and total temperature, K; 0 in a liquid.
    pub total: [f64; 2],
    /// The same as one sees it who turns with the row.
    pub rest: [f64; 2],
    /// Along the way of the fluid without turning, and around the axis the way the row turns,
    /// m/s; the angle is that of the means.
    pub through: f64,
    pub round: f64,
}

impl Side {
    /// rad
    pub fn angle(&self) -> f64 {
        self.round.atan2(self.through)
    }

    /// Radius times speed around, m²/s.
    pub fn turned(&self) -> f64 {
        self.radius * self.round
    }

    /// Its speed for one who turns with the row at `speed`, rad/s.
    pub fn passing(&self, speed: f64) -> f64 {
        self.through.hypot(self.round - speed * self.radius)
    }
}

/// An equal share of the flow, the innermost first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Share {
    pub before: Side,
    pub behind: Side,
    /// The speed behind over that before, both seen from the row.
    pub slows: f64,
    /// The total pressure lost, seen from the row, over the total less the plain pressure
    /// before it. The friction of the room before and behind is in it.
    pub loss: f64,
}

/// The pressure round the blades at a height.
#[derive(Clone, Debug, PartialEq)]
pub struct Loading {
    /// 0 at the hub to 1 at the tip.
    pub height: f64,
    /// By the way along the axis from the front of the blades, 0 to 1: of the side that looks
    /// the way the row turns, and of the other one. See `Medium::at_wall`.
    pub sides: [Vec<[f64; 2]>; 2],
}

impl Passage<'_> {
    /// The way the row turns, or the right hand where it stands: 1 or -1 about the way of the
    /// fluid.
    fn hand(&self) -> f64 {
        let own = self.turning().rate.dot(self.way.on);
        if own < 0.0 {
            -1.0
        } else {
            1.0
        }
    }

    /// Outwards, and around the way the row turns.
    fn around(&self, p: DVec3) -> [DVec3; 2] {
        let v = p - self.way.through;
        let out = (v - self.way.on * v.dot(self.way.on)).normalize_or(self.way.zero);
        [out, self.way.on.cross(out) * self.hand()]
    }

    /// The shares of the flow that passes `place` the way it goes, `into`: into the room.
    fn sides(&self, medium: &Medium, place: Place, into: bool) -> Vec<Side> {
        let mesh = &self.region.mesh;
        let speed = self.speed.abs();
        let mut pieces: Vec<(f64, f64, Side)> = (mesh.bounds.iter())
            .filter(|b| b.place == place)
            .filter_map(|b| {
                let c = b.cell as usize;
                let centre = mesh.bound_centre(b);
                let u = medium.velocity(c);
                let [density, pressure] = medium.state(c);
                let mass = density * u.dot(b.area) * if into { -1.0 } else { 1.0 };
                let [_, around] = self.around(centre);
                let radius = self.way.flat(centre)[1];
                let round = u.dot(around);
                let through = (u - around * round).length();
                let own = Side {
                    radius,
                    pressure,
                    total: medium.rest(c, u.length()),
                    rest: medium.rest(c, through.hypot(round - speed * radius)),
                    through,
                    round,
                };
                // By the place across the opening: outwards, or along the axis.
                let at = match (into, self.case.leaves) {
                    (false, Leaves::Outwards) => self.way.flat(centre)[0],
                    _ => radius,
                };
                (mass > 0.0).then_some((at, mass, own))
            })
            .collect();
        pieces.sort_by(|a, b| a.0.total_cmp(&b.0));
        parted(&pieces)
    }

    pub(super) fn shares(&self, medium: &Medium) -> Vec<Share> {
        let before = self.sides(medium, FRONT, true);
        let behind = self.sides(medium, self.exit(), false);
        let speed = self.speed.abs();
        let own = |(a, b): (&Side, &Side)| {
            // A wheel whose radius changes gives this without losses, seen from it.
            let more = 0.5 * speed * speed * (b.radius * b.radius - a.radius * a.radius);
            let best = medium.given(a.rest, more)[0];
            let push = (a.rest[0] - a.pressure).max(f64::MIN_POSITIVE);
            Share {
                before: *a,
                behind: *b,
                slows: b.passing(speed) / a.passing(speed).max(f64::MIN_POSITIVE),
                loss: (best - b.rest[0]) / push,
            }
        };
        before.iter().zip(&behind).map(own).collect()
    }

    pub(super) fn loading(&self, medium: &Medium, shares: &[Share]) -> Vec<Loading> {
        if self.case.leaves == Leaves::Outwards || shares.is_empty() {
            return Vec::new();
        }
        let hub = self.outline.widest_hub.max(self.outline.bore);
        let blade = |w: &&kangal_flow::WallValue| {
            let is_own = matches!(w.place, Place::Wall(n) if n < self.more[0]);
            let level = w.area.normalize_or_zero().dot(self.around(w.centre)[0]);
            is_own && !self.is_still(w.place) && level.abs() < LEVEL
        };
        let walls: Vec<_> = medium.walls().iter().filter(blade).collect();
        let mut out = Vec::new();
        for height in HEIGHTS {
            let radius = hub + (self.outline.tip - hub) * height;
            let near: Vec<_> = (walls.iter())
                .filter(|w| {
                    let off = (self.way.flat(w.centre)[1] - radius).abs();
                    off <= 0.75 * w.area.length().sqrt().max(0.25 * self.near)
                })
                .collect();
            let along = |w: &kangal_flow::WallValue| self.way.flat(w.centre)[0];
            let ends = near
                .iter()
                .fold([f64::INFINITY, f64::NEG_INFINITY], |e, w| {
                    [e[0].min(along(w)), e[1].max(along(w))]
                });
            let long = ends[1] - ends[0];
            if near.is_empty() || long <= 1e-3 * PER_MM {
                continue;
            }
            let off = |s: &&Share| (s.before.radius - radius).abs();
            let Some(before) = shares.iter().min_by(|a, b| off(a).total_cmp(&off(b))) else {
                continue;
            };
            let mut sums = [[[0.0f64; 3]; PLACES]; 2];
            for w in &near {
                let x = (along(w) - ends[0]) / long;
                let [_, round] = self.around(w.centre);
                // The area looks into the material: a side that looks ahead has it behind.
                let side = usize::from(w.area.dot(round) > 0.0);
                let own = &mut sums[side][((x * PLACES as f64) as usize).min(PLACES - 1)];
                let area = w.area.length();
                own[0] += area;
                own[1] += area * x;
                own[2] += area * medium.at_wall(w.pressure, &before.before);
            }
            let line = |of: &[[f64; 3]; PLACES]| {
                let there = of.iter().filter(|s| s[0] > 0.0);
                there.map(|s| [s[1] / s[0], s[2] / s[0]]).collect()
            };
            out.push(Loading {
                height,
                sides: [line(&sums[0]), line(&sums[1])],
            });
        }
        out
    }

    /// Is the wall one of a body that stands still around the wheel?
    fn is_still(&self, place: Place) -> bool {
        match place {
            Place::Wall(w) => self.case.still[self.rows.whose(w).0 as usize],
            _ => true,
        }
    }
}

/// Means over equal shares of the mass of `pieces`, which are in order: where one lies on a
/// border it counts to both sides of it by its parts.
fn parted(pieces: &[(f64, f64, Side)]) -> Vec<Side> {
    let whole: f64 = pieces.iter().map(|p| p.1).sum();
    if whole.is_nan() || whole <= 0.0 {
        return Vec::new();
    }
    let share = whole / SHARES as f64;
    let mut out = vec![Side::default(); SHARES];
    let mut passed = 0.0;
    for (_, mass, own) in pieces {
        let (from, to) = (passed, passed + mass);
        passed = to;
        let first = ((from / share) as usize).min(SHARES - 1);
        for (k, s) in out.iter_mut().enumerate().skip(first) {
            // The last takes what rounding leaves.
            let end = match k + 1 == SHARES {
                true => f64::INFINITY,
                false => share * (k as f64 + 1.0),
            };
            let part = (to.min(end) - from.max(share * k as f64)) / share;
            if part <= 0.0 {
                break;
            }
            s.radius += part * own.radius;
            s.pressure += part * own.pressure;
            for i in 0..2 {
                s.total[i] += part * own.total[i];
                s.rest[i] += part * own.rest[i];
            }
            s.through += part * own.through;
            s.round += part * own.round;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two pieces of one and three kg/s: a quarter of the shares are of the first, and the
    /// one they meet in is of both.
    #[test]
    fn shares_are_of_the_mass() {
        let of = |radius: f64| Side {
            radius,
            ..Side::default()
        };
        let all = parted(&[(0.0, 1.0, of(1.0)), (1.0, 3.0, of(2.0))]);
        assert_eq!(all.len(), SHARES);
        assert!((all[2].radius - 1.0).abs() < 1e-12 && (all[4].radius - 2.0).abs() < 1e-12);
        // 3.75 shares are of the first.
        assert!((all[3].radius - 1.25).abs() < 1e-12, "{}", all[3].radius);
        let mean: f64 = all.iter().map(|s| s.radius).sum::<f64>() / SHARES as f64;
        assert!((mean - 1.75).abs() < 1e-12);
        assert!(parted(&[]).is_empty());
    }

    /// A gas at rest at 2 bar in front of a wall at 1 bar: 1.0465 times the speed of sound for a
    /// heat ratio of 1.4; and a place of the flow brought to rest and pressed further comes out
    /// as by hand.
    #[test]
    fn the_wall_tells_the_speed_beside_it() {
        let gas = Gas {
            gas_constant: 287.0,
            heat_capacity: 1004.5,
            ..Gas::AIR
        };
        let flow = GasFlow::default();
        let medium = Medium::Gas(&flow, gas);
        let before = Side {
            rest: [2e5, 300.0],
            ..Side::default()
        };
        let by_hand = (5.0 * (2f64.powf(1.0 / 3.5) - 1.0)).sqrt();
        assert!((medium.at_wall(1e5, &before) - by_hand).abs() < 1e-9);
        assert_eq!(medium.at_wall(2.1e5, &before), 0.0);
        let more = medium.given([1e5, 300.0], 1004.5 * 30.0);
        assert!((more[1] - 330.0).abs() < 1e-9);
        assert!((more[0] / 1e5 - 1.1f64.powf(3.5)).abs() < 1e-9);
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! Straw, fibres and sheets: balls held by small beams that bend, twist and
//! snap (docs/design/bulk-grains-in-depth.md): D. O. Potyondy, P. A. Cundall,
//! Int. J. Rock Mech. 41 (2004), with the beam of X. Chen et al., Granular
//! Matter 24 (2022).

use super::state::Body;
use super::{Grain, Study};
use crate::error::ParticleError;
use glam::DVec3;
use std::f64::consts::PI;

/// A round beam from the middle of one ball to that of the other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bond {
    /// Two grains of the start.
    pub grains: [u32; 2],
    /// m.
    pub radius: f64,
    /// Pa.
    pub young: f64,
    pub poisson: f64,
    /// Pa it breaks at, by pull and by shear; `INFINITY` holds for ever.
    pub pull: f64,
    pub shear: f64,
}

/// A bond at work.
#[derive(Clone, Debug)]
pub(super) struct Tie {
    pub grains: [u32; 2],
    of: Bond,
    length: f64,
    /// By end, along the axes of its ball: the line to the other end when it
    /// was made, and one square to it.
    line: [DVec3; 2],
    side: [DVec3; 2],
    /// N/m along, N·m of twist, and of bending by its own end and the other.
    along: f64,
    twist: f64,
    own: f64,
    other: f64,
}

/// The part of critical damping of each way to move.
const CALM: f64 = 0.05;

/// What an end gets: N, and N·m about its middle.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Hold {
    pub force: DVec3,
    pub moment: DVec3,
}

impl Bond {
    pub(super) fn check(&self, start: &[Grain]) -> Result<(), ParticleError> {
        let [a, b] = self.grains.map(|g| start.get(g as usize));
        let (Some(a), Some(b)) = (a, b) else {
            return ParticleError::input("a bond holds grains that are not there at the start");
        };
        let good = self.radius > 0.0
            && self.young > 0.0
            && self.young.is_finite()
            && (0.0..0.5).contains(&self.poisson)
            && self.pull > 0.0
            && self.shear > 0.0
            && a.at.distance(b.at) > 0.0
            && self.grains[0] < self.grains[1];
        match good {
            true => Ok(()),
            false => ParticleError::input("the values of a bond cannot be used"),
        }
    }
}

impl Tie {
    pub fn new(of: Bond, [a, b]: [&Grain; 2]) -> Tie {
        let length = a.at.distance(b.at);
        let line = (b.at - a.at) / length;
        let side = line.any_orthonormal_vector();
        let area = PI * of.radius.powi(2);
        let bend = PI * of.radius.powi(4) / 4.0;
        let shear = of.young / (2.0 * (1.0 + of.poisson));
        let sh = 20.0 * of.radius.powi(2) * (1.0 + of.poisson) / (3.0 * length * length);
        let end = of.young * bend / (length * (1.0 + sh));
        Tie {
            grains: of.grains,
            of,
            length,
            line: [a, b].map(|g| g.turn.inverse() * line),
            side: [a, b].map(|g| g.turn.inverse() * side),
            along: of.young * area / length,
            twist: 2.0 * shear * bend / length,
            own: end * (4.0 + sh),
            other: end * (2.0 - sh),
        }
    }

    /// The longest step it stands between bodies of this mass and inertia, s.
    pub fn step(&self, mass: f64, inertia: f64) -> f64 {
        let bends = self.own + self.other;
        0.2 * (mass / self.along).sqrt().min((inertia / bends).sqrt())
    }

    /// What the first body gets and the second; `None` when it snaps.
    pub fn pulls(&self, a: &Body, b: &Body) -> Option<[Hold; 2]> {
        let way = b.at - a.at;
        let long = way.length();
        let e = way / long;
        // How far each end is turned out of the line between them.
        let [ta, tb] = [(a, 0), (b, 1)].map(|(g, k)| e.cross(g.turn * self.line[k]));
        let [sa, sb] = [(a, 0), (b, 1)].map(|(g, k)| g.turn * self.side[k]);
        let [sa, sb] = [sa, sb].map(|s| s - e * s.dot(e));
        let twisted = sa.cross(sb).dot(e).atan2(sa.dot(sb));
        let ends = [
            ta * self.own + tb * self.other,
            ta * self.other + tb * self.own,
        ];
        let pull = self.along * (long - self.length);
        let across = e.cross(ends[0] + ends[1]) / long;
        let twist = self.twist * twisted;

        let area = PI * self.of.radius.powi(2);
        let bend = 0.25 * area * self.of.radius.powi(2);
        let most = ends[0].length().max(ends[1].length());
        let drawn = pull / area + most * self.of.radius / bend;
        let sheared = 2.0 * twist.abs() / (PI * self.of.radius.powi(3)) + across.length() / area;
        if drawn > self.of.pull || sheared > self.of.shear {
            return None;
        }

        let mass = a.mass * b.mass / (a.mass + b.mass);
        let inertia = 0.4 * mass * (0.5 * self.length).powi(2);
        let slows = 2.0 * CALM * (self.along * mass).sqrt() * (b.velocity - a.velocity).dot(e);
        let spins = b.spin - a.spin;
        let around = e * spins.dot(e);
        let calm = |stiff: f64| 2.0 * CALM * (stiff * inertia).sqrt();
        let calmed = around * calm(self.twist) + (spins - around) * calm(self.own);

        let force = e * (pull + slows) + across;
        Some([
            Hold {
                force,
                moment: e * twist - ends[0] + calmed,
            },
            Hold {
                force: -force,
                moment: -e * twist - ends[1] - calmed,
            },
        ])
    }
}

/// Every grain of `kind` at the start becomes the balls of its shape, which
/// must touch at most, held one to the next by bonds like `like`: a rod
/// becomes a fibre that bends. The balls are grains of the kind `ball`, whose
/// shape is one ball as large as those. Bonds have the size of their grain.
pub fn untied(study: &mut Study, kind: usize, ball: usize, like: Bond) {
    let balls = study.kinds[kind].shape.balls().to_vec();
    let mut start = Vec::new();
    for g in std::mem::take(&mut study.start) {
        if g.kind != kind {
            start.push(g);
            continue;
        }
        for (k, b) in balls.iter().enumerate() {
            let own = start.len() as u32;
            start.push(Grain {
                kind: ball,
                at: g.at + g.turn * (b.at * g.size),
                ..g
            });
            if k > 0 {
                study.more.bonds.push(Bond {
                    grains: [own - 1, own],
                    radius: like.radius * g.size,
                    ..like
                });
            }
        }
    }
    study.start = start;
}

#[cfg(test)]
mod tests {
    use super::super::state::tests::study;
    use super::*;
    use glam::DQuat;

    const L: f64 = 1e-3;
    const BOND: Bond = Bond {
        grains: [0, 1],
        radius: 0.2e-3,
        young: 1e9,
        poisson: 0.3,
        pull: f64::INFINITY,
        shear: f64::INFINITY,
    };

    fn body(at: DVec3, turn: DQuat) -> Body {
        let grain = Grain {
            turn,
            ..Grain::at(0, at)
        };
        Body::new(&study(), &grain, 0)
    }

    /// Ten balls in a row, the first held, the last pushed aside: laid out as
    /// the bent beam is known to lie, every ball between is in balance.
    #[test]
    fn a_fibre_bends_like_a_beam() {
        let force = 1e-6;
        let long = 9.0 * L;
        let bend = PI * BOND.radius.powi(4) / 4.0 * BOND.young;
        let slides = 10.0 / (9.0 * BOND.young / 2.6 * PI * BOND.radius.powi(2));
        let at = |i: usize| {
            let x = i as f64 * L;
            let w = force * (long * x * x / 2.0 - x.powi(3) / 6.0) / bend + force * x * slides;
            let turns = force * (long * x - x * x / 2.0) / bend;
            body(DVec3::new(x, 0.0, w), DQuat::from_rotation_y(-turns))
        };
        let moved = at(9).at.z / force * 1e-3;
        assert!((moved / 0.193_580_2e-3 - 1.0).abs() < 1e-6, "{moved:e}");
        let straight = [0.0, L].map(|x| Grain::at(0, DVec3::X * x));
        let tie = Tie::new(BOND, [&straight[0], &straight[1]]);
        let mut sums = [Hold::default(); 10];
        for i in 0..9 {
            let own = tie.pulls(&at(i), &at(i + 1)).unwrap();
            for (k, h) in own.iter().enumerate() {
                sums[i + k].force += h.force;
                sums[i + k].moment += h.moment;
            }
        }
        for s in &sums[1..9] {
            assert!(s.force.z.abs() < 1e-5 * force, "{s:?}");
            assert!(s.moment.length() < 1e-5 * force * long, "{s:?}");
        }
        assert!((sums[9].force.z / -force - 1.0).abs() < 1e-5);
        assert!(sums[9].moment.length() < 1e-5 * force * long);
        assert!((sums[0].moment.length() / (force * long) - 1.0).abs() < 1e-5);
        // The largest pull is at the held end: 50 MPa are 34.9 mN there.
        let stress = sums[0].moment.length() * BOND.radius / (bend / BOND.young);
        assert!((50e6 / stress * force / 34.906_6e-3 - 1.0).abs() < 1e-4);
        let weak = Bond {
            pull: 0.99 * stress,
            ..BOND
        };
        let tie = Tie::new(weak, [&straight[0], &straight[1]]);
        assert!(tie.pulls(&at(0), &at(1)).is_none());
        assert!(tie.pulls(&at(1), &at(2)).is_some());
    }

    /// Whatever lies between, both ends get the same, and turning all of it
    /// changes nothing.
    #[test]
    fn a_bond_makes_no_motion_of_its_own() {
        let straight = [0.0, L].map(|x| Grain::at(0, DVec3::X * x));
        let tie = Tie::new(BOND, [&straight[0], &straight[1]]);
        let turn = |v: [f64; 3]| DQuat::from_scaled_axis(DVec3::from(v));
        let a = body(DVec3::new(0.0, 1e-5, 0.0), turn([0.02, -0.01, 0.03]));
        let b = body(DVec3::new(1.01 * L, 0.0, 2e-5), turn([0.05, 0.02, 0.0]));
        let [p, q] = tie.pulls(&a, &b).unwrap();
        assert!((p.force + q.force).length() < 1e-12 * p.force.length());
        let about = p.moment + q.moment + (b.at - a.at).cross(q.force);
        assert!(about.length() < 1e-9 * p.moment.length(), "{about}");
        let whole = turn([0.7, 1.1, -0.4]);
        let turned = |g: &Body| body(whole * g.at, whole * g.turn);
        let [r, _] = tie.pulls(&turned(&a), &turned(&b)).unwrap();
        assert!((r.force - whole * p.force).length() < 1e-9 * p.force.length());
        assert!((r.moment - whole * p.moment).length() < 1e-9 * p.moment.length());
    }
}

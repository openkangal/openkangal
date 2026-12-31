// SPDX-License-Identifier: AGPL-3.0-or-later
//! A rope between two points, with its sag, as one element that is exact for any
//! way of the points (docs/design/shells-and-beams.md, "Ropes").
//!
//! It bends freely, stretches by its pull and carries a load that is even along
//! it, such as its weight. The balance of a piece of it, integrated along the
//! rope, gives the way between the ends for the force at one of them; that force
//! is found for the way there is (Newton).

use crate::ShellError;
use glam::{DMat3, DVec3};

/// A slack rope without a load has this part of its stiffness, so that what hangs
/// on it has a place.
const SLACK: f64 = 1e-6;
/// Below this part of the pull a load along the rope counts nothing.
const NOTHING: f64 = 1e-6;
const ROUNDS: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rope {
    /// Without a pull.
    pub length: f64,
    /// Young's modulus times the area.
    pub stiffness: f64,
}

/// A rope between two places.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hung {
    rope: Rope,
    /// Per length without a pull.
    load: DVec3,
    /// With which the ends hold it.
    pub forces: [DVec3; 2],
    /// How the force at the second end grows with its way from the first.
    pub growth: DMat3,
    /// It hangs with a sag, not as a straight bar.
    sags: bool,
    way: DVec3,
}

/// The way between the ends for the force `f` at the first, and its slope. The
/// load `w` goes along -z.
fn between(rope: &Rope, w: f64, f: DVec3, length: f64) -> (DVec3, DMat3) {
    let (l, ea) = (length, rope.stiffness);
    let end = w * l - f.z;
    let square = f.x * f.x + f.y * f.y;
    let (a, b) = (f.length(), (square + end * end).sqrt());
    // Both without a difference of numbers nearly alike.
    let first = if f.z > 0.0 {
        square / (a + f.z)
    } else {
        a - f.z
    };
    let last = if end < 0.0 {
        square / (b - end)
    } else {
        b + end
    };
    let g = (last / first).ln() / w;
    let out = DVec3::new(
        -f.x * (l / ea + g),
        -f.y * (l / ea + g),
        (b - a) * (b + a) / (2.0 * ea * w) + (b - a) / w,
    );
    let side = (1.0 / (b * last) - 1.0 / (a * first)) / w;
    let up = (1.0 / a - 1.0 / b) / w;
    let own = -(l / ea + g);
    let lift = (1.0 / b - 1.0 / a) / w;
    let slope = DMat3::from_cols(
        DVec3::new(own - f.x * f.x * side, -f.x * f.y * side, f.x * lift),
        DVec3::new(-f.x * f.y * side, own - f.y * f.y * side, f.y * lift),
        DVec3::new(-f.x * up, -f.y * up, -l / ea - (end / b + f.z / a) / w),
    );
    (out, slope)
}

impl Rope {
    pub fn is_usable(&self) -> bool {
        let good = |v: f64| v > 0.0 && v.is_finite();
        good(self.length) && good(self.stiffness)
    }

    /// The rope with its second end `way` from the first, under `load` per length.
    pub fn hang(&self, way: DVec3, load: DVec3) -> Result<Hung, ShellError> {
        if !(self.is_usable() && way.is_finite() && load.is_finite()) {
            return Err(ShellError::Material);
        }
        let whole = load.length() * self.length;
        let far = way.length();
        let taut = self.stiffness * (far / self.length - 1.0);
        if whole == 0.0 || whole < NOTHING * taut {
            return Ok(self.straight(way, load, far, taut));
        }
        let w = load.length();
        let z = -load / w;
        let x = z.any_orthonormal_vector();
        let axes = DMat3::from_cols(x, z.cross(x), z);
        let mut to = axes.transpose() * way;
        if to.x.hypot(to.y) < 1e-6 * self.length {
            // Straight down the formulas end; so far beside nothing changes.
            to.x = 1e-6 * self.length;
        }
        let beside = to.x.hypot(to.y);
        let lam = if self.length <= far {
            0.2
        } else {
            (3.0 * ((self.length.powi(2) - to.z.powi(2)) / beside.powi(2) - 1.0)).sqrt()
        };
        let mut f = DVec3::new(
            -w * to.x / (2.0 * lam),
            -w * to.y / (2.0 * lam),
            0.5 * w * (self.length - to.z / lam.tanh()),
        );
        if taut > whole {
            // Nearly a bar.
            f = way_of(to) * -taut + DVec3::Z * (0.5 * whole);
        }
        let (mut at, mut slope) = between(self, w, f, self.length);
        let mut left = (to - at).length();
        for _ in 0..ROUNDS {
            if left <= 1e-12 * self.length {
                break;
            }
            let step = slope.inverse() * (to - at);
            let mut by = 1.0;
            let found = loop {
                let next = f + step * by;
                let own = between(self, w, next, self.length);
                let rest = (to - own.0).length();
                if rest < left {
                    break Some((next, own, rest));
                }
                by *= 0.5;
                if by < 1e-10 {
                    break None;
                }
            };
            // Nothing nearer: that is as near as the numbers go.
            let Some((next, own, rest)) = found else {
                break;
            };
            (f, at, slope, left) = (next, own.0, own.1, rest);
        }
        if left.is_nan() || left > 1e-6 * self.length {
            return Err(ShellError::Solve(
                kangal_linsolve::SolveError::NoConvergence(left),
            ));
        }
        let own = axes * f;
        Ok(Hung {
            rope: *self,
            load,
            forces: [own, -own - load * self.length],
            growth: axes * -slope.inverse() * axes.transpose(),
            sags: true,
            way,
        })
    }

    fn straight(&self, way: DVec3, load: DVec3, far: f64, taut: f64) -> Hung {
        let along = way_of(way);
        let k = self.stiffness / self.length;
        let square = DMat3::from_cols(along * along.x, along * along.y, along * along.z);
        let (pull, growth) = if taut > 0.0 {
            let beside = taut / far;
            (taut, square * (k - beside) + DMat3::IDENTITY * beside)
        } else {
            (SLACK * taut, DMat3::IDENTITY * (SLACK * k))
        };
        let half = load * (0.5 * self.length);
        Hung {
            rope: *self,
            load,
            forces: [-along * pull - half, along * pull - half],
            growth,
            sags: false,
            way,
        }
    }
}

fn way_of(v: DVec3) -> DVec3 {
    v.normalize_or_zero()
}

impl Hung {
    /// How the forces at the ends grow with the load, times the load. `None`: it
    /// hangs as a straight bar, and each end holds half of it.
    pub(super) fn with_load(&self) -> Option<[DVec3; 2]> {
        // Forces and load grown alike leave its curve and stretch it more: the
        // ends go back by that.
        let whole = self.load * self.rope.length;
        let by = self.rope.length / self.rope.stiffness;
        let longer = (self.forces[0] + whole * 0.5) * -by;
        let first = self.forces[0] + self.growth * longer;
        self.sags.then_some([first, -first - whole])
    }

    /// The pull at a part `t` of its length.
    pub fn pull(&self, t: f64) -> f64 {
        let force = self.forces[0] + self.load * (t * self.rope.length);
        match self.sags {
            true => force.length(),
            // Slack it presses a next to nothing.
            false => force.dot(-way_of(self.way)).max(0.0),
        }
    }

    /// The place at a part `t` of its length, from the first end.
    pub fn place(&self, t: f64) -> DVec3 {
        if !self.sags || t <= 0.0 {
            return self.way * t;
        }
        if t >= 1.0 {
            return self.way;
        }
        let w = self.load.length();
        let z = -self.load / w;
        let x = z.any_orthonormal_vector();
        let axes = DMat3::from_cols(x, z.cross(x), z);
        let f = axes.transpose() * self.forces[0];
        axes * between(&self.rope, w, f, t * self.rope.length).0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WEIGHT: f64 = 7.70085e-3;

    /// A steel rope of 100 mm² that hardly stretches: `2 a sinh(s / 2a)` is its
    /// length, `a` the pull across over its weight.
    #[test]
    fn it_hangs_in_the_known_curve() {
        let rope = Rope {
            length: 10_100.0,
            stiffness: 1e14,
        };
        let way = DVec3::X * 10_000.0;
        let own = rope.hang(way, DVec3::Z * -WEIGHT).unwrap();
        let near = |got: f64, want: f64| assert!((got / want - 1.0).abs() < 1e-6, "{got} {want}");
        near(-own.forces[0].x, 157.42819);
        near(own.pull(0.0), 162.16045);
        near(own.pull(1.0), 162.16045);
        near(-own.place(0.5).z, 614.51162);
        let a = 157.42819 / WEIGHT;
        near(2.0 * a * (5000.0 / a).sinh(), rope.length);
    }

    #[test]
    fn its_far_end_lies_higher() {
        let rope = Rope {
            length: 10_250.0,
            stiffness: 1e7,
        };
        let way = DVec3::new(10_000.0, 0.0, 2000.0);
        let own = rope.hang(way, DVec3::Z * -WEIGHT).unwrap();
        let want = DVec3::new(-215.65002, 0.0, -4.12047);
        assert!((own.forces[0] - want).length() < 1e-4, "{}", own.forces[0]);
        assert!((own.pull(1.0) - 231.09074).abs() < 1e-4);
        // Along any other axis the same.
        let turned = glam::DQuat::from_scaled_axis(DVec3::new(0.4, 1.0, -0.7));
        let other = rope.hang(turned * way, turned * (DVec3::Z * -WEIGHT));
        let other = other.unwrap().forces[0];
        assert!((other - turned * own.forces[0]).length() < 1e-4);
        // The growth is the slope of the force.
        for k in 0..3 {
            let at = |by: f64| {
                let way = way + DVec3::AXES[k] * by;
                rope.hang(way, DVec3::Z * -WEIGHT).unwrap().forces[1]
            };
            let slope = (at(0.1) - at(-0.1)) / 0.2;
            assert!((slope - own.growth.col(k)).length() < 1e-4 * slope.length());
        }
        // So is that with the load, also of one that stretches much.
        for stiffness in [1e7, 1e4] {
            let rope = Rope { stiffness, ..rope };
            let at = |by: f64| rope.hang(way, DVec3::Z * (-WEIGHT * by)).unwrap();
            let grown = at(1.0).with_load().expect("it sags");
            for (k, grown) in grown.into_iter().enumerate() {
                let slope = (at(1.001).forces[k] - at(0.999).forces[k]) / 0.002;
                assert!((slope - grown).length() < 1e-4 * slope.length(), "{slope}");
            }
        }
    }

    #[test]
    fn a_tight_one_is_nearly_a_bar_and_a_slack_one_does_not_press() {
        let rope = Rope {
            length: 9990.0,
            stiffness: 1e7,
        };
        let way = DVec3::X * 10_000.0;
        let own = rope.hang(way, DVec3::Z * -WEIGHT).unwrap();
        assert!(
            (-own.forces[0].x - 10_034.501).abs() < 0.01,
            "{}",
            own.forces[0]
        );
        let bar = rope.hang(way, DVec3::ZERO).unwrap();
        assert!((bar.pull(0.5) - 10_010.010).abs() < 1e-3);
        let slack = rope.hang(DVec3::X * 9000.0, DVec3::ZERO).unwrap();
        assert!(slack.pull(0.5) == 0.0 && slack.forces[0].length() < 1.0);
        // Straight down it carries what hangs below.
        let down = rope.hang(DVec3::Z * -9995.0, DVec3::Z * -WEIGHT).unwrap();
        assert!((down.pull(0.0) - down.pull(1.0) - 9990.0 * WEIGHT).abs() < 1e-2);
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! The hinge along a drawn fold (docs/design/walls-in-a-blow.md, "Folds").
//!
//! Across a sharp fold two triangles are no curved surface, so [`crate::Patch`]
//! ends there and a spring takes over the turn of one wall against the other. It
//! stands for the strip between the middles of both triangles: as stiff as a wall
//! that bends over that length, and it yields where such a wall is plastic
//! through its whole thickness.

use crate::Metal;
use glam::DVec3;
use std::f64::consts::PI;

/// A strip of a wall that bends as a whole.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Spring {
    /// Moment by angle.
    pub stiffness: f64,
    length: f64,
    /// How wide the strip is across the fold.
    reach: f64,
    thickness: f64,
    /// The turn that stays, and how much it turned plastically in all.
    flowed: f64,
    gathered: f64,
}

impl Spring {
    pub fn new(metal: &Metal, length: f64, thickness: f64, reach: f64) -> Spring {
        // A wall bends as if it could not get narrower.
        let bends = metal.stiffness()[0] * thickness.powi(3) / 12.0;
        Spring {
            stiffness: bends * length / reach,
            length,
            reach,
            thickness,
            flowed: 0.0,
            gathered: 0.0,
        }
    }

    /// The plastic strain of the bent strip, as a mean over its thickness.
    pub fn plastic(&self) -> f64 {
        self.gathered * self.strain()
    }

    /// Even plastic strain by plastic angle: so the work of the moment is that
    /// of the stress in the strip.
    fn strain(&self) -> f64 {
        self.thickness / (2.0 * 3f64.sqrt() * self.reach)
    }

    /// The moment at `turn`, what it keeps, and what flow took in this step.
    pub fn answer(&mut self, metal: &Metal, turn: f64) -> (f64, f64, f64) {
        const ROUNDS: usize = 30;
        let mut moment = self.stiffness * (turn - self.flowed);
        let before = self.flowed;
        // Plastic through the whole thickness, the width kept.
        let whole = self.length * self.thickness.powi(2) / (2.0 * 3f64.sqrt());
        for _ in 0..ROUNDS {
            let (stress, slope) = metal.stress(self.plastic());
            let over = moment.abs() - whole * stress;
            if over <= 1e-7 * whole * stress {
                break;
            }
            let more = over / (self.stiffness + whole * slope * self.strain());
            self.flowed += more * moment.signum();
            self.gathered += more;
            moment = self.stiffness * (turn - self.flowed);
        }
        let kept = 0.5 * moment * (turn - self.flowed);
        (moment, kept, moment * (self.flowed - before))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Hinge {
    /// The ends of the fold, then the corner across it in the triangle that has
    /// the fold in this direction, and the one in the other.
    pub nodes: [u32; 4],
    /// The drawn angle.
    drawn: f64,
    /// It reaches half the height of both triangles.
    spring: Spring,
}

/// What a hinge answers.
#[derive(Clone, Copy, Debug)]
pub struct Turned {
    pub forces: [DVec3; 4],
    /// What it keeps.
    pub elastic: f64,
    /// What its plastic turning took in this step.
    pub taken: f64,
}

/// The shorter way round.
pub(crate) fn wrapped(turn: f64) -> f64 {
    turn - 2.0 * PI * (turn / (2.0 * PI)).round()
}

/// The angle between both triangles, 0 when they lie in one plane.
pub(crate) fn angle(at: &[DVec3; 4]) -> f64 {
    let [a, b, c, d] = *at;
    let (one, two) = ((b - a).cross(c - a), (a - b).cross(d - b));
    let edge = (b - a).normalize_or_zero();
    one.cross(two).dot(edge).atan2(one.dot(two))
}

/// How the angle changes with each of the places; `None` for a triangle without
/// an area.
pub(crate) fn slopes(at: &[DVec3; 4]) -> Option<[DVec3; 4]> {
    let [a, b, c, d] = *at;
    let edge = b - a;
    let long = edge.length();
    let (one, two) = (edge.cross(c - a), (a - b).cross(d - b));
    let sizes = [one.length_squared(), two.length_squared()];
    if !(long > 0.0 && sizes[0] > 0.0 && sizes[1] > 0.0) {
        return None;
    }
    let (one, two) = (one / sizes[0], two / sizes[1]);
    let share = |p: DVec3, q: DVec3| (p - q).dot(edge) / long;
    Some([
        share(b, c) * one + share(b, d) * two,
        share(c, a) * one + share(d, a) * two,
        -long * one,
        -long * two,
    ])
}

impl Hinge {
    /// `at`: the drawn places of the nodes. `None` where a triangle has no area.
    pub fn new(nodes: [u32; 4], at: &[DVec3; 4], thickness: f64, metal: &Metal) -> Option<Hinge> {
        let [a, b, c, d] = *at;
        slopes(at)?;
        let length = (b - a).length();
        let height = |p: DVec3| (b - a).cross(p - a).length() / length;
        let reach = 0.5 * (height(c) + height(d));
        Some(Hinge {
            nodes,
            drawn: angle(at),
            spring: Spring::new(metal, length, thickness, reach),
        })
    }

    /// The plastic strain of the bent strip, as a mean over its thickness.
    pub fn plastic(&self) -> f64 {
        self.spring.plastic()
    }

    /// The forces on its nodes that turn it on, as those of [`crate::Patch::push`].
    pub fn push(&mut self, metal: &Metal, at: &[DVec3; 4]) -> Option<Turned> {
        let slopes = slopes(at)?;
        let turn = wrapped(angle(at) - self.drawn);
        let (moment, elastic, taken) = self.spring.answer(metal, turn);
        Some(Turned {
            forces: slopes.map(|s| moment * s),
            elastic,
            taken,
        })
    }

    /// What it adds at most to the square of the frequency of each of its nodes,
    /// whose masses are given: a row of its matrix over the mass.
    pub fn quickness(&self, at: &[DVec3; 4], mass: [f64; 4]) -> [f64; 4] {
        let Some(slopes) = slopes(at) else {
            return [f64::INFINITY; 4];
        };
        let sizes = slopes.map(|s| s.length());
        let all: f64 = sizes.iter().sum();
        std::array::from_fn(|n| self.spring.stiffness * sizes[n] * all / mass[n])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::YieldLaw;

    fn metal(yields: f64) -> Metal {
        Metal {
            young: 200_000.0,
            poisson: 0.3,
            density: 7.85e-9,
            curve: vec![[0.0, yields]],
            yields: YieldLaw::even(),
        }
    }

    /// A fold of 90 degrees along x between two walls 10 high.
    const FOLD: [DVec3; 4] = [
        DVec3::new(0.0, 0.0, 0.0),
        DVec3::new(6.0, 0.0, 0.0),
        DVec3::new(2.0, 10.0, 0.0),
        DVec3::new(3.0, 0.0, -10.0),
    ];

    /// The second wall turned on by `by` about the fold.
    fn opened(by: f64) -> [DVec3; 4] {
        let mut out = FOLD;
        out[3] = glam::DQuat::from_rotation_x(by).mul_vec3(FOLD[3]);
        out
    }

    #[test]
    fn at_rest_it_pushes_nothing_and_turning_it_follows_theory() {
        let m = metal(1e9);
        let mut own = Hinge::new([0, 1, 2, 3], &FOLD, 1.0, &m).unwrap();
        assert!((own.drawn.abs() - 0.5 * PI).abs() < 1e-12);
        let still = own.push(&m, &FOLD).unwrap();
        assert!(still.forces.iter().all(|f| f.length() < 1e-9));
        // 200000 / 0.91 / 12 * 6 / 10 N mm by rad.
        let want = 200_000.0 / 0.91 / 12.0 * 0.6 * 0.01;
        let now = own.push(&m, &opened(0.01)).unwrap();
        // The moment is the force at the far corner times its arm.
        assert!((now.forces[3].length() * 10.0 - want).abs() < 1e-6 * want);
        assert!((now.elastic - 0.5 * want * 0.01).abs() < 1e-6 * want);
        assert_eq!(now.taken, 0.0);
    }

    /// The forces are the slopes of the energy, and make no force or moment
    /// among themselves.
    #[test]
    fn forces_are_the_slopes_of_the_energy() {
        let m = metal(1e9);
        let mut own = Hinge::new([0, 1, 2, 3], &FOLD, 1.0, &m).unwrap();
        let mut at = opened(0.4);
        at[0] += DVec3::new(0.3, -0.2, 0.5);
        at[2] += DVec3::new(-0.4, 0.6, 1.2);
        let forces = own.push(&m, &at).unwrap().forces;
        let sum: DVec3 = forces.iter().sum();
        let moment: DVec3 = forces.iter().zip(at).map(|(f, x)| x.cross(*f)).sum();
        let size = forces[0].length();
        assert!(sum.length() < 1e-9 * size && moment.length() < 1e-8 * size);
        for n in 0..4 {
            for axis in [DVec3::X, DVec3::Y, DVec3::Z] {
                let mut energy = |by: f64| {
                    let mut moved = at;
                    moved[n] += by * axis;
                    own.push(&m, &moved).unwrap().elastic
                };
                let slope = (energy(1e-5) - energy(-1e-5)) / 2e-5;
                let force = forces[n].dot(axis);
                assert!((slope - force).abs() < 1e-5 * size, "{slope} {force}");
            }
        }
    }

    /// Turned far it carries `2 / sqrt 3 Y h² / 4` for each length, and what it
    /// took is that moment times the turn that stays.
    #[test]
    fn it_yields_as_a_wall_that_is_plastic_all_through() {
        let m = metal(300.0);
        let mut own = Hinge::new([0, 1, 2, 3], &FOLD, 1.0, &m).unwrap();
        let whole = 2.0 / 3f64.sqrt() * 300.0 / 4.0 * 6.0;
        let (mut taken, mut last) = (0.0, None);
        for k in 1..=100 {
            let now = own.push(&m, &opened(0.01 * f64::from(k))).unwrap();
            taken += now.taken;
            last = Some(now);
        }
        let last = last.unwrap();
        assert!((last.forces[3].length() * 10.0 - whole).abs() < 1e-5 * whole);
        let stays = 1.0 - whole / own.spring.stiffness;
        assert!((taken - whole * stays).abs() < 1e-4 * taken);
        // The work of the stress in the strip: 6 by 10 by 1.
        assert!((own.plastic() * 300.0 * 60.0 - taken).abs() < 1e-4 * taken);
    }
}

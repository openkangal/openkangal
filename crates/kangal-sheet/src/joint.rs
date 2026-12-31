// SPDX-License-Identifier: AGPL-3.0-or-later
//! The joint of a wall that ends on another one
//! (docs/design/walls-in-a-blow.md, "Joints").
//!
//! The side of the wall goes where the other wall goes; this spring hands on the
//! turning. The other wall is seen by a corner on each side of the joint: the mean
//! of both angles changes when it turns under the joint, and not when it bends
//! alike to both sides.

use crate::hinge::{angle, slopes, wrapped, Spring};
use crate::Metal;
use glam::DVec3;

#[derive(Clone, Debug)]
pub struct Joint {
    /// The ends of the side, and the corner of its triangle across it.
    pub nodes: [u32; 3],
    /// One or two corners of the other wall, away from the side.
    pub on: Vec<u32>,
    drawn: Vec<f64>,
    spring: Spring,
}

/// What a joint answers.
#[derive(Clone, Debug)]
pub struct Handed {
    /// By node, as those of [`crate::Patch::push`].
    pub forces: Vec<(u32, DVec3)>,
    pub elastic: f64,
    /// What its plastic turning took in this step.
    pub taken: f64,
}

impl Joint {
    /// `at`: the drawn places. `None` where a triangle has no area.
    pub fn new(
        nodes: [u32; 3],
        on: Vec<u32>,
        at: &dyn Fn(u32) -> DVec3,
        thickness: f64,
        metal: &Metal,
    ) -> Option<Joint> {
        let [a, b, c] = nodes.map(at);
        let length = (b - a).length();
        let height = |p: DVec3| (b - a).cross(p - a).length() / length;
        // A wall that goes on under the joint bends by its own triangles; one that
        // ends there has a free side as well.
        let beyond = match on[..] {
            [only] => height(at(only)),
            _ => 0.0,
        };
        let mut drawn = Vec::with_capacity(on.len());
        for d in &on {
            let places = [a, b, c, at(*d)];
            slopes(&places)?;
            drawn.push(angle(&places));
        }
        let reach = 0.5 * (height(c) + beyond);
        (!on.is_empty()).then(|| Joint {
            nodes,
            on,
            drawn,
            spring: Spring::new(metal, length, thickness, reach),
        })
    }

    /// The plastic strain of the bent strip, as a mean over its thickness.
    pub fn plastic(&self) -> f64 {
        self.spring.plastic()
    }

    /// How its turn changes with each of its nodes, and the turn.
    fn turned(&self, at: &dyn Fn(u32) -> DVec3) -> Option<(f64, Vec<(u32, DVec3)>)> {
        let [a, b, c] = self.nodes;
        let share = 1.0 / self.on.len() as f64;
        let mut out: Vec<(u32, DVec3)> = self.nodes.map(|n| (n, DVec3::ZERO)).to_vec();
        let mut turn = 0.0;
        for (d, drawn) in self.on.iter().zip(&self.drawn) {
            let places = [a, b, c, *d].map(at);
            let own = slopes(&places)?;
            turn += share * wrapped(angle(&places) - drawn);
            // The corners of the other wall stand behind these three.
            let side = out.iter_mut().take(3);
            side.zip(own).for_each(|(o, s)| o.1 += share * s);
            out.push((*d, share * own[3]));
        }
        Some((turn, out))
    }

    /// The forces that turn it on.
    pub fn push(&mut self, metal: &Metal, at: &dyn Fn(u32) -> DVec3) -> Option<Handed> {
        let (turn, slopes) = self.turned(at)?;
        let (moment, elastic, taken) = self.spring.answer(metal, turn);
        Some(Handed {
            forces: slopes.into_iter().map(|(n, s)| (n, moment * s)).collect(),
            elastic,
            taken,
        })
    }

    /// The row sum of its matrix at each of its nodes, N/mm.
    pub fn rows(&self, at: &dyn Fn(u32) -> DVec3) -> Vec<(u32, f64)> {
        let Some((_, slopes)) = self.turned(at) else {
            return self.nodes.map(|n| (n, f64::INFINITY)).to_vec();
        };
        let all: f64 = slopes.iter().map(|s| s.1.length()).sum();
        let of = |(n, s): (u32, DVec3)| (n, self.spring.stiffness * s.length() * all);
        slopes.into_iter().map(of).collect()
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

    /// A wall along x that stands on one in the plane z = 0.
    const PLACES: [DVec3; 5] = [
        DVec3::new(0.0, 0.0, 0.0),
        DVec3::new(6.0, 0.0, 0.0),
        DVec3::new(2.0, 0.0, 10.0),
        DVec3::new(3.0, 5.0, 0.0),
        DVec3::new(4.0, -7.0, 0.0),
    ];

    fn made(yields: f64) -> (Metal, Joint) {
        let metal = metal(yields);
        let at = |n: u32| PLACES[n as usize];
        let own = Joint::new([0, 1, 2], vec![3, 4], &at, 1.0, &metal).unwrap();
        (metal, own)
    }

    #[test]
    fn it_feels_a_turn_and_not_an_even_bend() {
        let (metal, mut own) = made(1e9);
        let still = own.push(&metal, &|n| PLACES[n as usize]).unwrap();
        assert!(still.forces.iter().all(|f| f.1.length() < 1e-9));
        // Both sides of the other wall go up by the same angle.
        let bent = |n: u32| {
            let x = PLACES[n as usize];
            let lift = if n > 2 { 0.01 * x.y.abs() } else { 0.0 };
            x + lift * DVec3::Z
        };
        let even = own.push(&metal, &bent).unwrap();
        assert!(even.elastic < 1e-20, "{}", even.elastic);
        // The other wall turns by 0.01 under it.
        let turned = |n: u32| {
            let x = PLACES[n as usize];
            let by = if n > 2 { 0.01 } else { 0.0 };
            glam::DQuat::from_rotation_x(by).mul_vec3(x)
        };
        let now = own.push(&metal, &turned).unwrap();
        // E' h³ / 12 by the length over half the height.
        let stiff = 200_000.0 / 0.91 / 12.0 * 6.0 / 5.0;
        let want = 0.5 * stiff * 0.01 * 0.01;
        assert!((now.elastic - want).abs() < 1e-6 * want);
        assert_eq!(now.taken, 0.0);
    }

    #[test]
    fn forces_are_the_slopes_of_the_energy() {
        let (metal, mut own) = made(1e9);
        let mut places = PLACES;
        for (n, p) in places.iter_mut().enumerate() {
            let t = n as f64;
            *p += 0.4 * DVec3::new((3.1 * t).sin(), (5.7 * t).cos(), (2.3 * t).sin());
        }
        let forces = own.push(&metal, &|n| places[n as usize]).unwrap().forces;
        let size = forces[2].1.length();
        let sum: DVec3 = forces.iter().map(|f| f.1).sum();
        let moment: DVec3 = (forces.iter())
            .map(|(n, f)| places[*n as usize].cross(*f))
            .sum();
        assert!(sum.length() < 1e-9 * size && moment.length() < 1e-8 * size);
        for (n, force) in forces {
            for axis in [DVec3::X, DVec3::Y, DVec3::Z] {
                let mut energy = |by: f64| {
                    let mut moved = places;
                    moved[n as usize] += by * axis;
                    let own = own.push(&metal, &|n| moved[n as usize]);
                    own.unwrap().elastic
                };
                let slope = (energy(1e-5) - energy(-1e-5)) / 2e-5;
                assert!((slope - force.dot(axis)).abs() < 1e-5 * size, "{n}");
            }
        }
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! The springs of floors and contacts give back what they took. Design:
//! `docs/design/impact.md`, "Contact".

use crate::skin::Facet;
use crate::vec3::{add_to, dot, V3};

/// The push on a node of unit mass that is `depth` below a face and came to it with
/// `speed` over the last `step`, by springs that push with `plain`.
///
/// Between two steps that both end below the face central differences keep the energy
/// of a spring. They do not over the step a node comes by and the one it leaves by: the
/// spring then acts for a whole step though the node was below for a part of it. What
/// meets flat, with all nodes at once, parted with up to 9 % more or less energy, as the
/// steps happened to fall. So in those two steps the push is the one that leaves the
/// node what it had.
fn pushed(plain: f64, depth: f64, speed: f64, step: f64) -> f64 {
    let before = depth - speed * step;
    let then = speed - plain * step;
    let after = if before < 0.0 {
        let half = 0.5 * plain * step;
        let left = half * half + speed * speed - plain * depth;
        left.max(0.0).sqrt() - half
    } else if then < 0.0 && depth + then * step < 0.0 {
        let after = -(speed * speed + plain * before).sqrt();
        if depth + after * step > 0.0 {
            return plain;
        }
        after
    } else {
        return plain;
    };
    (speed - after) / step
}

/// How much of its push and of its energy a spring has, `depth` deep. `slowed`: by how
/// much all springs there slow down what comes, mm/s² - not this one alone, or two that
/// share a place would each give back the whole. `others`: the same of all other forces.
pub(crate) fn parts([slowed, others]: [f64; 2], depth: f64, speed: f64, step: f64) -> [f64; 2] {
    // Nothing slows it down where it is pressed from the other side as well.
    if !(slowed > 0.0 && depth > 0.0 && step > 0.0) {
        return [1.0; 2];
    }
    // Central differences keep `v₊ v₋ / 2`, and what is told is `v² / 2` between them,
    // more by `(a h)² / 8`. So a spring that turns a node round gives back less than
    // `k d² / 2`. It is the whole slowing down that counts: a node pressed from behind as
    // much as the spring pushes goes on evenly, and its spring holds the whole. By the
    // spring alone 1 % of a block's energy seemed gone while it stood on the floor.
    let back = 1.0 - 0.25 * (slowed + others) / depth * step * step;
    [pushed(slowed, depth, speed, step) / slowed, back.max(0.0)]
}

/// By how much `force`, what acts there beside the springs, slows down node `n` as it
/// comes against `normal` to its place on `facet`, mm/s².
pub(crate) fn others(
    (force, mass): (&[V3], &[f64]),
    n: u32,
    (facet, weights): (&Facet, [f64; 3]),
    normal: V3,
) -> f64 {
    let of = |n: u32| match mass[n as usize] {
        m if m > 0.0 => dot(force[n as usize], normal) / m,
        _ => 0.0,
    };
    let there = facet.iter().zip(weights).map(|(&c, w)| w * of(c));
    of(n) - there.sum::<f64>()
}

/// What the springs of all contacts would do to each node with their whole push.
#[derive(Default)]
pub(crate) struct Slowing {
    /// mm/s², by node.
    by: Vec<V3>,
    touched: Vec<u32>,
}

impl Slowing {
    /// Begins again, for so many nodes.
    pub fn clear(&mut self, nodes: usize) {
        self.by.resize(nodes, [0.0; 3]);
        for n in self.touched.drain(..) {
            self.by[n as usize] = [0.0; 3];
        }
    }

    /// `part` of `pull` acts on node `n`.
    pub fn add(&mut self, mass: &[f64], n: u32, pull: V3, part: f64) {
        let mass = mass[n as usize];
        if mass > 0.0 {
            add_to(&mut self.by[n as usize], pull, part / mass);
            self.touched.push(n);
        }
    }

    pub fn by(&self) -> &[V3] {
        &self.by
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contact::STIFF;

    /// Wherever in a step they meet, two equal bodies change their speeds over, though
    /// two springs stand at the place, one from each side.
    #[test]
    fn equal_bodies_change_their_speeds_over() {
        for from in 0..50 {
            let mut u = [0.0, 0.02 * f64::from(from)];
            let mut v = [1.0, 0.0];
            let mut last = 0.0;
            for _ in 0..40 {
                let (depth, speed) = (u[0] - u[1], v[0] - v[1]);
                if depth > 0.0 {
                    // Each spring by the mass both have together, a half.
                    let own = 0.5 * STIFF * depth;
                    let slowed = 2.0 * (2.0 * own);
                    let [push, _] = parts([slowed, 0.0], depth, speed, last);
                    assert!(push >= 0.0, "it only pushes");
                    let change = 2.0 * own * push * 0.5 * (last + 1.0);
                    v = [v[0] - change, v[1] + change];
                }
                u = [u[0] + v[0], u[1] + v[1]];
                last = 1.0;
            }
            assert!(v[0].abs() < 1e-3, "{from}: {v:?}");
            assert!((v[0] + v[1] - 1.0).abs() < 1e-12, "{v:?}");
        }
    }

    /// A spring that is pressed as much as it pushes holds `k d² / 2`, one that alone
    /// turns a node round less by a quarter of `k h² / m`.
    #[test]
    fn a_pressed_spring_holds_the_whole() {
        let back = |others: f64| parts([STIFF * 2.0, others], 2.0, 0.0, 1.0)[1];
        assert_eq!(back(-STIFF * 2.0), 1.0);
        assert!((back(0.0) - (1.0 - 0.25 * STIFF)).abs() < 1e-15);
    }

    /// The same against a floor: a node comes back as fast as it fell.
    #[test]
    fn a_node_comes_back_with_its_speed() {
        for from in 0..50 {
            let (mut depth, mut speed) = (-0.02 * f64::from(from), 1.0);
            let mut last = 0.0;
            for _ in 0..40 {
                if depth > 0.0 {
                    let plain = STIFF * depth;
                    let push = plain * parts([plain, 0.0], depth, speed, last)[0];
                    speed -= push * 0.5 * (last + 1.0);
                }
                depth += speed;
                last = 1.0;
            }
            assert!((speed + 1.0).abs() < 1e-3, "{from}: {speed}");
        }
    }
}

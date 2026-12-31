// SPDX-License-Identifier: AGPL-3.0-or-later
//! Places with cells no larger than a size that is asked for there.

use glam::DVec3;

/// A part of the room, m.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Space {
    Ball {
        middle: DVec3,
        radius: f64,
    },
    /// Its sides along x, y and z.
    Block {
        low: DVec3,
        high: DVec3,
    },
    /// A box about `middle` with its own axes, half as long as `half` to each
    /// side.
    Turned {
        middle: DVec3,
        axes: [DVec3; 3],
        half: DVec3,
    },
    /// Around the line between two points, as long as it.
    Rod {
        ends: [DVec3; 2],
        radius: f64,
    },
}

/// Cells in this place are no larger than `size`, m.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Finer {
    pub place: Space,
    pub size: f64,
}

impl Space {
    /// Does it reach into the box from `low` to `high`?
    pub fn meets(&self, low: DVec3, high: DVec3) -> bool {
        let nearest = |p: DVec3| p.clamp(low, high);
        match *self {
            Space::Ball { middle, radius } => nearest(middle).distance(middle) < radius,
            Space::Block { low: a, high: b } => low.cmplt(b).all() && high.cmpgt(a).all(),
            Space::Turned { middle, axes, half } => {
                let own = (high - low) / 2.0;
                let to = middle - (low + high) / 2.0;
                let reach = |d: DVec3| -> f64 {
                    let of = |i: usize| half[i] * axes[i].dot(d).abs();
                    own.dot(d.abs()) + (0..3).map(of).sum::<f64>()
                };
                // Apart when they are so along a side of either, or square to
                // two of their edges.
                let world = [DVec3::X, DVec3::Y, DVec3::Z];
                let across = world
                    .iter()
                    .flat_map(|w| axes.iter().map(move |a| w.cross(*a)));
                let mut all = world.iter().chain(&axes).copied().chain(across);
                all.all(|d| d.length_squared() < 1e-12 || to.dot(d).abs() < reach(d))
            }
            Space::Rod { ends, radius } => {
                let [from, to] = ends;
                let length = from.distance(to);
                let along = (to - from) / length;
                let place = |p: DVec3| (p - from).dot(along);
                // The point of the line beside the box, and the one of the box beside that.
                let mut on = from + along * place(0.5 * (low + high)).clamp(0.0, length);
                let mut near = nearest(on);
                for _ in 0..4 {
                    on = from + along * place(near).clamp(0.0, length);
                    near = nearest(on);
                }
                let at = place(near);
                let slack = 1e-9 * length;
                near.distance(from + along * at) < radius && at > -slack && at < length + slack
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_knows_the_boxes_it_reaches_into() {
        let cell = |x: f64, y: f64, z: f64| {
            let low = DVec3::new(x, y, z);
            (low, low + DVec3::ONE)
        };
        let meets = |s: Space, (low, high): (DVec3, DVec3)| s.meets(low, high);
        let ball = Space::Ball {
            middle: DVec3::ZERO,
            radius: 2.0,
        };
        assert!(meets(ball, cell(1.9, 0.0, 0.0)));
        assert!(!meets(ball, cell(1.5, 1.5, 0.0)));
        let rod = Space::Rod {
            ends: [DVec3::ZERO, DVec3::Z * 10.0],
            radius: 2.0,
        };
        assert!(meets(rod, cell(1.9, 0.0, 5.0)));
        assert!(meets(rod, cell(0.0, 0.0, 9.5)));
        assert!(!meets(rod, cell(0.0, 0.0, 10.5)));
        assert!(!meets(rod, cell(1.5, 1.5, 5.0)));
        let block = Space::Block {
            low: DVec3::ZERO,
            high: DVec3::splat(3.0),
        };
        assert!(meets(block, cell(2.5, 2.5, 2.5)));
        assert!(!meets(block, cell(3.0, 0.0, 0.0)));
        // Turned by 45°: 2.83 to each side along x and y, and nothing at its
        // corners as the box around it would have.
        let r = 0.5f64.sqrt();
        let turned = Space::Turned {
            middle: DVec3::ZERO,
            axes: [DVec3::new(r, r, 0.0), DVec3::new(-r, r, 0.0), DVec3::Z],
            half: DVec3::splat(2.0),
        };
        assert!(meets(turned, cell(2.7, -0.5, 0.0)));
        assert!(!meets(turned, cell(2.9, -0.5, 0.0)));
        assert!(!meets(turned, cell(1.5, 1.5, 0.0)));
        assert!(!meets(turned, cell(0.0, 0.0, 2.1)));
    }
}

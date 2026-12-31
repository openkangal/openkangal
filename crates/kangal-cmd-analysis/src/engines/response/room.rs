// SPDX-License-Identifier: AGPL-3.0-or-later
//! The room a part needs while it swings (docs/design/response-cases.md,
//! "Room it needs"): the box round every place with its farthest way to each
//! side.

use crate::analysis::Room;
use glam::DVec3;
use kangal_response::patterns::Swing;
use kangal_response::Form;

/// The farthest way of every node along each axis, over all frequencies.
pub(super) struct Ways(Vec<f64>);

impl Ways {
    pub fn new(nodes: usize) -> Ways {
        Ways(vec![0.0; 3 * nodes])
    }

    /// The ways along the axes come at different moments of a swing: each is
    /// its own largest, not a part of the largest whole.
    pub fn step(&mut self, moved: &Swing) {
        let own = moved.largest(Form::Single);
        let both = self.0.iter_mut().zip(own);
        both.for_each(|(far, new)| *far = kangal_field::larger(*far, new));
    }

    /// `nodes`: where the places are at rest.
    pub fn room(&self, nodes: &[DVec3]) -> Option<Room> {
        let ways = || self.0.chunks_exact(3).map(DVec3::from_slice);
        let low = |side: f64| {
            let all = nodes.iter().zip(ways()).map(|(p, way)| *p - side * way);
            all.reduce(DVec3::min)
        };
        let high = |side: f64| {
            let all = nodes.iter().zip(ways()).map(|(p, way)| *p + side * way);
            all.reduce(DVec3::max)
        };
        Some(Room {
            still: [low(0.0)?.into(), high(0.0)?.into()],
            swinging: [low(1.0)?.into(), high(1.0)?.into()],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A block on springs, all of it with `p cos wt - q sin wt`: p (1, 2, 0)
    /// and q (2, 1, 0) reach the root of 5 along X and Y and nothing along Z.
    #[test]
    fn a_block_needs_its_swing_on_each_side() {
        let nodes = [DVec3::ZERO, DVec3::new(10.0, 20.0, 30.0)];
        let mut ways = Ways::new(2);
        let swing = |size: f64| Swing {
            re: [1.0, 2.0, 0.0].repeat(2).iter().map(|v| v * size).collect(),
            im: [2.0, 1.0, 0.0].repeat(2).iter().map(|v| v * size).collect(),
        };
        // The largest of all frequencies counts, not the last.
        ways.step(&swing(1.0));
        ways.step(&swing(0.5));
        let room = ways.room(&nodes).unwrap();
        assert_eq!(room.still, [[0.0; 3], [10.0, 20.0, 30.0]]);
        let far = 5.0_f64.sqrt();
        let want = [[-far, -far, 0.0], [10.0 + far, 20.0 + far, 30.0]];
        for (got, want) in room.swinging.iter().flatten().zip(want.iter().flatten()) {
            assert!((got - want).abs() < 1e-12, "{got} for {want}");
        }
    }

    /// The outermost place at rest need not be the one that goes farthest.
    #[test]
    fn a_place_farther_in_can_come_out_farthest() {
        let nodes = [
            DVec3::ZERO,
            DVec3::new(9.0, 0.0, 0.0),
            DVec3::new(10.0, 0.0, 0.0),
        ];
        let mut ways = Ways::new(3);
        ways.step(&Swing {
            re: vec![0.0, 0.0, 0.0, 3.0, 0.0, 0.0, 0.5, 0.0, 0.0],
            im: vec![0.0; 9],
        });
        let room = ways.room(&nodes).unwrap();
        assert_eq!(room.swinging[1][0], 12.0);
        assert_eq!(room.swinging[0][0], 0.0);
    }
}

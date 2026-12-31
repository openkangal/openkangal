// SPDX-License-Identifier: AGPL-3.0-or-later
//! A layer shrinks otherwise along the tracks it is laid in than across them
//! (docs/design/additive.md, "Along and across the tracks"). The tracks turn
//! from layer to layer, and a layer of cubes holds many of them: it takes
//! their mean, each counted by its height in the cubes.

/// How the tracks lie, and what one layer does along and across them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tracks {
    /// How much a layer changes its lengths along its tracks and across them;
    /// negative: it shrinks.
    pub strain: [f64; 2],
    /// The angle of the first layer from x of the printer, radians.
    pub first: f64,
    /// Each layer is turned by this against the one below, radians.
    pub turn: f64,
    /// The height of a layer of the printer, mm.
    pub layer: f64,
}

impl Tracks {
    /// The strain of printer layer `n`: `xx, yy, zz, yz, zx, xy`, shear as an
    /// angle.
    pub fn of_layer(&self, n: usize) -> [f64; 6] {
        self.at(self.first + n as f64 * self.turn)
    }

    fn at(&self, angle: f64) -> [f64; 6] {
        let [along, across] = self.strain;
        let (mean, half) = (0.5 * (along + across), 0.5 * (along - across));
        let (s, c) = (2.0 * angle).sin_cos();
        [
            mean + half * c,
            mean - half * c,
            0.0,
            0.0,
            0.0,
            2.0 * half * s,
        ]
    }

    /// The mean over layer `k` of cubes of `cell` mm.
    pub fn of_cubes(&self, k: usize, cell: f64) -> [f64; 6] {
        let (from, to) = (k as f64 * cell, (k + 1) as f64 * cell);
        let mut out = [0.0; 6];
        // A layer that begins at the upper side of the cubes is none of theirs.
        let first = (from / self.layer + 1e-9).floor() as usize;
        let mut n = first;
        while (n as f64) * self.layer < to - 1e-9 * cell {
            let low = (n as f64 * self.layer).max(from);
            let high = ((n + 1) as f64 * self.layer).min(to);
            let part = (high - low).max(0.0) / cell;
            for (sum, own) in out.iter_mut().zip(self.of_layer(n)) {
                *sum += part * own;
            }
            n += 1;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tracks(first: f64, turn: f64) -> Tracks {
        Tracks {
            strain: [-0.013, -0.003],
            first: first.to_radians(),
            turn: turn.to_radians(),
            layer: 0.1,
        }
    }

    fn near(got: [f64; 6], want: [f64; 3], within: f64) {
        for (g, w) in [got[0], got[1], got[5]].into_iter().zip(want) {
            assert!((g - w).abs() < within, "{got:?} for {want:?}");
        }
        assert_eq!(got[2..5], [0.0; 3]);
    }

    #[test]
    fn a_strain_turns_with_its_tracks() {
        near(tracks(0.0, 0.0).of_layer(7), [-0.013, -0.003, 0.0], 1e-15);
        let third = tracks(30.0, 0.0).of_layer(0);
        near(third, [-0.0105, -0.0055, -0.008_660_25], 1e-8);
        let turned = tracks(0.0, 67.0).of_layer(1);
        near(turned, [-0.004_526_71, -0.011_473_29, -0.007_193_4], 1e-8);
    }

    #[test]
    fn cubes_take_the_mean_of_their_layers() {
        // Two layers at right angles shrink alike both ways.
        near(
            tracks(20.0, 90.0).of_cubes(3, 0.2),
            [-0.008, -0.008, 0.0],
            1e-14,
        );
        // One and a half layers: two thirds along x, one third along y.
        let own = tracks(0.0, 90.0).of_cubes(0, 0.15);
        let long = (2.0 * -0.013 - 0.003) / 3.0;
        near(own, [long, -0.016 - long, 0.0], 1e-14);
        // Many of them forget the way of the first. What is left of 90 turns
        // by 67 degrees is `sin(90 * 67) / (90 sin(67))` of one layer, at twice
        // the angle `11 + 44.5 * 67`: 0.0120706 along 45 degrees.
        let many = tracks(11.0, 67.0).of_cubes(0, 9.0);
        let left = 0.005 / (90.0 * 67f64.to_radians().sin()) * 0.5f64.sqrt();
        near(many, [-0.008 - left, -0.008 + left, -2.0 * left], 1e-12);
        // Cubes finer than a layer have its strain.
        near(
            tracks(0.0, 90.0).of_cubes(3, 0.05),
            [-0.003, -0.013, 0.0],
            1e-14,
        );
    }
}

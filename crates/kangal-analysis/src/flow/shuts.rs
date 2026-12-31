// SPDX-License-Identifier: AGPL-3.0-or-later
//! Gaps that shut before two parts touch (docs/design/flow-structure.md, "Gaps that shut"): a
//! gap narrower than a cell would be open or closed by chance.

use super::PER_MM;
use glam::DVec3;
use kangal_flow::{Nearest, Walls};

/// A gap that has shut opens again when it is so many times as wide.
const OPENS: f64 = 1.5;
/// So many times the width of the gap from both sides the walls are still thicker; in the last
/// of them it fades out.
const AROUND: f64 = 3.0;

/// Faces that close on any other body.
#[derive(Clone, Debug, PartialEq)]
pub struct Seal {
    pub body: usize,
    pub faces: Vec<usize>,
    /// Narrower gaps are shut, mm.
    pub gap: f64,
}

/// Whether the gap of a seal is shut, m; between the two limits it stays as it was.
pub(super) fn is_shut(way: f64, gap: f64, was: bool) -> bool {
    let gap = gap * PER_MM;
    way < gap || (was && way <= OPENS * gap)
}

/// A seal that is shut now: its faces and the other bodies as they stand.
pub(super) struct Shutting {
    pub faces: Box<dyn Walls>,
    pub others: Box<dyn Walls>,
    /// m
    pub gap: f64,
}

/// Walls that are thicker by the width of a gap where it is shut.
pub(super) struct Shut {
    pub walls: Box<dyn Walls>,
    pub seals: Vec<Shutting>,
}

impl Shut {
    /// How much thicker the walls are at `p`, m.
    fn thicker(&self, p: DVec3) -> f64 {
        let each = self.seals.iter().map(|s| {
            // Told by the distance alone: some faces of a body enclose nothing.
            let away = |w: &dyn Walls| w.nearest(p).point.distance(p);
            let far = away(&*s.faces);
            if far >= AROUND * s.gap {
                return 0.0;
            }
            let far = far.max(away(&*s.others));
            s.gap * (AROUND - far / s.gap).clamp(0.0, 1.0)
        });
        each.fold(0.0, kangal_field::larger)
    }
}

impl Walls for Shut {
    fn nearest(&self, p: DVec3) -> Nearest {
        let own = self.walls.nearest(p);
        let more = self.thicker(p);
        if more == 0.0 {
            return own;
        }
        // Out of the material.
        let up = (p - own.point).normalize_or_zero() * own.distance.signum();
        Nearest {
            distance: own.distance - more,
            point: own.point + up * more,
            face: own.face,
        }
    }

    fn bounds(&self) -> (DVec3, DVec3) {
        self.walls.bounds()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_flow::{Block, Joined};

    fn block(low: [f64; 3], high: [f64; 3], face: u32) -> Block {
        Block {
            low: low.into(),
            high: high.into(),
            face,
        }
    }

    /// Two blocks 0.4 mm apart: the gap is full to its last place, away from it the walls are
    /// what they were, and the way from one to the other has no jump.
    #[test]
    fn a_gap_that_is_shut_lets_nothing_through() {
        let one = || block([0.0; 3], [0.01, 0.01, 0.01], 1);
        let other = || block([0.0104, 0.0, 0.0], [0.02, 0.01, 0.01], 2);
        let both = || Joined(vec![Box::new(one()), Box::new(other())]);
        let walls = both();
        let shut = Shut {
            walls: Box::new(both()),
            seals: vec![Shutting {
                faces: Box::new(one()),
                others: Box::new(other()),
                gap: 5e-4,
            }],
        };
        for y in [0.0, 0.004, 0.01] {
            for part in [0.0, 0.3, 0.5, 1.0] {
                let p = DVec3::new(0.01 + 4e-4 * part, y, 0.005);
                assert!(shut.nearest(p).distance < 0.0, "{p}");
            }
        }
        let far = DVec3::new(0.005, 0.02, 0.005);
        assert_eq!(shut.nearest(far), walls.nearest(far));
        let mut last = shut.nearest(DVec3::new(0.0102, 0.01, 0.005)).distance;
        for i in 1..400 {
            let p = DVec3::new(0.0102, 0.01 + 1e-5 * f64::from(i), 0.005);
            let now = shut.nearest(p).distance;
            assert!((now - last).abs() < 2.1e-5, "{i}: {last} {now}");
            last = now;
        }
    }

    #[test]
    fn a_gap_does_not_flicker() {
        assert!(is_shut(4e-4, 0.5, false) && !is_shut(6e-4, 0.5, false));
        assert!(is_shut(6e-4, 0.5, true) && !is_shut(8e-4, 0.5, true));
    }
}

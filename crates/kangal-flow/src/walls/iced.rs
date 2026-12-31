// SPDX-License-Identifier: AGPL-3.0-or-later
//! Walls with a layer on them, as ice grows: the same walls, nearer by what lies on the place they
//! are met at (docs/design/flow-ice.md).

use crate::read::WallPieces;
use crate::region::{Nearest, Walls};
use crate::Mesh;
use glam::DVec3;
use std::sync::Arc;

/// How thick something lies on the pieces of the walls of a mesh, m.
#[derive(Debug)]
pub struct WallLayer {
    pieces: WallPieces,
    thick: Vec<f64>,
    most: f64,
}

impl WallLayer {
    /// `thick`: by the numbers of the pieces of the boundary; only walls count.
    pub fn new(mesh: &Mesh, thick: Vec<f64>) -> WallLayer {
        WallLayer {
            pieces: WallPieces::new(mesh),
            most: thick.iter().copied().fold(0.0, kangal_field::larger),
            thick,
        }
    }

    /// On the wall `face` near `p`, m.
    pub fn at(&self, face: u32, p: DVec3) -> f64 {
        self.pieces.mean(face, p, &self.thick)
    }
}

/// `walls` with a layer on them.
pub struct Iced {
    pub walls: Box<dyn Walls>,
    pub layer: Arc<WallLayer>,
}

impl Walls for Iced {
    fn nearest(&self, p: DVec3) -> Nearest {
        let near = self.walls.nearest(p);
        let thick = self.layer.at(near.face, near.point);
        // Out of the material, on whichever side of the wall `p` is.
        let out = ((p - near.point) * near.distance.signum()).normalize_or_zero();
        Nearest {
            distance: near.distance - thick,
            point: near.point + out * thick,
            face: near.face,
        }
    }

    fn bounds(&self) -> (DVec3, DVec3) {
        let (low, high) = self.walls.bounds();
        let more = DVec3::splat(self.layer.most);
        (low - more, high + more)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{blocks, Ball, Place};

    /// A ball with an even layer is a larger ball.
    #[test]
    fn an_even_layer_moves_the_wall_out() {
        // The pieces need not lie on the ball: all are as thick.
        let mut mesh = blocks([2, 2, 2], [false; 3], |p| p);
        for b in &mut mesh.bounds {
            b.place = Place::Wall(0);
        }
        let layer = Arc::new(WallLayer::new(&mesh, vec![0.25; mesh.bounds.len()]));
        let ball = |radius| Ball {
            centre: DVec3::ZERO,
            radius,
            face: 0,
        };
        let iced = Iced {
            walls: Box::new(ball(1.0)),
            layer,
        };
        for p in [DVec3::new(2.0, 1.0, 0.5), DVec3::new(0.1, 0.4, -0.3)] {
            let (is, wanted) = (iced.nearest(p), ball(1.25).nearest(p));
            assert!((is.distance - wanted.distance).abs() < 1e-12, "{is:?}");
            assert!((is.point - wanted.point).length() < 1e-12, "{is:?}");
        }
        assert_eq!(iced.bounds().1, DVec3::splat(1.25));
    }
}

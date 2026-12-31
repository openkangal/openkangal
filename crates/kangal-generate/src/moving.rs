// SPDX-License-Identifier: AGPL-3.0-or-later
//! The surface of a solid taken apart into faces that may move and faces that
//! stay, for [`crate::grow`] (docs/design/even-out-stress.md).
//!
//! The distance to the body is the larger one of two: that to the moving faces
//! and that to the others. Each goes on past the edges where they meet, so a
//! bore that grows wider takes the edge of the plate with it, and what is added
//! to its wall ends where the plate does.

use crate::grow::Grown;
use crate::space::{Space, SpaceError};
use kangal_implicit::DistanceLeaf;
use kangal_voxel::{threads, Dense};

/// The faces of a solid, by number.
#[derive(Clone, Copy, Debug)]
pub struct MovingFaces<'a> {
    /// May move all the way.
    pub chosen: &'a [usize],
    /// These too, less and less with the distance from the chosen ones: the
    /// faces that go on smoothly from them.
    pub beside: &'a [usize],
    /// Faces that stay and meet one that moves smoothly or in a hollow: near
    /// them nothing moves, or a step or a gap would open there.
    pub bound: &'a [usize],
    /// Where the faces beside no longer move, mm from the chosen ones.
    pub fade: f64,
}

/// What [`crate::Growth`] takes, on the voxels of a [`Space`].
#[derive(Clone, Debug, PartialEq)]
pub struct MovingSurface {
    /// Signed distances to the faces that may move.
    pub distance: Dense<f32>,
    /// Signed distances to those that stay.
    pub within: Dense<f32>,
    /// How much of the reach each voxel has, 0 to 1.
    pub moving: Vec<f32>,
}

/// Farther than this no surface is looked for, mm.
const FAR: f64 = 1e6;

impl MovingSurface {
    pub fn of(
        space: &Space,
        faces: MovingFaces,
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> Result<MovingSurface, SpaceError> {
        let frame = space.model.frame;
        let all = space.solid().shared().face_count();
        let moves = |f: &usize| faces.chosen.contains(f) || faces.beside.contains(f);
        let (moving, staying): (Vec<usize>, Vec<usize>) = (0..all).partition(moves);
        let each = [faces.chosen, &moving[..], &staying[..], faces.bound];
        let [chosen, moving, staying, bound] = each.map(|f| space.away_from(f));
        let level = 1e-6 * frame.cell;
        const PIECE: usize = 256;
        let mut each = vec![[0f32; 3]; frame.len()];
        threads::pieces(&mut each, PIECE, |piece, out| {
            if stopped() {
                return;
            }
            for (n, v) in out.iter_mut().enumerate() {
                let p = frame.centre(frame.cube(piece * PIECE + n));
                let away = [&moving, &staying].map(|d| d.eval(p).min(FAR));
                let own = signs(space.solid().eval(p) > 0.0, away, level);
                let part = faded(chosen.eval(p), faces.fade)
                    * risen(bound.eval(p).min(FAR), 0.5 * faces.fade);
                *v = [own[0] as f32, own[1] as f32, part as f32];
            }
        });
        if stopped() {
            return Err(SpaceError::Stopped);
        }
        let of = |i: usize| each.iter().map(|v| v[i]).collect::<Vec<f32>>();
        Ok(MovingSurface {
            distance: Dense::new(frame, of(0)),
            within: Dense::new(frame, of(1)),
            moving: of(2),
        })
    }

    /// The signed distance of the solid, voxel by voxel.
    fn body(&self) -> impl Iterator<Item = f32> + '_ {
        let both = self.distance.values().iter().zip(self.within.values());
        both.map(|(a, b)| a.max(*b))
    }

    /// The farthest a place of the surface went, mm.
    pub fn farthest(&self, grown: &Grown) -> f64 {
        let near = 0.75 * grown.surface.frame().cell as f32;
        let ways = grown.surface.values().iter().zip(self.distance.values());
        let seen = ways.zip(self.within.values().iter().zip(&self.moving));
        let seen = seen.filter(|((new, _), (within, part))| {
            new.abs() < near && **within < 0.0 && **part > 0.0
        });
        let way = seen.map(|((new, old), _)| f64::from((new - old).abs()));
        way.fold(0.0, f64::max)
    }

    /// What `grown` adds to the distance of the solid: 0 where nothing moves,
    /// so that its faces stay exact there.
    pub fn change(&self, grown: &Grown) -> Dense<f32> {
        let before = self.body();
        let all = grown.distance.values().iter().zip(before).zip(&self.moving);
        // Over the last of the way the kept distances take over.
        let values = all.map(|((new, old), part)| (new - old) * (8.0 * part).min(1.0));
        Dense::new(*grown.distance.frame(), values.collect())
    }
}

/// The signed distances to two parts of a surface at a place `away` from each.
/// Outside only the nearer part is passed; where both are as near, at an edge,
/// both are.
fn signs(outside: bool, away: [f64; 2], level: f64) -> [f64; 2] {
    let nearest = away[0].min(away[1]);
    away.map(|d| match outside && d <= nearest + level {
        true => d,
        false => -d,
    })
}

/// 1 up to half of `fade`, then smoothly down to 0.
fn faded(away: f64, fade: f64) -> f64 {
    risen(fade - away, 0.5 * fade)
}

/// From 0 smoothly up to 1 at `way`.
fn risen(away: f64, way: f64) -> f64 {
    let t = (away / way).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The corner of a block whose top (y = 0) stays and whose side (x = 0)
    /// moves.
    #[test]
    fn a_part_goes_on_past_the_edge_it_ends_at() {
        let at = |x: f64, y: f64| {
            // Each part ends at the edge.
            let side = if y <= 0.0 { x.abs() } else { x.hypot(y) };
            let top = if x <= 0.0 { y.abs() } else { x.hypot(y) };
            signs(x > 0.0 || y > 0.0, [side, top], 1e-9)
        };
        assert_eq!(at(-1.0, -2.0), [-1.0, -2.0]);
        // Above the block only its top is passed.
        assert_eq!(at(-3.0, 1.0), [-10f64.sqrt(), 1.0]);
        assert_eq!(at(1.0, -3.0), [1.0, -10f64.sqrt()]);
        let beyond = at(3.0, 4.0);
        assert_eq!(beyond, [5.0, 5.0]);
        for (x, y) in [(-1.0, -2.0), (-3.0, 1.0), (1.0, -3.0), (3.0, 4.0)] {
            let [side, top] = at(x, y);
            assert_eq!(side.max(top) > 0.0, x > 0.0 || y > 0.0);
        }
    }

    #[test]
    fn the_reach_fades_with_the_distance() {
        assert_eq!(
            [faded(0.0, 8.0), faded(4.0, 8.0), faded(9.0, 8.0)],
            [1.0, 1.0, 0.0]
        );
        assert!((faded(6.0, 8.0) - 0.5).abs() < 1e-12);
    }
}

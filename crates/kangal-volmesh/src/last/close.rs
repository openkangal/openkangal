// SPDX-License-Identifier: AGPL-3.0-or-later
//! Gaps closed by a ball: what it cannot reach from outside, nor from a
//! hollow it fits in, counts as material. A gap narrower than the ball is
//! filled; walls that are flat or bend outwards stay where they are, for the
//! part itself is never taken away.
//!
//! Design: `docs/design/mesh-in-any-case.md`.

use super::lattice::Level;
use super::places::Places;
use super::skin::Skin;
use crate::{MeshError, MeshOptions};
use glam::DVec3;

/// Voxels along the radius of the ball.
const ALONG: f64 = 4.0;
/// The ball counts as this much larger where it is asked for: its places are
/// a voxel apart, so between them it falls short by up to 1.6 percent.
const SWOLLEN: f64 = 1.016;
/// The most voxels.
const MOST: f64 = 4e7;
/// Voxels between two questions for Cancel.
const PART: usize = 1 << 18;

/// The part with its gaps closed.
pub(super) struct Closed<'a> {
    skin: &'a Skin,
    radius: f64,
    low: DVec3,
    voxel: f64,
    n: [usize; 3],
    /// The voxels the middle of the ball can be at.
    free: Vec<bool>,
    /// Where it is when it touches the part.
    touching: Places,
}

impl<'a> Closed<'a> {
    /// Closes what is narrower than `width`.
    pub fn new(skin: &'a Skin, width: f64, opts: &MeshOptions) -> Result<Closed<'a>, MeshError> {
        let radius = width / 2.0;
        let voxel = radius / ALONG;
        let low = skin.low - 2.0 * radius;
        let long = (skin.high + 2.0 * radius - low) / voxel;
        let all = (long + 1.0).element_product();
        if all.is_nan() || all > MOST {
            let least = width * (all / MOST).cbrt();
            return Err(MeshError::BadInput(format!(
                "gaps of {width:.3} are too narrow against the part to be closed: at least \
                 {least:.3}"
            )));
        }
        let mut out = Closed {
            skin,
            radius,
            low,
            voxel,
            n: long.to_array().map(|x| x.ceil() as usize),
            free: Vec::new(),
            touching: Places::new(radius, std::iter::empty()),
        };
        out.reach(opts)?;
        out.touch(opts)?;
        Ok(out)
    }

    fn middle(&self, i: usize) -> DVec3 {
        let [a, b, _] = self.n;
        let at = [i % a, i / a % b, i / a / b];
        self.low + (DVec3::from(at.map(|x| x as f64)) + 0.5) * self.voxel
    }

    /// The voxel `p` is in.
    fn voxel_of(&self, p: DVec3) -> Option<usize> {
        let at = ((p - self.low) / self.voxel).floor();
        let n = DVec3::from(self.n.map(|x| x as f64));
        if !(at.cmpge(DVec3::ZERO).all() && at.cmplt(n).all()) {
            return None;
        }
        let [i, j, k] = at.to_array().map(|x| x as usize);
        Some(i + self.n[0] * (j + self.n[1] * k))
    }

    /// The voxels that share a side with voxel `i`.
    fn beside(&self, i: usize) -> impl Iterator<Item = usize> {
        let [a, b, c] = self.n;
        let steps = [(i % a, a, 1), (i / a % b, b, a), (i / a / b, c, a * b)];
        steps.into_iter().flat_map(move |(at, n, step)| {
            let before = (at > 0).then(|| i - step);
            let after = (at + 1 < n).then(|| i + step);
            before.into_iter().chain(after)
        })
    }

    /// Finds where the ball fits outside the material. Voxels where it fits that
    /// hang together are on one side of the skin, so one of them says for all.
    fn reach(&mut self, opts: &MeshOptions) -> Result<(), MeshError> {
        let count: usize = self.n.iter().product();
        let mut fits = Vec::with_capacity(count);
        while fits.len() < count {
            opts.check_stop()?;
            let from = fits.len();
            let rows = kangal_geom::parallel::map(PART.min(count - from).div_ceil(1024), |r| {
                let first = from + r * 1024;
                let own = first..(first + 1024).min(count);
                let away = |i| self.skin.tree.distance(self.middle(i), 2.0 * self.radius);
                own.map(|i| away(i) > self.radius).collect::<Vec<_>>()
            });
            fits.extend(rows.into_iter().flatten().take(count - from));
        }
        self.free = vec![false; count];
        let mut stack = Vec::new();
        let mut done = 0usize;
        for seed in 0..count {
            if !fits[seed] {
                continue;
            }
            let outside = self.skin.tree.winding(self.middle(seed)) < 0.5;
            fits[seed] = false;
            stack.push(seed);
            while let Some(i) = stack.pop() {
                done += 1;
                if done % PART == 0 {
                    opts.check_stop()?;
                }
                self.free[i] = outside;
                for next in self.beside(i) {
                    if std::mem::take(&mut fits[next]) {
                        stack.push(next);
                    }
                }
            }
        }
        Ok(())
    }

    /// Collects the outermost places of the ball, each moved until it touches.
    fn touch(&mut self, opts: &MeshOptions) -> Result<(), MeshError> {
        opts.check_stop()?;
        let rim: Vec<usize> = (0..self.free.len())
            .filter(|&i| self.free[i] && self.beside(i).any(|n| !self.free[n]))
            .collect();
        let places = kangal_geom::parallel::map(rim.len().div_ceil(1024), |r| {
            let own = &rim[r * 1024..((r + 1) * 1024).min(rim.len())];
            own.iter()
                .map(|&i| self.touches(self.middle(i)))
                .collect::<Vec<_>>()
        });
        let places = (0..).zip(places.into_iter().flatten());
        self.touching = Places::new(SWOLLEN * self.radius, places);
        Ok(())
    }

    /// The place on the way from `q` to the nearest skin where the ball touches it.
    fn touches(&self, q: DVec3) -> DVec3 {
        let near = self.skin.nearest(q);
        let to = near.at + (q - near.at) * (self.radius / near.distance);
        // Not into a wall on the other side.
        let clear = self.skin.tree.distance(to, 2.0 * self.radius);
        if clear > self.radius * (1.0 - 1e-6) {
            to
        } else {
            q
        }
    }

    /// Does `p` lie where the ball does not come?
    pub fn fills(&self, p: DVec3) -> bool {
        let Some(voxel) = self.voxel_of(p) else {
            return false;
        };
        let reach = (SWOLLEN * self.radius).powi(2);
        let mut balls = self.touching.around(p);
        !self.free[voxel] && !balls.any(|(_, q)| q.distance_squared(p) < reach)
    }
}

impl Level for Closed<'_> {
    fn sign(&self, p: DVec3, tiny: f64) -> i8 {
        match self.skin.sign(p, tiny) {
            1 => 1,
            _ if self.fills(p) => 1,
            own => own,
        }
    }
}

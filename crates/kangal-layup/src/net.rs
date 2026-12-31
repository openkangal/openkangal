// SPDX-License-Identifier: AGPL-3.0-or-later
//! A cloth of threads that do not stretch, laid from a seed point
//! (docs/design/composites.md, "Draping").
//!
//! From the seed the warp and the weft run straight ahead both ways. Every
//! further crossing lies on the skin at one mesh from its two neighbours
//! nearer to the seed. A mesh is a rhombus; its angle says how far the cloth
//! is sheared.

use crate::area::Area;
use crate::error::LayupError;
use crate::skin::{angle_about, Skin, Spot};
use glam::{DMat3, DVec2, DVec3};
use kangal_kernel::parallel;
use std::collections::HashMap;

/// The sine of the angle between two threads at which they lie on each other.
const LOCKED: f64 = 0.02;

/// How far beside a straight mesh, in meshes, a place of the curved skin may lie.
pub(crate) const EDGE: f64 = 0.05;

/// Crossings a cloth may have.
const MOST: usize = 400_000;

/// How a cloth is laid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drape {
    /// Where the cloth touches first.
    pub seed: DVec3,
    /// The first direction of the threads there (fibres, warp).
    pub along: DVec3,
    /// From one thread to the next.
    pub mesh: f64,
}

/// A mesh of the cloth between four crossings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    /// Of the corner with the smallest numbers along warp and weft.
    pub at: [i32; 2],
    /// `at`, one along the warp, across, one along the weft.
    pub corners: [Spot; 4],
    /// The angle between warp and weft less 90 degrees, the sign as well.
    pub shear: f64,
}

/// The crossings of a quarter, and where its threads lock.
type Quarter = (HashMap<[i32; 2], Spot>, Vec<Spot>);

/// A cloth on a skin.
#[derive(Clone, Debug)]
pub struct Net {
    mesh: f64,
    crossings: HashMap<[i32; 2], Spot>,
    /// Their numbers by the cube of one mesh they lie in.
    cubes: HashMap<[i64; 3], Vec<[i32; 2]>>,
    /// Places where the next crossing cannot be: the threads lie on each other
    /// or would change sides.
    pub locked: Vec<Spot>,
}

impl Net {
    /// Lays the cloth as far as `area` goes.
    pub fn drape(skin: &Skin, area: &Area, how: &Drape) -> Result<Net, LayupError> {
        if !(how.mesh > 0.0 && how.mesh.is_finite()) {
            return Err(LayupError::Value("the mesh of the cloth needs a width"));
        }
        let seed = skin.on(how.seed)?;
        if !area.contains(seed.point, seed.normal) {
            return Err(LayupError::SeedOutside);
        }
        let along = how.along.reject_from(seed.normal);
        if along.length() <= 1e-6 * how.along.length() || how.along == DVec3::ZERO {
            return Err(LayupError::Value("the fibres stand square to the surface"));
        }
        let warp = along.normalize();
        let weft = seed.normal.cross(warp);
        let mut net = Net {
            mesh: how.mesh,
            crossings: HashMap::from([([0, 0], seed)]),
            cubes: HashMap::new(),
            locked: Vec::new(),
        };
        for (axis, along) in [(0, warp), (1, weft)] {
            for sign in [1, -1] {
                net.thread(skin, area, axis, sign, along * f64::from(sign))?;
            }
        }
        // Each quarter needs the four threads alone.
        const QUARTERS: [[i32; 2]; 4] = [[1, 1], [-1, 1], [-1, -1], [1, -1]];
        let own = parallel::map(4, |k| net.quarter(skin, area, QUARTERS[k]));
        for quarter in own {
            let (crossings, locked) = quarter?;
            for (at, spot) in crossings {
                net.put(at, spot)?;
            }
            net.locked.extend(locked);
        }
        for (at, spot) in &net.crossings {
            let cube = cube(spot.point, net.mesh);
            net.cubes.entry(cube).or_default().push(*at);
        }
        Ok(net)
    }

    /// Does a mesh around this place still touch the ply?
    fn needed(&self, area: &Area, spot: &Spot) -> bool {
        area.reaches(spot, 2.5 * self.mesh)
    }

    fn put(&mut self, at: [i32; 2], spot: Spot) -> Result<(), LayupError> {
        self.crossings.insert(at, spot);
        if self.crossings.len() > MOST {
            return Err(LayupError::TooFine);
        }
        Ok(())
    }

    /// One of the four threads from the seed. It goes on outside of the ply as
    /// long as the ply may come back beside it.
    fn thread(
        &mut self,
        skin: &Skin,
        area: &Area,
        axis: usize,
        sign: i32,
        along: DVec3,
    ) -> Result<(), LayupError> {
        let (mut spot, mut along) = (self.crossings[&[0, 0]], along);
        let reach = farthest(area, spot.point);
        for n in 1.. {
            let next = skin.stride(spot, along, self.mesh);
            let moved = next.0.point.distance(spot.point);
            // Off the end of the surface it does not get on any more.
            if (moved - self.mesh).abs() > 1e-6 * self.mesh {
                break;
            }
            (spot, along) = next;
            let mut at = [0, 0];
            at[axis] = sign * n;
            self.put(at, spot)?;
            // Threads round a closed skin come back: once around is enough.
            let far = f64::from(n) * self.mesh;
            let left = !self.needed(area, &spot) && spot.point.distance(self.seed()) > reach;
            if left || far > 4.0 * reach {
                break;
            }
        }
        Ok(())
    }

    pub fn seed(&self) -> DVec3 {
        self.crossings[&[0, 0]].point
    }

    /// All crossings between two of the threads, row after row, and where they
    /// lock.
    fn quarter(&self, skin: &Skin, area: &Area, [x, y]: [i32; 2]) -> Result<Quarter, LayupError> {
        let mut own: HashMap<[i32; 2], Spot> = HashMap::new();
        let mut locked = Vec::new();
        let count = |own: fn(i32, i32) -> [i32; 2], sign: i32| {
            (1..)
                .take_while(|n| self.crossings.contains_key(&own(sign, *n)))
                .count() as i32
        };
        let columns = count(|s, n| [s * n, 0], x);
        let rows = count(|s, n| [0, s * n], y);
        let reach = farthest(area, self.seed()) + 3.0 * self.mesh;
        for j in 1..=rows {
            for i in 1..=columns {
                let get = |a: i32, b: i32| {
                    let at = [x * a, y * b];
                    own.get(&at).or_else(|| self.crossings.get(&at)).copied()
                };
                let near = [get(i - 1, j - 1), get(i - 1, j), get(i, j - 1)];
                let [Some(inner), Some(a), Some(b)] = near else {
                    continue;
                };
                if inner.point.distance(self.seed()) > reach {
                    continue;
                }
                // Along the warp first, seen from above, in every quarter.
                let (warp, weft) = (b.point - inner.point, a.point - inner.point);
                let turn = f64::from(x * y) * inner.normal.dot(warp.cross(weft));
                let open = turn > LOCKED * self.mesh * self.mesh;
                let next = open.then(|| crossing(skin, self.mesh, &inner, &a, &b));
                match next.flatten() {
                    Some(spot) => {
                        own.insert([x * i, y * j], spot);
                        if own.len() > MOST {
                            return Err(LayupError::TooFine);
                        }
                    }
                    // Where the ply is, that is; outside it does not matter.
                    None if !self.needed(area, &a) && !self.needed(area, &b) => {}
                    None => {
                        let at = 0.5 * (a.point + b.point);
                        locked.push(skin.near(at, &a));
                    }
                }
            }
        }
        Ok((own, locked))
    }

    pub fn mesh(&self) -> f64 {
        self.mesh
    }

    /// As if the threads had locked before this crossing.
    #[cfg(test)]
    pub(crate) fn forget(&mut self, at: [i32; 2]) {
        self.crossings.remove(&at);
    }

    pub(crate) fn crossings(&self) -> impl Iterator<Item = (&[i32; 2], &Spot)> {
        self.crossings.iter()
    }

    /// The crossing with these numbers along warp and weft.
    pub fn crossing(&self, at: [i32; 2]) -> Option<&Spot> {
        self.crossings.get(&at)
    }

    pub fn cell(&self, [i, j]: [i32; 2]) -> Option<Cell> {
        let get = |a: i32, b: i32| self.crossings.get(&[a, b]).copied();
        let corners = [
            get(i, j)?,
            get(i + 1, j)?,
            get(i + 1, j + 1)?,
            get(i, j + 1)?,
        ];
        let [p, q, _, s] = corners.map(|c| c.point);
        let normal = corners.iter().map(|c| c.normal).sum::<DVec3>();
        let angle = angle_about(normal.normalize_or_zero(), q - p, s - p);
        Some(Cell {
            at: [i, j],
            corners,
            shear: angle.to_degrees() - 90.0,
        })
    }

    /// All meshes, in rising order of their numbers.
    pub fn cells(&self) -> Vec<Cell> {
        let mut at: Vec<[i32; 2]> = self.crossings.keys().copied().collect();
        at.sort_unstable();
        at.into_iter().filter_map(|at| self.cell(at)).collect()
    }

    /// The largest shear (degrees, without sign) of the meshes whose middle
    /// lies in the area, and where.
    pub fn largest_shear(&self, area: &Area) -> Option<(f64, DVec3)> {
        let cells = self.cells().into_iter();
        let inside = cells.filter(|c| {
            let normal = c.corners[0].normal;
            area.contains(c.middle(), normal)
        });
        inside
            .map(|c| (c.shear.abs(), c.middle()))
            .max_by(|a, b| a.0.total_cmp(&b.0))
    }

    /// The mesh a place of the skin lies in, and the place in the cloth laid
    /// flat: millimetres along warp and weft from the seed.
    pub fn flat(&self, p: DVec3) -> Option<(Cell, DVec2)> {
        self.flat_near(p, self.nearest_to(p)?)
    }

    /// The crossing nearest to a place.
    fn nearest_to(&self, p: DVec3) -> Option<[i32; 2]> {
        let off = |at: &[i32; 2]| Some((self.crossings.get(at)?.point.distance(p), *at));
        let least = |all: &mut dyn Iterator<Item = (f64, [i32; 2])>| {
            all.min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
        };
        let [x, y, z] = cube(p, self.mesh);
        let around = (0..27).map(|n| [x + n % 3 - 1, y + n / 3 % 3 - 1, z + n / 9 - 1]);
        let near = around.filter_map(|c| self.cubes.get(&c)).flatten();
        // One within a mesh lies in the cubes around, so none is nearer.
        let found = least(&mut near.filter_map(off)).filter(|f| f.0 <= self.mesh);
        let found = found.or_else(|| least(&mut self.crossings.keys().filter_map(off)));
        found.map(|f| f.1)
    }

    /// The same, looked for around a crossing.
    pub(crate) fn flat_near(&self, p: DVec3, near: [i32; 2]) -> Option<(Cell, DVec2)> {
        let mut best: Option<(f64, Cell, DVec2)> = None;
        for i in near[0] - 2..=near[0] + 1 {
            for j in near[1] - 2..=near[1] + 1 {
                let Some(cell) = self.cell([i, j]) else {
                    continue;
                };
                let Some(st) = cell.within(p) else { continue };
                let out = (st - st.clamp(DVec2::ZERO, DVec2::ONE)).length();
                if best.is_none_or(|(o, ..)| out < o) {
                    best = Some((out, cell, st));
                }
            }
        }
        // The straight mesh and the curved skin differ a little at its edges.
        best.filter(|(out, ..)| *out <= EDGE).map(|(_, cell, st)| {
            let at = DVec2::new(f64::from(cell.at[0]), f64::from(cell.at[1]));
            (cell, (at + st) * self.mesh)
        })
    }

    /// The direction of the warp at a place of the skin.
    pub fn fibre(&self, p: DVec3) -> Option<DVec3> {
        let (cell, _) = self.flat(p)?;
        let [a, b, c, d] = cell.corners.map(|c| c.point);
        let st = cell.within(p)?;
        Some(
            (b - a)
                .lerp(c - d, st.y.clamp(0.0, 1.0))
                .normalize_or_zero(),
        )
    }

    /// How far (degrees, anticlockwise) the warp lies off a direction there.
    pub fn deviation(&self, spot: &Spot, wanted: DVec3) -> Option<f64> {
        let fibre = self.fibre(spot.point)?;
        Some(angle_about(spot.normal, wanted, fibre).to_degrees())
    }
}

impl Cell {
    pub fn middle(&self) -> DVec3 {
        0.25 * self.corners.iter().map(|c| c.point).sum::<DVec3>()
    }

    /// The point at shares of the mesh along warp and weft.
    pub(crate) fn point(&self, st: DVec2) -> DVec3 {
        let [a, b, c, d] = self.corners.map(|c| c.point);
        a.lerp(b, st.x).lerp(d.lerp(c, st.x), st.y)
    }

    /// The shares of the mesh nearest to a point.
    pub(crate) fn within(&self, p: DVec3) -> Option<DVec2> {
        let [a, b, c, d] = self.corners.map(|c| c.point);
        let mut st = DVec2::splat(0.5);
        for _ in 0..20 {
            let ds = (b - a).lerp(c - d, st.y);
            let dt = (d - a).lerp(c - b, st.x);
            let off = p - self.point(st);
            let (ss, tt, both) = (ds.dot(ds), dt.dot(dt), ds.dot(dt));
            let det = ss * tt - both * both;
            if det <= 1e-12 * ss * tt {
                return None;
            }
            let (x, y) = (off.dot(ds), off.dot(dt));
            let step = DVec2::new(tt * x - both * y, ss * y - both * x) / det;
            st += step;
            if !st.is_finite() || st.abs().max_element() > 10.0 {
                return None;
            }
            if step.length() < 1e-12 {
                break;
            }
        }
        Some(st)
    }
}

/// The cube of this size a place lies in.
fn cube(p: DVec3, size: f64) -> [i64; 3] {
    p.to_array().map(|v| (v / size).floor() as i64)
}

/// The largest distance from a point to the contour.
fn farthest(area: &Area, p: DVec3) -> f64 {
    let points = area.loops.iter().flat_map(|l| l.points());
    points.map(|q| q.distance(p)).fold(0.0, f64::max)
}

/// The point of the skin at one mesh from `a` and from `b`, on the other side
/// than `inner`.
fn crossing(skin: &Skin, mesh: f64, inner: &Spot, a: &Spot, b: &Spot) -> Option<Spot> {
    let half = 0.5 * (b.point - a.point);
    // The threads are all but in line.
    if half.length() >= 0.9999 * mesh || half.length() <= 1e-4 * mesh {
        return None;
    }
    let middle = 0.5 * (a.point + b.point);
    let mut p = middle + (middle - inner.point);
    let mut spot = skin.near(p, a);
    for _ in 0..40 {
        let (to_a, to_b) = (p - a.point, p - b.point);
        // Each row is the direction of one distance, and what it lacks.
        let rows = DMat3::from_cols(to_a, to_b, spot.normal).transpose();
        let lacks = DVec3::new(
            0.5 * (mesh * mesh - to_a.length_squared()),
            0.5 * (mesh * mesh - to_b.length_squared()),
            (spot.point - p).dot(spot.normal),
        );
        if rows.determinant().abs() <= 1e-9 * mesh * mesh {
            return None;
        }
        let mut step = rows.inverse() * lacks;
        if step.length() > 0.5 * mesh {
            step *= 0.5 * mesh / step.length();
        }
        p += step;
        spot = skin.near(p, &spot);
        if step.length() <= 1e-11 * mesh {
            break;
        }
    }
    let exact = |q: &Spot| (q.point.distance(spot.point) - mesh).abs() <= 1e-6 * mesh;
    let beyond = (spot.point - middle).dot(middle - inner.point) > 0.0;
    (exact(a) && exact(b) && beyond).then_some(spot)
}

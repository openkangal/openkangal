// SPDX-License-Identifier: AGPL-3.0-or-later
//! What two closed meshes share within a box, measured along straight lines
//! (docs/design/clash.md, "When the exact way gives no answer"): a grid of
//! lines runs through both along each of the three axes, and the stretches
//! inside both add up to the common volume. Where a stretch begins or ends
//! the line leaves a piece of the common boundary behind, so the area comes
//! with it. It always ends, in a time that grows with the triangles, and asks
//! nothing of the shapes but that they are closed.

use glam::{DVec2, DVec3};
use kangal_kernel::bvh::Bvh;
use kangal_kernel::geom::{Mesh, Tri};
use kangal_kernel::interrupt;

/// Where in its cell a line runs: off the middle, so that it does not go
/// along the symmetries of the parts.
const PLACE: DVec2 = DVec2::new(0.4823, 0.5317);

/// A stretch shorter than this is two faces lying on each other.
const TRACE: f64 = 1e-6;

/// A closed mesh the lines run through.
pub(super) struct Cut<'a> {
    mesh: &'a Mesh,
    tree: Bvh,
}

impl<'a> Cut<'a> {
    pub fn new(mesh: &'a Mesh) -> Cut<'a> {
        let hull = |t: &Tri| {
            let [a, b, c] = t.p;
            (a.min(b).min(c), a.max(b).max(c))
        };
        let boxes: Vec<Region> = mesh.tris.iter().map(hull).collect();
        Cut {
            mesh,
            tree: Bvh::new(&boxes),
        }
    }

    /// What `two` share within `region`, seen by `lines` by `lines` lines
    /// along each axis.
    pub fn within(two: &[Cut; 2], region: Region, lines: usize) -> [Along; 3] {
        [0, 1, 2].map(|axis| Grid::new(axis, region, lines).measure(two, region))
    }
}

pub(super) type Region = (DVec3, DVec3);

/// What the lines along one axis found within the region.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Along {
    pub volume: f64,
    /// Of the common boundary, as far as it faces this axis more than the
    /// others.
    pub area: f64,
    /// Whether what is shared goes on under and over the region.
    pub beyond: [bool; 2],
    /// The ends of the longest stretch.
    pub longest: Option<(DVec3, DVec3)>,
}

/// Where a line goes through the boundary of one of the two.
struct Hit {
    line: usize,
    at: f64,
    second: bool,
    /// The area of the boundary this line stands for; 0 where the lines
    /// of another axis do.
    area: f64,
}

/// The lines along `axis` through a region.
struct Grid {
    axis: usize,
    lo: DVec2,
    step: DVec2,
    lines: usize,
    /// The ends of the region along the axis.
    ends: (f64, f64),
}

impl Grid {
    fn new(axis: usize, region: Region, lines: usize) -> Grid {
        let mut grid = Grid {
            axis,
            lo: DVec2::ZERO,
            step: DVec2::ONE,
            lines,
            ends: (region.0[axis], region.1[axis]),
        };
        grid.lo = grid.across(region.0);
        let size = grid.across(region.1) - grid.lo;
        grid.step = (size / lines as f64).max(DVec2::splat(1e-12));
        grid
    }

    /// The two coordinates of `p` across the lines.
    fn across(&self, p: DVec3) -> DVec2 {
        DVec2::new(p[(self.axis + 1) % 3], p[(self.axis + 2) % 3])
    }

    /// Where line `line` runs.
    fn place(&self, line: usize) -> DVec2 {
        let at = DVec2::new((line % self.lines) as f64, (line / self.lines) as f64);
        self.lo + (at + PLACE) * self.step
    }

    /// The point of line `line` at `along` on the axis.
    fn point(&self, line: usize, along: f64) -> DVec3 {
        let across = self.place(line);
        let mut p = DVec3::ZERO;
        p[self.axis] = along;
        p[(self.axis + 1) % 3] = across.x;
        p[(self.axis + 2) % 3] = across.y;
        p
    }

    fn measure(&self, two: &[Cut; 2], region: Region) -> Along {
        // All that lies over or under the region counts: it says what a line
        // is in when it comes to it.
        let (mut lo, mut hi) = region;
        (lo[self.axis], hi[self.axis]) = (f64::NEG_INFINITY, f64::INFINITY);
        let mut hits = Vec::new();
        for (cut, second) in two.iter().zip([false, true]) {
            for (k, i) in cut.tree.overlapping(lo, hi).into_iter().enumerate() {
                if k % 4096 == 0 && interrupt::stopped() {
                    return Along::default();
                }
                self.hit(&cut.mesh.tris[i], second, &mut hits);
            }
        }
        hits.sort_unstable_by(|x, y| x.line.cmp(&y.line).then(x.at.total_cmp(&y.at)));
        self.stretches(&hits)
    }

    /// The lines that go through triangle `t`.
    fn hit(&self, t: &Tri, second: bool, hits: &mut Vec<Hit>) {
        let n = t.normal;
        let along = n[self.axis];
        if along == 0.0 {
            return;
        }
        let corners = t.p.map(|p| self.across(p));
        let heights = t.p.map(|p| p[self.axis]);
        let least = heights.into_iter().fold(f64::INFINITY, f64::min);
        let most = heights.into_iter().fold(f64::NEG_INFINITY, f64::max);
        let cell = |p: DVec2| (p - self.lo) / self.step - PLACE;
        let from = cell(corners[0].min(corners[1]).min(corners[2])).ceil();
        let to = cell(corners[0].max(corners[1]).max(corners[2])).floor();
        let last = (self.lines - 1) as f64;
        if from.x > last || from.y > last || to.x < 0.0 || to.y < 0.0 {
            return;
        }
        let (from, to) = (from.max(DVec2::ZERO), to.min(DVec2::splat(last)));
        // The axis the triangle faces most measures its area: of the three
        // exactly one does.
        let faces = n.abs();
        let main = (0..3).fold(0, |m, k| if faces[k] > faces[m] { k } else { m });
        let area = match main == self.axis {
            true => self.step.x * self.step.y / faces[self.axis],
            false => 0.0,
        };
        for j in from.y as usize..(to.y + 1.0) as usize {
            for i in from.x as usize..(to.x + 1.0) as usize {
                let line = j * self.lines + i;
                let p = self.place(line);
                if !inside(corners, p) {
                    continue;
                }
                let off = p - corners[0];
                let slope = DVec2::new(n[(self.axis + 1) % 3], n[(self.axis + 2) % 3]);
                hits.push(Hit {
                    line,
                    at: (heights[0] - off.dot(slope) / along).clamp(least, most),
                    second,
                    area,
                });
            }
        }
    }

    /// The stretches of the lines inside both, from the sorted hits. A line
    /// that goes into one of the two and does not come out again (a crack
    /// between two faces) tells nothing: the others stand for it.
    fn stretches(&self, hits: &[Hit]) -> Along {
        let mut out = Along::default();
        let (mut good, mut bad) = (0_usize, 0_usize);
        for line in hits.chunk_by(|x, y| x.line == y.line) {
            let second = line.iter().filter(|h| h.second).count();
            let first = line.len() - second;
            if first == 0 || second == 0 {
                continue;
            }
            if first % 2 == 1 || second % 2 == 1 {
                bad += 1;
                continue;
            }
            good += 1;
            let mut within = [false; 2];
            let mut begun: Option<&Hit> = None;
            for h in line {
                within[usize::from(h.second)] ^= true;
                let Some(start) = begun else {
                    begun = (within == [true, true]).then_some(h);
                    continue;
                };
                begun = None;
                out.add(self, start, h);
            }
        }
        if good > 0 {
            let all = (good + bad) as f64 / good as f64;
            out.volume *= all;
            out.area *= all;
        }
        out
    }
}

impl Along {
    /// Adds the part within the region of the stretch between two hits.
    fn add(&mut self, grid: &Grid, from: &Hit, to: &Hit) {
        let (lo, hi) = grid.ends;
        let (start, end) = (from.at.max(lo), to.at.min(hi));
        if end - start <= TRACE {
            return;
        }
        // Where the region cuts it off, it leaves no boundary.
        let cut = [from.at < lo - TRACE, to.at > hi + TRACE];
        for (k, end) in [from, to].into_iter().enumerate() {
            self.beyond[k] |= cut[k];
            self.area += if cut[k] { 0.0 } else { end.area };
        }
        self.volume += (end - start) * grid.step.x * grid.step.y;
        let ends = (grid.point(from.line, start), grid.point(to.line, end));
        let long = |e: (DVec3, DVec3)| e.0.distance(e.1);
        if self.longest.is_none_or(|l| long(ends) > long(l)) {
            self.longest = Some(ends);
        }
    }
}

/// Is `p` in the triangle? Of two triangles on both sides of an edge one
/// has a point on it, never both or neither.
fn inside([a, b, c]: [DVec2; 3], p: DVec2) -> bool {
    let side = |from: DVec2, to: DVec2| {
        let turned = (to.x, to.y) < (from.x, from.y);
        let (from, to) = if turned { (to, from) } else { (from, to) };
        ((to - from).perp_dot(p - from) >= 0.0) != turned
    };
    side(a, b) == side(b, c) && side(b, c) == side(c, a)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_kernel::geom::Frame;
    use kangal_kernel::primitive::{make_box, make_cylinder};
    use kangal_kernel::tess::tessellate_with;
    use kangal_kernel::transform::Transform;
    use std::f64::consts::PI;

    /// The volume, the area and the longest stretch of what both share.
    fn shared(a: &Mesh, b: &Mesh) -> (f64, f64, f64) {
        let (of_a, of_b) = (a.bounds().unwrap(), b.bounds().unwrap());
        let region = (of_a.0.max(of_b.0), of_a.1.min(of_b.1));
        let found = Cut::within(&[Cut::new(a), Cut::new(b)], region, 256);
        let long = |a: &Along| a.longest.map_or(0.0, |(p, q)| p.distance(q));
        (
            found.iter().map(|a| a.volume).sum::<f64>() / 3.0,
            found.iter().map(|a| a.area).sum(),
            found.iter().map(long).fold(0.0, f64::max),
        )
    }

    #[test]
    fn two_boxes_share_the_box_between_them() {
        let a = make_box(&Frame::WORLD, 20.0, 20.0, 10.0).unwrap();
        let b = a.transformed(&Transform::translation(DVec3::new(17.0, 0.0, 0.0)));
        let (volume, area, long) = shared(&tessellate_with(&a, 64), &tessellate_with(&b, 64));
        // 3 x 20 x 10.
        assert!((volume - 600.0).abs() < 1e-6, "{volume}");
        assert!((area - 2.0 * (60.0 + 30.0 + 200.0)).abs() < 1e-6, "{area}");
        assert!((long - 20.0).abs() < 1e-6, "{long}");
        let far = a.transformed(&Transform::translation(DVec3::new(20.0, 0.0, 0.0)));
        let none = shared(&tessellate_with(&a, 64), &tessellate_with(&far, 64));
        assert_eq!(none, (0.0, 0.0, 0.0));
    }

    #[test]
    fn a_region_cuts_what_is_shared_and_says_where_it_goes_on() {
        let a = make_box(&Frame::WORLD, 20.0, 20.0, 10.0).unwrap();
        let mesh = tessellate_with(&a, 64);
        let cuts = [Cut::new(&mesh), Cut::new(&mesh)];
        let region = (DVec3::new(15.0, 5.0, -1.0), DVec3::new(25.0, 8.0, 4.0));
        let [x, y, z] = Cut::within(&cuts, region, 200);
        for along in [x, y, z] {
            // 5 x 3 x 4.
            assert!((along.volume - 60.0).abs() < 0.6, "{along:?}");
        }
        assert_eq!((x.beyond, y.beyond), ([true, false], [true, true]));
        assert_eq!(z.beyond, [false, true]);
        // Only its own faces: at x = 20 and at z = 0.
        assert!((x.area - 12.0).abs() < 0.2 && y.area == 0.0, "{x:?} {y:?}");
        assert!((z.area - 15.0).abs() < 0.2, "{z:?}");
    }

    #[test]
    fn a_pin_across_another_shares_what_the_two_round_faces_hold() {
        // Two equal cylinders at right angles share 16 r³ / 3.
        let r = 5.0;
        let a = make_cylinder(&Frame::WORLD, r, 40.0).unwrap();
        let b = a
            .transformed(&Transform::rotation(DVec3::ZERO, DVec3::X, PI / 2.0).unwrap())
            .transformed(&Transform::translation(DVec3::new(0.0, 20.0, 20.0)));
        let (volume, area, _) = shared(&tessellate_with(&a, 256), &tessellate_with(&b, 256));
        let whole = 16.0 * r * r * r / 3.0;
        assert!((volume - whole).abs() < 0.005 * whole, "{volume} {whole}");
        // 16 r² of surface.
        assert!((area - 16.0 * r * r).abs() < 0.02 * 16.0 * r * r, "{area}");
    }
}

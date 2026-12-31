// SPDX-License-Identifier: AGPL-3.0-or-later
//! A solid cut by a plane: the areas of the cut with their outlines, middles and
//! second moments.

use glam::{DVec2, DVec3};
use kangal_geom::geom::Mesh;
use kangal_geom::profile::{area, contains};

/// Ends of a piece of an outline that are nearer than this part of the solid are one.
const SAME: f64 = 1e-6;

/// One area of a cut, in the axes of [`axes`] from the place it was cut at.
#[derive(Clone, Debug)]
pub(super) struct Slice {
    pub area: f64,
    pub middle: [f64; 2],
    /// `∫ y², ∫ z², ∫ y z` about the middle.
    pub second: [f64; 3],
    /// The outer one first, anticlockwise; holes clockwise.
    pub lines: Vec<Vec<DVec2>>,
}

impl Slice {
    fn new(lines: Vec<Vec<DVec2>>) -> Slice {
        let (mut whole, mut first, mut second) = (0.0, [0.0; 2], [0.0; 3]);
        for line in &lines {
            for (n, a) in line.iter().enumerate() {
                let b = line[(n + 1) % line.len()];
                let cross = a.perp_dot(b);
                whole += cross / 2.0;
                first[0] += cross * (a.x + b.x) / 6.0;
                first[1] += cross * (a.y + b.y) / 6.0;
                second[0] += cross * (a.x * a.x + a.x * b.x + b.x * b.x) / 12.0;
                second[1] += cross * (a.y * a.y + a.y * b.y + b.y * b.y) / 12.0;
                let mixed = a.x * b.y + 2.0 * a.x * a.y + 2.0 * b.x * b.y + b.x * a.y;
                second[2] += cross * mixed / 24.0;
            }
        }
        let [y, z] = first.map(|v| v / whole);
        Slice {
            area: whole,
            middle: [y, z],
            second: [
                second[0] - whole * y * y,
                second[1] - whole * z * z,
                second[2] - whole * y * z,
            ],
            lines,
        }
    }

    /// The sides of the rectangle with these second moments, the smaller first.
    pub fn sides(&self) -> [f64; 2] {
        let [yy, zz, yz] = self.second;
        let (mean, off) = (0.5 * (yy + zz), (0.5 * (yy - zz)).hypot(yz));
        [mean - off, mean + off].map(|i| (12.0 * i.max(0.0) / self.area).sqrt())
    }

    /// Is it `other` but for the part `off`?
    pub fn is_like(&self, other: &Slice, off: f64) -> bool {
        let size = other.second[0] + other.second[1];
        let both = self.second.iter().zip(&other.second);
        (self.area - other.area).abs() <= off * other.area
            && both.into_iter().all(|(a, b)| (a - b).abs() <= off * size)
    }
}

/// The section's `y` and `z` for the way of a bar and about where `z` points.
pub(in crate::thin) fn axes(along: DVec3, up: DVec3) -> [DVec3; 2] {
    let z = (up - along * along.dot(up)).try_normalize();
    let z = z.unwrap_or_else(|| along.any_orthonormal_vector());
    [z.cross(along), z]
}

/// The pieces of outline of a cut, each with the material on its left.
fn pieces(skin: &Mesh, at: DVec3, along: DVec3, [y, z]: [DVec3; 2]) -> Vec<[DVec2; 2]> {
    let mut out = Vec::new();
    for t in &skin.tris {
        let far = t.p.map(|p| (p - at).dot(along));
        let above = far.map(|d| d >= 0.0);
        let Some(lone) = (0..3).find(|k| {
            let others = [above[(k + 1) % 3], above[(k + 2) % 3]];
            others[0] == others[1] && above[*k] != others[0]
        }) else {
            continue;
        };
        // Always from above to below, so that neighbours find the same point.
        let meets = |k: usize| {
            let (a, b) = if above[lone] { (lone, k) } else { (k, lone) };
            let x = t.p[a].lerp(t.p[b], far[a] / (far[a] - far[b])) - at;
            DVec2::new(x.dot(y), x.dot(z))
        };
        let (a, b) = (meets((lone + 1) % 3), meets((lone + 2) % 3));
        if a == b {
            continue;
        }
        let out_of = (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]);
        let way = along.cross(out_of);
        let forward = (b - a).dot(DVec2::new(way.dot(y), way.dot(z))) >= 0.0;
        out.push(if forward { [a, b] } else { [b, a] });
    }
    out
}

/// Pieces put together to closed lines; `None` when one stays open.
fn closed(mut all: Vec<[DVec2; 2]>, same: f64) -> Option<Vec<Vec<DVec2>>> {
    let mut out = Vec::new();
    while let Some([start, mut end]) = all.pop() {
        let mut line = vec![start];
        while end.distance(start) > same {
            let near = all.iter().enumerate();
            let near = near.map(|(n, p)| (n, p[0].distance(end)));
            let (next, far) = near.min_by(|a, b| a.1.total_cmp(&b.1))?;
            if far > same {
                return None;
            }
            line.push(end);
            end = all.swap_remove(next)[1];
        }
        if line.len() > 2 {
            out.push(line);
        }
    }
    Some(out)
}

/// The areas in which the plane through `at` square to `along` cuts the solid with this
/// skin; none where it misses it or the skin is not closed.
pub(super) fn cut(skin: &Mesh, at: DVec3, along: DVec3, up: DVec3) -> Vec<Slice> {
    let own = pieces(skin, at, along, axes(along, up));
    let ends = own.iter().flatten();
    let size = ends.fold(0.0, |s: f64, p| s.max(p.distance(own[0][0])));
    let Some(lines) = closed(own, SAME * size) else {
        return Vec::new();
    };
    let sized: Vec<(f64, Vec<DVec2>)> = (lines.into_iter())
        .map(|line| (area(&line), line))
        .filter(|(area, _)| area.abs() > 1e-9 * size * size)
        .collect();
    let (outer, holes): (Vec<_>, Vec<_>) = sized.into_iter().partition(|(area, _)| *area > 0.0);
    let with_holes = |(_, line): (f64, Vec<DVec2>)| {
        let own = holes.iter().filter(|(_, hole)| contains(&line, hole[0]));
        let own: Vec<_> = own.map(|(_, hole)| hole.clone()).collect();
        Slice::new([vec![line], own].concat())
    };
    outer.into_iter().map(with_holes).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_geom::geom::Frame;
    use kangal_geom::primitive::{make_box, make_cylinder};
    use kangal_geom::tess::tessellate_with;

    #[test]
    fn a_box_and_a_tube_are_cut() {
        let solid = make_box(&Frame::WORLD, 100.0, 10.0, 20.0).unwrap();
        let skin = tessellate_with(&solid, 64);
        let all = cut(&skin, DVec3::new(40.0, 0.0, 0.0), DVec3::X, DVec3::Z);
        assert_eq!(all.len(), 1);
        let s = &all[0];
        assert!((s.area - 200.0).abs() < 1e-9);
        // `y` is `up × along`.
        assert!((s.middle[0] - 5.0).abs() < 1e-9 && (s.middle[1] - 10.0).abs() < 1e-9);
        assert!((s.second[1] - 10.0 * 8000.0 / 12.0).abs() < 1e-6);
        let [small, large] = s.sides();
        assert!((small - 10.0).abs() < 1e-9 && (large - 20.0).abs() < 1e-9);
        assert!(cut(&skin, DVec3::X * 101.0, DVec3::X, DVec3::Z).is_empty());

        let rod = make_cylinder(&Frame::WORLD, 10.0, 50.0).unwrap();
        let bore = make_cylinder(&Frame::WORLD, 6.0, 50.0).unwrap();
        let tube = kangal_geom::boolean::subtract(&rod, &bore).unwrap();
        let skin = tessellate_with(tube.solid().unwrap(), 256);
        let all = cut(&skin, DVec3::Z * 20.0, DVec3::Z, DVec3::Y);
        assert_eq!((all.len(), all[0].lines.len()), (1, 2));
        let want = std::f64::consts::PI * 64.0;
        assert!((all[0].area / want - 1.0).abs() < 1e-3);
    }
}

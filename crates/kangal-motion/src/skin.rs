// SPDX-License-Identifier: AGPL-3.0-or-later
//! The surface of a body for contact: its triangles in a tree of boxes, and
//! small tiles of it that are pressed one by one.

use glam::DVec3;

/// A piece of a surface that is pressed as one.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Tile {
    pub at: DVec3,
    /// Out of the body.
    pub normal: DVec3,
    pub area: f64,
}

#[derive(Clone, Debug)]
struct Node {
    lo: DVec3,
    hi: DVec3,
    /// The triangles of a leaf, or the places of its two halves.
    from: usize,
    to: usize,
    leaf: bool,
}

/// The surface of a body, or a part of it, in the position of the model.
#[derive(Clone, Debug)]
pub struct Skin {
    tiles: Vec<Tile>,
    corners: Vec<[DVec3; 3]>,
    normals: Vec<DVec3>,
    nodes: Vec<Node>,
}

/// Triangles in a leaf.
const LEAF: usize = 6;
/// Halvings of one triangle at most.
const DEEPEST: u32 = 12;

impl Skin {
    /// Of `triangles` between `points`, seen from outside anticlockwise.
    /// They are divided until no side is longer than `most`.
    pub fn new(points: &[DVec3], triangles: &[[u32; 3]], most: f64) -> Skin {
        let corner = |i: u32| points.get(i as usize).copied();
        let whole = |t: &[u32; 3]| Some([corner(t[0])?, corner(t[1])?, corner(t[2])?]);
        let mut corners: Vec<[DVec3; 3]> = triangles.iter().filter_map(whole).collect();
        corners.retain(|[a, b, c]| (*b - *a).cross(*c - *a).length() > 0.0);
        let mut tiles = Vec::new();
        for t in &corners {
            cut(*t, most.max(0.0), DEEPEST, &mut tiles);
        }
        let mut nodes = Vec::new();
        if !corners.is_empty() {
            let all = corners.len();
            split(&mut corners, 0, all, &mut nodes);
        }
        let normals = corners.iter().map(|t| square(t).normalize()).collect();
        Skin {
            tiles,
            corners,
            normals,
            nodes,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.corners.is_empty()
    }

    pub(crate) fn tiles(&self) -> &[Tile] {
        &self.tiles
    }

    /// The corners of the box around it.
    pub(crate) fn extent(&self) -> [DVec3; 2] {
        self.nodes
            .first()
            .map_or([DVec3::ZERO; 2], |n| [n.lo, n.hi])
    }

    /// The place nearest to `p`, when it is within `reach`, and the normal
    /// there.
    pub(crate) fn nearest(&self, p: DVec3, reach: f64) -> Option<(DVec3, DVec3)> {
        let mut best = reach * reach;
        let mut found = None;
        let mut open: Vec<usize> = (0..self.nodes.len().min(1)).collect();
        while let Some(n) = open.pop() {
            let node = &self.nodes[n];
            if away(node, p) >= best {
                continue;
            }
            if node.leaf {
                for i in node.from..node.to {
                    let q = closest(&self.corners[i], p);
                    let d = p.distance_squared(q);
                    if d < best {
                        best = d;
                        found = Some((q, self.normals[i]));
                    }
                }
                continue;
            }
            // The nearer half is looked at first.
            let (a, b) = (node.from, node.to);
            if away(&self.nodes[a], p) < away(&self.nodes[b], p) {
                open.extend([b, a]);
            } else {
                open.extend([a, b]);
            }
        }
        found
    }
}

/// Twice the area of a triangle, along its normal.
fn square(t: &[DVec3; 3]) -> DVec3 {
    (t[1] - t[0]).cross(t[2] - t[0])
}

/// Halves the longest side until none is longer than `most`.
fn cut(t: [DVec3; 3], most: f64, left: u32, out: &mut Vec<Tile>) {
    let side = |i: usize| t[i].distance(t[(i + 1) % 3]);
    let longest = (0..3)
        .max_by(|&i, &j| side(i).total_cmp(&side(j)))
        .unwrap_or(0);
    if left == 0 || most == 0.0 || side(longest) <= most {
        let s = square(&t);
        out.push(Tile {
            at: (t[0] + t[1] + t[2]) / 3.0,
            normal: s.normalize_or_zero(),
            area: 0.5 * s.length(),
        });
        return;
    }
    let [a, b, c] = [0, 1, 2].map(|k| t[(longest + k) % 3]);
    let m = 0.5 * (a + b);
    cut([a, m, c], most, left - 1, out);
    cut([m, b, c], most, left - 1, out);
}

/// The square of the distance from `p` to the box of `n`.
fn away(n: &Node, p: DVec3) -> f64 {
    p.distance_squared(p.clamp(n.lo, n.hi))
}

/// Makes the node of the triangles `from..to`, which it sorts; its place.
fn split(t: &mut [[DVec3; 3]], from: usize, to: usize, out: &mut Vec<Node>) -> usize {
    let own = &t[from..to];
    let points = own.iter().flatten();
    let far = (DVec3::INFINITY, DVec3::NEG_INFINITY);
    let (lo, hi) = points.fold(far, |(lo, hi), p| (lo.min(*p), hi.max(*p)));
    let place = out.len();
    out.push(Node {
        lo,
        hi,
        from,
        to,
        leaf: true,
    });
    if to - from > LEAF {
        let size = (hi - lo).to_array();
        let axis = (0..3)
            .max_by(|&i, &j| size[i].total_cmp(&size[j]))
            .unwrap_or(0);
        let middle = |t: &[DVec3; 3]| t[0][axis] + t[1][axis] + t[2][axis];
        t[from..to].sort_by(|a, b| middle(a).total_cmp(&middle(b)));
        let half = (from + to) / 2;
        let a = split(t, from, half, out);
        let b = split(t, half, to, out);
        let node = &mut out[place];
        (node.from, node.to, node.leaf) = (a, b, false);
    }
    place
}

/// The place of a triangle nearest to `p`: inside, or on the nearest side.
fn closest(t: &[DVec3; 3], p: DVec3) -> DVec3 {
    let n = square(t);
    let inside = (0..3).all(|i| {
        let (a, b) = (t[i], t[(i + 1) % 3]);
        n.cross(b - a).dot(p - a) >= 0.0
    });
    if inside {
        return p - n * (n.dot(p - t[0]) / n.length_squared());
    }
    let on_side = |i: usize| {
        let (a, b) = (t[i], t[(i + 1) % 3]);
        let way = b - a;
        a + way * ((p - a).dot(way) / way.length_squared()).clamp(0.0, 1.0)
    };
    let sides = [on_side(0), on_side(1), on_side(2)];
    sides
        .into_iter()
        .min_by(|a, b| p.distance_squared(*a).total_cmp(&p.distance_squared(*b)))
        .unwrap_or(t[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plate of 10 by 10 at z = 0 that faces up, of `n` by `n` squares.
    fn plate(n: u32) -> Skin {
        let step = 10.0 / f64::from(n);
        let mut points = Vec::new();
        for i in 0..=n {
            for j in 0..=n {
                points.push(DVec3::new(f64::from(i) * step, f64::from(j) * step, 0.0));
            }
        }
        let mut triangles = Vec::new();
        for i in 0..n {
            for j in 0..n {
                let a = i * (n + 1) + j;
                let b = a + n + 1;
                triangles.extend([[a, b, b + 1], [a, b + 1, a + 1]]);
            }
        }
        Skin::new(&points, &triangles, 1.5)
    }

    #[test]
    fn the_tiles_cover_the_surface() {
        for n in [1, 4] {
            let skin = plate(n);
            let area: f64 = skin.tiles().iter().map(|t| t.area).sum();
            assert!((area - 100.0).abs() < 1e-9);
            assert!(skin.tiles().iter().all(|t| t.normal == DVec3::Z));
            assert!(skin.tiles().len() > 80);
        }
    }

    #[test]
    fn the_tree_finds_what_a_look_at_all_triangles_finds() {
        let skin = plate(7);
        for i in 0..50 {
            let f = f64::from(i);
            let p = DVec3::new(
                (f * 1.7) % 14.0 - 2.0,
                (f * 2.9) % 13.0 - 1.0,
                f * 0.05 - 1.0,
            );
            let want = p.clamp(DVec3::ZERO, DVec3::new(10.0, 10.0, 0.0));
            let (q, n) = skin.nearest(p, 100.0).unwrap();
            assert!(q.distance(want) < 1e-12, "{p}: {q}");
            assert_eq!(n, DVec3::Z);
        }
        assert!(skin.nearest(DVec3::new(5.0, 5.0, 3.0), 2.0).is_none());
    }
}

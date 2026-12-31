// SPDX-License-Identifier: AGPL-3.0-or-later
//! The triangles of a body in a tree of boxes, and the smallest gap between two
//! such bodies of which one is moved (docs/design/way-out.md, "The gap").
//! The tree of the moved body is made once: only its boxes are turned.

use super::motion::Pose;
use glam::{DMat3, DVec3};
use kangal_kernel::triangle::triangle_distance;

pub type Tri = [DVec3; 3];

/// Triangles in one box at the bottom of the tree.
const LEAF: usize = 4;

#[derive(Clone, Copy, Debug)]
struct Node {
    middle: DVec3,
    half: DVec3,
    /// The triangles below it.
    from: usize,
    to: usize,
    /// Its second half; the first one is the next node. 0: a leaf.
    second: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Tree {
    tris: Vec<Tri>,
    /// The middle and the half size of the box of each.
    boxes: Vec<(DVec3, DVec3)>,
    nodes: Vec<Node>,
}

pub fn bounds(tris: &[Tri]) -> (DVec3, DVec3) {
    let start = (DVec3::INFINITY, DVec3::NEG_INFINITY);
    let all = tris.iter().flatten();
    all.fold(start, |(lo, hi), p| (lo.min(*p), hi.max(*p)))
}

fn box_of(t: &Tri) -> (DVec3, DVec3) {
    let (lo, hi) = (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]));
    ((lo + hi) / 2.0, (hi - lo) / 2.0)
}

impl Tree {
    pub fn new(mut tris: Vec<Tri>) -> Tree {
        let mut nodes = Vec::new();
        let n = tris.len();
        if n > 0 {
            build(&mut tris, 0, n, &mut nodes);
        }
        let boxes = tris.iter().map(box_of).collect();
        Tree { tris, boxes, nodes }
    }

    pub fn tris(&self) -> &[Tri] {
        &self.tris
    }

    /// The gap between this body and `other`, which stands at `pose`: exact
    /// where it is less than `enough`, else at least `enough`. Below `least` it
    /// is not looked for how small it is; 0 where they cross.
    pub fn gap(&self, other: &Tree, pose: &Pose, enough: f64, least: f64) -> f64 {
        let (Some(a), Some(b)) = (self.nodes.first(), other.nodes.first()) else {
            return enough;
        };
        let turn = DMat3::from_quat(pose.turn);
        let widen = DMat3::from_cols(turn.x_axis.abs(), turn.y_axis.abs(), turn.z_axis.abs());
        let apart = |a: &Node, b: &Node| {
            let middle = turn * b.middle + pose.at;
            let open = (middle - a.middle).abs() - a.half - widen * b.half;
            open.max(DVec3::ZERO).length()
        };
        let mut best = enough;
        let mut open = vec![(0, 0, apart(a, b))];
        while let Some((i, j, near)) = open.pop() {
            if near >= best {
                continue;
            }
            let (a, b) = (&self.nodes[i], &other.nodes[j]);
            if a.second == 0 && b.second == 0 {
                for t in &other.tris[b.from..b.to] {
                    let t = t.map(|p| turn * p + pose.at);
                    let (middle, half) = box_of(&t);
                    for k in a.from..a.to {
                        let (m, h) = self.boxes[k];
                        let open = ((middle - m).abs() - h - half).max(DVec3::ZERO);
                        if open.length_squared() < best * best {
                            best = best.min(triangle_distance(&self.tris[k], &t).0);
                        }
                    }
                }
                if best < least {
                    return best;
                }
                continue;
            }
            // The larger one is opened, its nearer half looked at first.
            let first =
                b.second == 0 || (a.second != 0 && a.half.max_element() >= b.half.max_element());
            let halves = match first {
                true => [(i + 1, j), (a.second, j)],
                false => [(i, j + 1), (i, b.second)],
            };
            let [x, y] = halves.map(|(i, j)| (i, j, apart(&self.nodes[i], &other.nodes[j])));
            match x.2 <= y.2 {
                true => open.extend([y, x]),
                false => open.extend([x, y]),
            }
        }
        best
    }

    /// Is `p` inside this closed body? A ray in a skew direction crosses it an
    /// odd number of times.
    pub fn holds(&self, p: DVec3) -> bool {
        let Some(all) = self.nodes.first() else {
            return false;
        };
        if (p - all.middle).abs().cmpgt(all.half).any() {
            return false;
        }
        let skew = DVec3::new(0.5773, 0.5774, 0.5775).normalize();
        let far = p + skew * (4.0 * all.half.length() + 1.0);
        let through = |t: &&Tri| kangal_kernel::triangle::segment_hits(p, far, t);
        self.tris.iter().filter(through).count() % 2 == 1
    }

    /// Some point of it.
    pub fn point(&self) -> Option<DVec3> {
        self.tris.first().map(|t| t[0])
    }
}

/// Puts the tree of `tris[from..to]` at the end of `nodes`.
fn build(tris: &mut [Tri], from: usize, to: usize, nodes: &mut Vec<Node>) {
    let (lo, hi) = bounds(&tris[from..to]);
    let at = nodes.len();
    nodes.push(Node {
        middle: (lo + hi) / 2.0,
        half: (hi - lo) / 2.0,
        from,
        to,
        second: 0,
    });
    if to - from <= LEAF {
        return;
    }
    let size = hi - lo;
    let axis = (0..3).fold(0, |b, k| if size[k] > size[b] { k } else { b });
    let key = |t: &Tri| t[0][axis] + t[1][axis] + t[2][axis];
    let half = (to - from) / 2;
    tris[from..to].select_nth_unstable_by(half, |a, b| key(a).total_cmp(&key(b)));
    build(tris, from, from + half, nodes);
    nodes[at].second = nodes.len();
    build(tris, from + half, to, nodes);
}

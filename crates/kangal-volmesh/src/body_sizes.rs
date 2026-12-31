// SPDX-License-Identifier: AGPL-3.0-or-later
//! A size inside another body, whatever its shape: the body stands there
//! only to say "fine here", and may be one that is not meshed. Inside is
//! where the winding number of its triangles is above one half, so a small
//! gap in them does no harm.
//!
//! Design: `docs/design/mesh-sizing.md`.

use crate::MeshError;
use glam::DVec3;
use kangal_voxel::triangle_tree::Tree;
use std::fmt;
use std::sync::Arc;

/// The outside of a body as triangles, to ask how far away it is.
pub struct BodySkin {
    tree: Tree,
    low: DVec3,
    high: DVec3,
    count: usize,
    /// The same for the same triangles.
    print: u64,
}

impl BodySkin {
    /// Of closed triangles, counter-clockwise seen from outside; `None`
    /// without any, or with one that has no place.
    pub fn new(triangles: Vec<[DVec3; 3]>) -> Option<BodySkin> {
        let no_place = |p: &DVec3| !p.is_finite();
        if triangles.is_empty() || triangles.iter().flatten().any(no_place) {
            return None;
        }
        let (mut low, mut high) = (triangles[0][0], triangles[0][0]);
        let mut print: u64 = 0xcbf2_9ce4_8422_2325;
        for p in triangles.iter().flatten() {
            low = low.min(*p);
            high = high.max(*p);
            for x in p.to_array() {
                print = (print ^ x.to_bits()).wrapping_mul(0x0100_0000_01b3);
            }
        }
        Some(BodySkin {
            count: triangles.len(),
            tree: Tree::new(triangles),
            low,
            high,
            print,
        })
    }

    /// The distance of `p` to the body, 0 inside; `most` when it is not
    /// nearer.
    pub fn distance(&self, p: DVec3, most: f64) -> f64 {
        let away = p.distance(p.clamp(self.low, self.high));
        if away >= most {
            return most;
        }
        if away == 0.0 && self.tree.winding(p) > 0.5 {
            return 0.0;
        }
        self.tree.distance(p, most)
    }
}

impl PartialEq for BodySkin {
    fn eq(&self, other: &BodySkin) -> bool {
        self.count == other.count && self.print == other.print
    }
}

// Settings of a mesh are compared by their texts: the triangles themselves
// would be megabytes.
impl fmt::Debug for BodySkin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "BodySkin({} {:016x})", self.count, self.print)
    }
}

/// A size inside a body and up to `beyond` around it; farther away it grows.
#[derive(Clone, Debug, PartialEq)]
pub struct BodySize {
    pub skin: Arc<BodySkin>,
    pub beyond: f64,
    pub size: f64,
}

impl BodySize {
    pub(crate) fn check(&self) -> Result<(), MeshError> {
        let bad = |what: &str| Err(MeshError::BadInput(what.to_owned()));
        if !(self.size > 0.0 && self.size.is_finite()) {
            return bad("the size in a body must be positive");
        }
        if !(self.beyond >= 0.0 && self.beyond.is_finite()) {
            return bad("a size cannot reach less than 0 beyond its body");
        }
        Ok(())
    }

    /// The smaller of `best` and what this asks for at `p`, growing by
    /// `slope` per length.
    pub(crate) fn lowest(&self, p: DVec3, slope: f64, best: f64) -> f64 {
        if self.size >= best {
            return best;
        }
        // Farther away it asks for more than that.
        let most = (best - self.size) / slope + self.beyond;
        let away = self.skin.distance(p, most) - self.beyond;
        best.min(self.size + slope * away.max(0.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box as twelve triangles.
    fn block(low: DVec3, high: DVec3) -> Vec<[DVec3; 3]> {
        let at = |i: usize| {
            let pick = |bit: usize, k: usize| if i >> bit & 1 == 1 { high[k] } else { low[k] };
            DVec3::new(pick(0, 0), pick(1, 1), pick(2, 2))
        };
        let quads = [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ];
        let two = |q: [usize; 4]| {
            let [a, b, c, d] = q.map(at);
            [[a, b, c], [a, c, d]]
        };
        quads.into_iter().flat_map(two).collect()
    }

    #[test]
    fn a_body_holds_its_size_inside_and_grows_outside() {
        let skin = BodySkin::new(block(DVec3::ZERO, DVec3::new(20.0, 10.0, 4.0))).unwrap();
        let body = BodySize {
            skin: Arc::new(skin),
            beyond: 0.0,
            size: 1.0,
        };
        let at = |b: &BodySize, x, y, z| b.lowest(DVec3::new(x, y, z), 0.5, 5.0);
        // In its middle, far from every triangle too.
        assert_eq!(at(&body, 10.0, 5.0, 2.0), 1.0);
        assert_eq!(at(&body, 1.0, 9.0, 3.0), 1.0);
        assert!((at(&body, 10.0, 5.0, 8.0) - 3.0).abs() < 1e-9);
        // 3 and 4 off an edge: 5 away.
        assert!((at(&body, 23.0, 5.0, 8.0) - 3.5).abs() < 1e-9);
        assert_eq!(at(&body, 10.0, 5.0, 20.0), 5.0);
        let wider = BodySize {
            beyond: 2.0,
            ..body
        };
        assert!((at(&wider, 10.0, 5.0, 8.0) - 2.0).abs() < 1e-9);
        assert_eq!(at(&wider, 10.0, 5.0, 5.5), 1.0);
    }

    #[test]
    fn a_skin_is_known_by_its_triangles() {
        let of = |x: f64| BodySkin::new(block(DVec3::ZERO, DVec3::splat(x))).unwrap();
        assert_eq!(of(2.0), of(2.0));
        assert_ne!(of(2.0), of(3.0));
        assert_eq!(format!("{:?}", of(2.0)), format!("{:?}", of(2.0)));
        assert!(BodySkin::new(Vec::new()).is_none());
        assert!(BodySkin::new(vec![[DVec3::NAN; 3]]).is_none());
    }
}

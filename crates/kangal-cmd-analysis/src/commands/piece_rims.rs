// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a piece hangs on the rest of its body, from the faces of the piece
//! (docs/design/impact-cases.md, "A piece that breaks off"): the edges they
//! share with other faces close to rims, and the body breaks along the one
//! nearest to the axis it turns about. A blade clicked without its tip has a
//! rim at the tip too.

use crate::analysis::Piece;
use glam::DVec3;
use kangal_kernel::brep::Solid;
use std::collections::BTreeMap;

/// An edge is read at so many places.
const PLACES: usize = 16;

/// A closed row of edges.
#[derive(Clone, Debug)]
struct Rim {
    places: Vec<DVec3>,
    /// Square to it, from the rest to the piece; its length is the area.
    toward: DVec3,
}

/// The rims of some faces of a solid.
#[derive(Clone, Debug, Default)]
pub(super) struct Rims {
    rims: Vec<Rim>,
    /// Places on the edges of all of them.
    places: Vec<DVec3>,
}

/// The first of the group `v` is in.
fn root(groups: &BTreeMap<usize, usize>, mut v: usize) -> usize {
    while let Some(next) = groups.get(&v).filter(|n| **n != v) {
        v = *next;
    }
    v
}

impl Rims {
    pub(super) fn of(solid: &Solid, faces: &[usize]) -> Rims {
        let mut out = Rims::default();
        let mut uses: BTreeMap<usize, usize> = BTreeMap::new();
        let used = faces.iter().filter_map(|f| solid.faces.get(*f));
        let used: Vec<_> = used.flat_map(|f| f.loops.iter().flatten()).collect();
        for c in &used {
            *uses.entry(c.edge).or_default() += 1;
        }
        // What only one of them has is where another face begins.
        let edges = used.iter().filter(|c| !solid.edges[c.edge].seam);
        let free: Vec<_> = edges.filter(|c| uses[&c.edge] == 1).collect();
        let mut groups: BTreeMap<usize, usize> = BTreeMap::new();
        for c in &free {
            let e = &solid.edges[c.edge];
            let [a, b] = [e.start, e.end].map(|v| root(&groups, v));
            groups.insert(a, b);
            groups.entry(b).or_insert(b);
        }
        let mut each: BTreeMap<usize, Vec<Vec<DVec3>>> = BTreeMap::new();
        for c in &free {
            let e = &solid.edges[c.edge];
            let at = |i: usize| e.eval(e.t0 + (e.t1 - e.t0) * i as f64 / PLACES as f64);
            let mut row: Vec<DVec3> = (0..=PLACES).map(at).collect();
            if c.reversed {
                row.reverse();
            }
            each.entry(root(&groups, e.start)).or_default().push(row);
        }
        for rows in each.into_values() {
            let places: Vec<DVec3> = rows.iter().flatten().copied().collect();
            let middle = middle(&places);
            let turn = |w: &[DVec3]| 0.5 * (w[0] - middle).cross(w[1] - middle);
            // The faces look outwards and lie on the left of their edges.
            let toward = rows.iter().flat_map(|r| r.windows(2)).map(turn).sum();
            out.rims.push(Rim { places, toward });
        }
        for c in &used {
            let e = &solid.edges[c.edge];
            let at = |i: usize| e.eval(e.t0 + (e.t1 - e.t0) * i as f64 / PLACES as f64);
            out.places.extend((0..=PLACES).map(at));
        }
        out
    }

    /// The piece when its body turns about the line through `through` along
    /// `axis`; `None` when the faces close or no rim has a side.
    pub(super) fn piece(&self, through: DVec3, axis: DVec3) -> Option<Piece> {
        let far = |rim: &&Rim| {
            let arm = |p: &DVec3| (*p - through).cross(axis).length();
            rim.places.iter().map(arm).sum::<f64>() / rim.places.len().max(1) as f64
        };
        let rim = self.rims.iter().min_by(|a, b| far(a).total_cmp(&far(b)))?;
        let toward = rim.toward.try_normalize()?;
        let up = |p: &DVec3| p.dot(toward);
        // Beyond all of the rim: what it stands on is not of the piece.
        let top = rim.places.iter().map(up).fold(f64::MIN, f64::max);
        let middle = middle(&rim.places);
        let at = middle + (top - up(&middle)) * toward;
        let of = self.places.iter().max_by(|a, b| up(a).total_cmp(&up(b)))?;
        (up(of) > top).then(|| Piece {
            at: at.to_array(),
            toward: toward.to_array(),
            of: Some(of.to_array()),
        })
    }
}

fn middle(places: &[DVec3]) -> DVec3 {
    places.iter().sum::<DVec3>() / places.len().max(1) as f64
}

/// The line most of the round faces of `solid` are about, by their area: a
/// point and the direction. `axis` and `area` tell those of a face.
pub(super) fn main_axis(
    count: usize,
    axis: impl Fn(usize) -> Option<(DVec3, DVec3)>,
    area: impl Fn(usize) -> f64,
) -> Option<(DVec3, DVec3)> {
    /// Two lines are one within this, mm and rad.
    const ONE: f64 = 1e-3;
    let mut lines: Vec<((DVec3, DVec3), f64)> = Vec::new();
    for face in 0..count {
        let Some((point, along)) = axis(face) else {
            continue;
        };
        let Some(along) = along.try_normalize() else {
            continue;
        };
        let same = |l: &&mut ((DVec3, DVec3), f64)| {
            let (p, d) = l.0;
            d.cross(along).length() < ONE && (point - p).cross(d).length() < ONE
        };
        match lines.iter_mut().find(same) {
            Some(own) => own.1 += area(face),
            None => lines.push(((point, along), area(face))),
        }
    }
    let most = lines.into_iter().max_by(|a, b| a.1.total_cmp(&b.1));
    most.map(|l| l.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    fn circle(z: f64, r: f64, on: DVec3, turn: f64) -> Rim {
        let at = |i: usize| {
            let (s, c) = (turn * TAU * i as f64 / 32.0).sin_cos();
            on + DVec3::new(r * c, r * s, z)
        };
        let places: Vec<DVec3> = (0..32).map(at).collect();
        Rim {
            places,
            toward: turn * DVec3::Z,
        }
    }

    /// A pin on a wheel that turns about X, its side alone clicked.
    #[test]
    fn it_breaks_along_the_rim_nearest_to_the_axis() {
        let rims = [
            circle(50.0, 2.0, DVec3::ZERO, 1.0),
            circle(20.0, 3.0, DVec3::ZERO, 1.0),
        ];
        let places = rims.iter().flat_map(|r| r.places.clone()).collect();
        let own = Rims {
            rims: rims.to_vec(),
            places,
        };
        let piece = own.piece(DVec3::ZERO, DVec3::X).unwrap();
        assert!((piece.at[2] - 20.0).abs() < 1e-9 && piece.toward == [0.0, 0.0, 1.0]);
        assert!((piece.of.unwrap()[2] - 50.0).abs() < 1e-9);
        assert!(Rims::default().piece(DVec3::ZERO, DVec3::X).is_none());
    }

    #[test]
    fn the_axis_is_that_of_the_largest_round_faces() {
        let axes = [
            Some((DVec3::ZERO, DVec3::Z)),
            Some((DVec3::new(30.0, 0.0, 0.0), DVec3::Z)),
            None,
            Some((DVec3::new(0.0, 0.0, 9.0), -DVec3::Z)),
        ];
        let areas = [40.0, 60.0, 500.0, 30.0];
        let (point, along) = main_axis(4, |f| axes[f], |f| areas[f]).unwrap();
        assert_eq!((point, along), (DVec3::ZERO, DVec3::Z));
        assert!(main_axis(0, |_| None, |_| 0.0).is_none());
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! The plate about the hole of a bolt, read from its solid: how thick it is and
//! how near its edges and other holes are, for the shank that leans on it
//! (docs/design/fastening.md, "A shank that carries shear").

use super::strong::{Metal, Strong};
use crate::build::Shape;
use glam::DVec3;
use kangal_analysis::fastening::bolt::Plate;
use kangal_kernel::surface::Surface;

/// How far a hole may lie beside its bolt, as a part of the diameter.
const BESIDE: f64 = 0.25;
/// A wider bore is no hole of the shank, as that for a sunk head, in
/// diameters.
const WIDEST: f64 = 1.5;
/// The triangles of a round wall run this much inside of it, as a part of
/// its radius.
const COARSE: f64 = 0.1;

/// The way along `axis` a set of triangles covers.
type Along = [f64; 2];

/// A plate and the walls of its hole along the bolt, one after the other.
#[derive(Clone, Debug)]
pub(super) struct Hole {
    pub plate: Plate,
    pub walls: Vec<Along>,
}

impl Hole {
    /// The longest one: a fork leans on one of its two walls.
    pub(super) fn wall(&self) -> Along {
        longest(&self.walls).unwrap_or_default()
    }
}

struct Round {
    face: usize,
    /// Its axis from that of the bolt, square to both, and its radius.
    off: DVec3,
    radius: f64,
}

/// The round walls of `shape` along the line.
fn rounds(shape: &Shape, from: DVec3, along: DVec3) -> Vec<Round> {
    let faces = shape.solid.faces.iter().enumerate();
    let of = |(face, f): (usize, &kangal_kernel::brep::Face)| match &f.surface {
        Surface::Cylinder(c) if c.frame.z.dot(along).abs() > 0.999 => Some(Round {
            face,
            off: (c.frame.origin - from).reject_from_normalized(along),
            radius: c.radius,
        }),
        _ => None,
    };
    faces.filter_map(of).collect()
}

/// The pieces `all` cover together, in their order.
fn joined(mut all: Vec<Along>) -> Vec<Along> {
    all.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut joined: Vec<Along> = Vec::new();
    for [low, high] in all {
        match joined.last_mut() {
            Some(last) if low <= last[1] + 1e-6 => last[1] = last[1].max(high),
            _ => joined.push([low, high]),
        }
    }
    joined
}

fn longest(walls: &[Along]) -> Option<Along> {
    let long = |w: &Along| w[1] - w[0];
    let all = walls.iter().copied();
    all.max_by(|a, b| long(a).total_cmp(&long(b)))
}

/// How near the piece from `a` to `b` comes to the line through `from`.
fn nearest(a: DVec3, b: DVec3, from: DVec3, along: DVec3) -> f64 {
    let [a, b] = [a, b].map(|p| (p - from).reject_from_normalized(along));
    let way = b - a;
    let square = way.length_squared();
    let t = if square > 0.0 {
        (-a.dot(way) / square).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (a + t * way).length()
}

/// The plate of `shape` about a bolt of `diameter` along `axis`; else why it
/// is not known.
pub(super) fn plate_of(
    shape: &Shape,
    axis: [DVec3; 2],
    diameter: f64,
    strong: Strong,
) -> Result<Hole, &'static str> {
    let along = (axis[1] - axis[0]).normalize_or_zero();
    let from = axis[0];
    let rounds = rounds(shape, from, along);
    let own =
        |r: &&Round| r.off.length() <= BESIDE * diameter && r.radius <= 0.5 * WIDEST * diameter;
    let holes: Vec<&Round> = rounds.iter().filter(own).collect();
    let widest = holes.iter().map(|r| r.radius).fold(0.0, f64::max);
    if holes.is_empty() {
        return Err("has no round hole about the shank");
    }
    if 2.0 * widest < diameter * (1.0 - 1e-6) {
        return Err("holds the bolt by a thread");
    }
    let tensile = strong
        .tensile
        .filter(|_| strong.yielding > 0.0)
        .ok_or("has no yield and tensile strength")?;
    let tris = &shape.mesh.tris;
    let reach = |t: &kangal_kernel::geom::Tri| -> Along {
        let at = t.p.map(|p| (p - from).dot(along));
        [
            at.into_iter().fold(f64::INFINITY, f64::min),
            at.into_iter().fold(f64::NEG_INFINITY, f64::max),
        ]
    };
    let is_hole = |face: u32| holes.iter().any(|h| h.face == face as usize);
    let walls = joined(tris.iter().filter(|t| is_hole(t.face)).map(reach).collect());
    let [low, high] = longest(&walls).ok_or("has no round hole about the shank")?;
    let slack = 1e-3 * (high - low);
    let mut edge = f64::INFINITY;
    let mut next: Option<f64> = None;
    let mut near: Vec<f64> = vec![f64::INFINITY; shape.solid.faces.len()];
    for t in tris.iter().filter(|t| !is_hole(t.face)) {
        let [a, b] = reach(t);
        if a < high - slack && b > low + slack {
            let own = [(0, 1), (1, 2), (2, 0)].map(|(i, j)| nearest(t.p[i], t.p[j], from, along));
            let own = own.into_iter().fold(f64::INFINITY, f64::min);
            if let Some(face) = near.get_mut(t.face as usize) {
                *face = face.min(own);
            }
        }
    }
    // Another hole looks here with its near side; an outer round does not.
    let looks = |r: &&Round| {
        let gap = near[r.face] - (r.off.length() - r.radius);
        gap.abs() < COARSE * r.radius
    };
    let others: Vec<&Round> = rounds.iter().filter(looks).collect();
    for (face, near) in near.iter().enumerate().filter(|n| n.1.is_finite()) {
        let round = rounds.iter().find(|r| r.face == face);
        // The far half of a hole has the axis of the near one.
        let other = round.filter(|r| others.iter().any(|o| (o.off - r.off).length() < 1e-6));
        match other.map(|r| r.off.length()) {
            Some(away) => next = Some(next.map_or(away, |n: f64| n.min(away))),
            None => edge = edge.min(*near),
        }
    }
    if !edge.is_finite() {
        return Err("has no edge beside the hole");
    }
    let plate = Plate {
        thickness: high - low,
        hole: 2.0 * widest,
        edge,
        next,
        tensile: match strong.metal {
            Metal::Structural => tensile,
            _ => Plate::reduced(strong.yielding, tensile),
        },
    };
    Ok(Hole { plate, walls })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fork_counts_its_thicker_wall_and_a_split_wall_is_one() {
        let halves = vec![[0.0, 5.0], [0.0, 5.0], [5.0, 8.0], [20.0, 24.0]];
        let walls = joined(halves);
        assert_eq!(walls, [[0.0, 8.0], [20.0, 24.0]]);
        assert_eq!(longest(&walls), Some([0.0, 8.0]));
        assert_eq!(longest(&[]), None);
    }

    #[test]
    fn an_edge_is_as_near_as_its_nearest_point() {
        let near = |a: [f64; 3], b: [f64; 3]| nearest(a.into(), b.into(), DVec3::ZERO, DVec3::Z);
        assert!((near([15.0, -50.0, 0.0], [15.0, 50.0, 12.0]) - 15.0).abs() < 1e-12);
        assert!((near([3.0, 4.0, 0.0], [3.0, 4.0, 12.0]) - 5.0).abs() < 1e-12);
        assert!((near([3.0, 4.0, 0.0], [6.0, 8.0, 0.0]) - 5.0).abs() < 1e-12);
    }
}

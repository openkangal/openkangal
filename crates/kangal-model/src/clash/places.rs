// SPDX-License-Identifier: AGPL-3.0-or-later
//! The common volumes of two closed meshes, each by itself (docs/design/
//! clash.md, "When the exact way gives no answer"). A common volume has a
//! crossing of two triangles on its rim, or is a whole piece of one part
//! inside the other. Small cubes are laid around each of these, and from cube
//! to cube on through all that is shared; the lines of [`super::lines`] run
//! closely through every cube. So a pin that grazes a large plate is not
//! passed by. What even those lines could miss is told as [`Seen::open`].

use super::lines::{Along, Cut};
use super::pair::{is_inside, thickness, Body};
use super::DEFAULT_SAG;
use crate::clash_mesh;
use glam::DVec3;
use kangal_kernel::{interrupt, parallel};
use std::collections::{BTreeMap, BTreeSet};

/// The lines on each side of a cube, and the most cubes looked at.
const LINES: usize = 64;
const MOST: usize = 4096;

/// What two meshes share.
#[derive(Clone, Copy, Debug)]
pub(super) struct Shared {
    /// Of all common volumes together.
    pub volume: f64,
    /// How deep the surfaces cross ([`thickness`]) in the common volume
    /// where they do so deepest.
    pub thick: f64,
    /// The ends of the longest line through that one.
    pub longest: (DVec3, DVec3),
}

/// What was seen of two meshes.
#[derive(Clone, Copy, Debug)]
pub(super) struct Seen {
    /// `None` when no line runs through both at once.
    pub shared: Option<Shared>,
    /// A common volume may be thicker by this than it was seen, or not seen
    /// at all when it is thinner; 0 when nothing crosses.
    pub open: f64,
}

type Key = [i64; 3];

/// What `a` and `b` share. `band` is how deep they may cross and touch.
pub(super) fn seen(a: &Body, b: &Body, band: f64) -> Seen {
    let mut starts = clash_mesh::crossings(&a.mesh, &b.mesh);
    starts.extend(inside(a, b).into_iter().chain(inside(b, a)));
    let mut out = Seen {
        shared: None,
        open: 0.0,
    };
    if starts.is_empty() {
        return out;
    }
    let cuts = [Cut::new(&a.mesh), Cut::new(&b.mesh)];
    let band = if band > 0.0 { band } else { 2.0 * DEFAULT_SAG };
    let mut size = (4.0 * band).max(size_for(&cuts, [a, b]));
    let cubes = loop {
        if let Some(cubes) = cubes(&cuts, &starts, size) {
            break cubes;
        }
        if interrupt::stopped() {
            return out;
        }
        size *= 2.0;
    };
    // The way across a cell between the lines.
    out.open = 1.5 * size / LINES as f64;
    let pieces: Vec<Shared> = pieces(&cubes).into_iter().filter_map(shared).collect();
    let volume = pieces.iter().map(|s| s.volume).sum();
    let thickest = pieces
        .into_iter()
        .max_by(|x, y| x.thick.total_cmp(&y.thick));
    out.shared = thickest.map(|s| Shared { volume, ..s });
    out
}

/// A size of the cubes that fills what is shared, as a rough look says it is,
/// with a part of [`MOST`].
fn size_for(cuts: &[Cut; 2], [a, b]: [&Body; 2]) -> f64 {
    let (Some(of_a), Some(of_b)) = (a.mesh.bounds(), b.mesh.bounds()) else {
        return 0.0;
    };
    let region = (of_a.0.max(of_b.0), of_a.1.min(of_b.1));
    let rough = Cut::within(cuts, region, LINES);
    let volume = rough.iter().map(|a| a.volume).sum::<f64>() / 3.0;
    (4.0 * volume / MOST as f64).cbrt()
}

/// What the cubes of side `size` around the `starts`, and those that what is
/// shared goes on into, hold; `None`: more than [`MOST`], or stopped.
fn cubes(cuts: &[Cut; 2], starts: &[[DVec3; 2]], size: f64) -> Option<BTreeMap<Key, [Along; 3]>> {
    let mut next = around(starts, size)?;
    let mut out: BTreeMap<Key, [Along; 3]> = BTreeMap::new();
    while !next.is_empty() {
        if interrupt::stopped() || out.len() + next.len() > MOST {
            return None;
        }
        let keys: Vec<Key> = next.into_iter().collect();
        let found = parallel::map(keys.len(), |k| {
            let lo = DVec3::from_array(keys[k].map(|x| x as f64 * size));
            Cut::within(cuts, (lo, lo + DVec3::splat(size)), LINES)
        });
        out.extend(keys.iter().copied().zip(found.iter().copied()));
        next = keys
            .iter()
            .zip(&found)
            .flat_map(|(key, along)| onward(*key, along))
            .filter(|key| !out.contains_key(key))
            .collect();
    }
    Some(out)
}

/// The cubes beside `key` that what is shared goes on into.
fn onward(key: Key, along: &[Along; 3]) -> Vec<Key> {
    let mut out = Vec::new();
    for (axis, found) in along.iter().enumerate() {
        for (beyond, step) in found.beyond.into_iter().zip([-1, 1]) {
            if beyond {
                let mut beside = key;
                beside[axis] += step;
                out.push(beside);
            }
        }
    }
    out
}

/// The cubes within a quarter of `size` of the `starts` (a crossing may lie
/// just where two cubes meet); `None`: more than [`MOST`].
fn around(starts: &[[DVec3; 2]], size: f64) -> Option<BTreeSet<Key>> {
    let mut out = BTreeSet::new();
    let key = |x: f64| (x / size).floor() as i64;
    let near = DVec3::splat(0.25 * size);
    for [p, q] in starts {
        let steps = (p.distance(*q) / near.x).ceil().max(1.0) as usize;
        for k in 0..=steps {
            let at = p.lerp(*q, k as f64 / steps as f64);
            let (lo, hi) = (at - near, at + near);
            for x in key(lo.x)..=key(hi.x) {
                for y in key(lo.y)..=key(hi.y) {
                    out.extend((key(lo.z)..=key(hi.z)).map(|z| [x, y, z]));
                }
            }
            if out.len() > MOST {
                return None;
            }
        }
    }
    Some(out)
}

/// The cubes of each common volume: those it goes on through.
fn pieces(cubes: &BTreeMap<Key, [Along; 3]>) -> Vec<Vec<&[Along; 3]>> {
    // A volume goes on both ways, but a thin end may be seen from one only.
    let mut beside: BTreeMap<Key, Vec<Key>> = BTreeMap::new();
    for (key, along) in cubes {
        for other in onward(*key, along) {
            beside.entry(*key).or_default().push(other);
            beside.entry(other).or_default().push(*key);
        }
    }
    let mut left: BTreeSet<Key> = cubes.keys().copied().collect();
    let mut out = Vec::new();
    while let Some(first) = left.pop_first() {
        let mut piece = Vec::new();
        let mut open = vec![first];
        while let Some(key) = open.pop() {
            piece.extend(cubes.get(&key));
            let others = beside.get(&key).into_iter().flatten();
            open.extend(others.filter(|k| left.remove(*k)));
        }
        out.push(piece);
    }
    out
}

/// What the cubes of one common volume hold together; `None`: nothing.
fn shared(piece: Vec<&[Along; 3]>) -> Option<Shared> {
    let all = || piece.iter().copied().flatten();
    let long = |e: &(DVec3, DVec3)| e.0.distance(e.1);
    let longest = all().filter_map(|a| a.longest);
    let longest = longest.max_by(|x, y| long(x).total_cmp(&long(y)))?;
    let along = [0, 1, 2].map(|axis| {
        let of = piece.iter().map(|cube| &cube[axis]);
        of.fold((0.0, 0.0), |(v, a), x| (v + x.volume, a + x.area))
    });
    let area = along.iter().map(|x| x.1).sum();
    Some(Shared {
        volume: weighed(along),
        thick: thickness(weighed(along), area),
        longest,
    })
}

/// The volume from what the lines along each axis found, (volume, area):
/// each counts as much as the boundary it runs into. Lines along a slab
/// thinner than the way between them pass it by, or take it for one as thick
/// as that; those across it measure it well.
fn weighed(along: [(f64, f64); 3]) -> f64 {
    let area: f64 = along.iter().map(|x| x.1).sum();
    if area > 0.0 {
        along.iter().map(|x| x.0 * x.1).sum::<f64>() / area
    } else {
        along.iter().map(|x| x.0).sum::<f64>() / 3.0
    }
}

/// For each piece of `a` that has a point inside `b` that point: such a
/// piece may cross nothing.
fn inside(a: &Body, b: &Body) -> Vec<[DVec3; 2]> {
    let points = a.solid.shells.iter().filter_map(|s| is_inside(a, s, b));
    points.map(|p| [p, p]).collect()
}

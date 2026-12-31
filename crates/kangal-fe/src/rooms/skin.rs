// SPDX-License-Identifier: AGPL-3.0-or-later
//! Do faces of bodies close a room all round? An edge between two corners
//! belongs to two of them; where bodies with meshes of their own meet, their
//! open edges lie side by side; planes of symmetry may cut the room. Design:
//! `docs/design/closed-rooms.md`, "Skin".

use kangal_field::Mesh;
use std::collections::BTreeMap;
use std::fmt;

type V3 = [f64; 3];

/// Sides of elements of a body: the number of the body, then element and side.
pub type Sides = (usize, Vec<(u32, u8)>);

/// The place volumes are counted from: on the planes that cut the room, so
/// that these lend nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Origin {
    pub at: V3,
    /// The volume of the room as it is drawn, or of the part that is there, its
    /// faces flat between the corners of the elements.
    pub volume: f64,
}

/// Why faces close no room.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RoomFault {
    /// No faces, or one that is not there.
    NoFaces,
    /// An edge at this place has faces on one side only.
    Open(V3),
    /// The same, where the room is said to be cut: the edge lies in no plane
    /// square to an axis, or there are two such planes for one axis.
    NotInPlane(V3),
    /// They go round the bodies and not round a room.
    InsideOut,
}

impl fmt::Display for RoomFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RoomFault::NoFaces => write!(f, "no faces go round the room"),
            RoomFault::Open([x, y, z]) => write!(
                f,
                "the faces do not close the room: there is an open edge at ({x:.3}, {y:.3}, \
                 {z:.3}); add the face that is missing there"
            ),
            RoomFault::NotInPlane([x, y, z]) => write!(
                f,
                "the room is to be cut by planes of symmetry, but its open edge at ({x:.3}, \
                 {y:.3}, {z:.3}) lies in no such plane square to X, Y or Z, or a second one lies \
                 across the same axis"
            ),
            RoomFault::InsideOut => write!(
                f,
                "these faces go round the body and not round a room: take those that look into it"
            ),
        }
    }
}

impl std::error::Error for RoomFault {}

/// Edges of two bodies belong together where they are no further apart than
/// this part of their length: round edges are cut into other pieces in each.
const BESIDE: f64 = 0.1;
/// A plane is met to this part of the size of the room.
const FLAT: f64 = 1e-6;

fn sub(a: V3, b: V3) -> V3 {
    std::array::from_fn(|k| a[k] - b[k])
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn length(a: V3) -> f64 {
    dot(a, a).sqrt()
}

/// How far `p` is from the line between two places.
fn away(p: V3, [a, b]: [V3; 2]) -> f64 {
    let along = sub(b, a);
    let whole = dot(along, along);
    let part = if whole > 0.0 {
        (dot(sub(p, a), along) / whole).clamp(0.0, 1.0)
    } else {
        0.0
    };
    length(sub(p, std::array::from_fn(|k| a[k] + part * along[k])))
}

/// An edge with faces on one side only.
struct Loose {
    body: usize,
    ends: [V3; 2],
}

impl Loose {
    fn middle(&self) -> V3 {
        std::array::from_fn(|k| 0.5 * (self.ends[0][k] + self.ends[1][k]))
    }

    fn length(&self) -> f64 {
        length(sub(self.ends[1], self.ends[0]))
    }
}

/// The corner triangles of the sides, outward of the bodies.
fn triangles(meshes: &[&Mesh], sides: &[Sides]) -> Result<Vec<(usize, [u32; 3])>, RoomFault> {
    let mut out = Vec::new();
    for (body, own) in sides {
        let mesh = meshes.get(*body).ok_or(RoomFault::NoFaces)?;
        for &(e, side) in own {
            let (e, side) = (e as usize, side as usize);
            if mesh.face_nodes(e, side).is_none() {
                return Err(RoomFault::NoFaces);
            }
            let cut = mesh.corner_triangles(e, side).into_iter();
            out.extend(cut.map(|t| (*body, t)));
        }
    }
    match out.is_empty() {
        true => Err(RoomFault::NoFaces),
        false => Ok(out),
    }
}

fn loose(meshes: &[&Mesh], all: &[(usize, [u32; 3])]) -> Vec<Loose> {
    let mut count: BTreeMap<(usize, u32, u32), i32> = BTreeMap::new();
    for (body, [a, b, c]) in all {
        for (from, to) in [(a, b), (b, c), (c, a)] {
            // Passed there and back it is closed.
            let way = if from < to { 1 } else { -1 };
            *count
                .entry((*body, *from.min(to), *from.max(to)))
                .or_default() += way;
        }
    }
    let open = count.into_iter().filter(|c| c.1 != 0);
    open.map(|((body, a, b), _)| Loose {
        body,
        ends: [a, b].map(|n| meshes[body].nodes[n as usize]),
    })
    .collect()
}

/// Leaves the edges that no other body closes.
fn unpaired(all: Vec<Loose>) -> Vec<Loose> {
    let closed = |one: &Loose| {
        let (middle, reach) = (one.middle(), BESIDE * one.length());
        all.iter().any(|other| {
            other.body != one.body && away(middle, other.ends) <= reach.max(BESIDE * other.length())
        })
    };
    let keep: Vec<bool> = all.iter().map(|one| !closed(one)).collect();
    let both = all.into_iter().zip(keep);
    both.filter(|b| b.1).map(|b| b.0).collect()
}

/// The planes square to an axis the open edges lie in: of each axis its place.
fn planes(open: &[Loose], size: f64) -> Result<[Option<f64>; 3], RoomFault> {
    let near = |a: f64, b: f64| (a - b).abs() <= FLAT * size;
    let flat = |e: &Loose| [0, 1, 2].map(|k| near(e.ends[0][k], e.ends[1][k]));
    let mut out: [Option<f64>; 3] = [None; 3];
    // First those that lie in one plane only, then those that may lie in
    // either of two.
    for single in [true, false] {
        for edge in open {
            let on = flat(edge);
            if (on.iter().filter(|f| **f).count() == 1) != single {
                continue;
            }
            let in_one = |k: usize| on[k] && out[k].is_some_and(|c| near(c, edge.ends[0][k]));
            if (0..3).any(in_one) {
                continue;
            }
            // The plane most of the open edges lie in.
            let shared = |k: usize| {
                let in_it = |e: &&Loose| flat(e)[k] && near(e.ends[0][k], edge.ends[0][k]);
                open.iter().filter(in_it).count()
            };
            let free = (0..3).filter(|&k| on[k] && out[k].is_none());
            let free = free.max_by_key(|&k| shared(k));
            let k = free.ok_or(RoomFault::NotInPlane(edge.middle()))?;
            out[k] = Some(edge.ends[0][k]);
        }
    }
    Ok(out)
}

impl Origin {
    /// Of the room `sides` of `meshes` go round. `cut`: planes of symmetry
    /// square to the axes cut it.
    pub fn of(meshes: &[&Mesh], sides: &[Sides], cut: bool) -> Result<Origin, RoomFault> {
        let all = triangles(meshes, sides)?;
        let place = |body: usize, n: u32| meshes[body].nodes[n as usize];
        let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for (body, t) in &all {
            for n in t {
                let p = place(*body, *n);
                (0..3).for_each(|k| {
                    low[k] = low[k].min(p[k]);
                    high[k] = high[k].max(p[k]);
                });
            }
        }
        let mut at: V3 = std::array::from_fn(|k| 0.5 * (low[k] + high[k]));
        let open = unpaired(loose(meshes, &all));
        if let Some(first) = open.first() {
            if !cut {
                return Err(RoomFault::Open(first.middle()));
            }
            let cuts = planes(&open, length(sub(high, low)))?;
            for (at, plane) in at.iter_mut().zip(cuts) {
                *at = plane.unwrap_or(*at);
            }
        }
        let one = |(body, t): &(usize, [u32; 3])| {
            let [a, b, c] = t.map(|n| sub(place(*body, n), at));
            dot(a, cross(b, c)) / 6.0
        };
        // Outward of the bodies is into the room.
        let volume = -all.iter().map(one).sum::<f64>();
        match volume > 0.0 {
            true => Ok(Origin { at, volume }),
            false => Err(RoomFault::InsideOut),
        }
    }
}

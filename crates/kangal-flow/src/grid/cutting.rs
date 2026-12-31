// SPDX-License-Identifier: AGPL-3.0-or-later
//! One cell cut by the walls and the planes of the openings.
//!
//! A cell is split into six tetrahedra along its diagonal, and the distance to the wall
//! is taken as linear in each. The diagonal starts at the corner whose lines all have even
//! numbers ([`Seen`]): so two cells cut their common side alike and no gap is left between
//! them, and what is alike on both sides of such a line is cut alike there. With the same
//! diagonal everywhere the two sides of a blade got corners of different size, and a wheel
//! another power when it turned the other way. Pieces that
//! touch inside the cell are one part; a wall right through a cell gives two.

use super::distances::Spot;
use super::parting::part;
use super::polyhedron::{Body, Corner, Patch, Skin};
use super::sheets::Between;
use super::trace::Crossing;
use glam::{DMat3, DVec3};

/// The part of a cell on one side of the wall.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Part {
    pub fluid: bool,
    pub volume: f64,
    /// Volume times centre.
    pub moment: DVec3,
}

/// The part and the open area on a triangle of a side, for fluid and solid.
pub(super) type Open = [Option<(u8, Patch)>; 2];

/// What a cell looks like after the cut. Parts are numbered within the cell.
#[derive(Clone, Debug, Default)]
pub(super) struct Cut {
    pub parts: Vec<Part>,
    /// Where the fluid ends inside the cell.
    pub walls: Vec<Skinned>,
    /// Where an opening ends it: part and piece.
    pub openings: Vec<(u8, Patch)>,
    /// By side and triangle.
    pub sides: [[Open; 2]; 6],
    /// By side and triangle: what would be open if no opening were closed.
    pub beyond: [[Option<Patch>; 2]; 6],
    /// Walls run between its corners.
    pub thin: bool,
    /// Further pieces of fluid on the sides of such a cell.
    pub more: Vec<More>,
}

/// A piece of wall inside a cell.
#[derive(Clone, Debug)]
pub(super) struct Skinned {
    /// Of the fluid.
    pub part: u8,
    /// Of the solid behind it.
    pub behind: Option<u8>,
    /// Out of the fluid.
    pub patch: Patch,
    /// The face it lies on, where that is known.
    pub face: Option<u32>,
    /// Its corners, anticlockwise seen from the wall, if they were asked for.
    pub rim: Vec<DVec3>,
}

/// Fluid on a triangle of a side.
#[derive(Clone, Debug)]
pub(super) struct More {
    pub side: u8,
    pub triangle: u8,
    pub part: u8,
    pub patch: Patch,
}

impl Cut {
    /// All pieces of fluid on a triangle of a side, with their parts.
    pub fn open(&self, side: usize, triangle: usize) -> impl Iterator<Item = (u8, Patch)> + '_ {
        let more = (self.more.iter())
            .filter(move |m| (m.side as usize, m.triangle as usize) == (side, triangle))
            .map(|m| (m.part, m.patch));
        self.sides[side][triangle][0].into_iter().chain(more)
    }
}

/// The six ways from corner 0 to corner 7 along the axes.
const WAYS: [[usize; 3]; 6] = [
    [0, 1, 2],
    [0, 2, 1],
    [1, 0, 2],
    [1, 2, 0],
    [2, 0, 1],
    [2, 1, 0],
];

/// The axes along which a cell is looked at from its high side, so that the corner its
/// diagonal starts at has even numbers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Seen(pub [bool; 3]);

impl Seen {
    /// For a cell with these numbers along the axes.
    pub fn of(at: [u32; 3]) -> Seen {
        Seen(at.map(|a| a % 2 == 1))
    }

    /// The bits of a corner that are the other way round.
    fn bits(self) -> usize {
        (0..3).map(|a| usize::from(self.0[a]) << a).sum()
    }
}

/// Smaller pieces are rounding, as parts of a whole cell and of its side.
const NO_VOLUME: f64 = 1e-15;
/// What fluid on both sides of a wall leaves is a difference of volumes, and its corners are
/// known only as well as a place far from the origin is.
const NO_REST: f64 = 1e-12;
const NO_AREA: f64 = 1e-10;

/// A cell without a wall or an opening.
pub(super) fn whole(middle: DVec3, size: DVec3, fluid: bool, seen: Seen) -> Cut {
    let volume = size.element_product();
    let low = middle - size * 0.5;
    let mut out = Cut {
        parts: vec![Part {
            fluid,
            volume,
            moment: middle * volume,
        }],
        ..Cut::default()
    };
    for side in 0..6 {
        let axis = side / 2;
        let mut area = DVec3::ZERO;
        area[axis] = 0.5 * volume / size[axis] * if side % 2 == 0 { -1.0 } else { 1.0 };
        let (u, v) = other_axes(axis);
        for triangle in 0..2 {
            // One third along one direction, two thirds along the other.
            let mut at = low;
            at[axis] += if side % 2 == 0 { 0.0 } else { size[axis] };
            let far = |a: usize, far: bool| if far != seen.0[a] { 2.0 } else { 1.0 };
            at[u] += size[u] * far(u, triangle == 0) / 3.0;
            at[v] += size[v] * far(v, triangle == 1) / 3.0;
            out.sides[side][triangle][usize::from(!fluid)] = Some((0, Patch::flat(area, at)));
        }
    }
    out
}

fn other_axes(axis: usize) -> (usize, usize) {
    let u = usize::from(axis == 0);
    (u, 3 - axis - u)
}

/// Which triangle of a side has the diagonal and the corner far along `u`
/// (0) or `v` (1), as the cell is seen.
pub(super) fn triangle_of(axis: usize, first: usize) -> u8 {
    u8::from(other_axes(axis).0 != first)
}

/// Cuts a cell of this size by what its eight corners say; `wet`: whether there is
/// fluid in its middle, which decides where all corners lie on the wall; `walls`: those
/// that run between corners.
pub(super) fn cut(
    corners: &[Spot; 8],
    walls: &[Between],
    size: DVec3,
    wet: bool,
    seen: Seen,
) -> Cut {
    cut_with(corners, walls, size, wet, seen, false)
}

/// The same; `rims`: with the corners of each piece of a wall.
pub(super) fn cut_with(
    corners: &[Spot; 8],
    walls: &[Between],
    size: DVec3,
    wet: bool,
    seen: Seen,
    rims: bool,
) -> Cut {
    let bits = seen.bits();
    let walls: Vec<([usize; 2], Crossing)> = (walls.iter())
        .map(|w| (w.ends.map(|c| c ^ bits), w.crossing))
        .collect();
    let corners = std::array::from_fn(|c| corners[c ^ bits]);
    let mut out = cut_seen(&corners, &walls, size, wet, rims);
    for axis in (0..3).filter(|a| seen.0[*a]) {
        out.sides.swap(2 * axis, 2 * axis + 1);
        out.beyond.swap(2 * axis, 2 * axis + 1);
        for m in out
            .more
            .iter_mut()
            .filter(|m| usize::from(m.side / 2) == axis)
        {
            m.side ^= 1;
        }
    }
    out
}

/// The fluid or the solid of one of the six tetrahedra, or a part of it.
struct Piece {
    /// Which of the six.
    of: usize,
    fluid: bool,
    faces: Vec<(Skin, Patch)>,
    /// The corners of the faces, if they were asked for.
    rims: Vec<Vec<DVec3>>,
    volume: f64,
    moment: DVec3,
}

impl Piece {
    fn new(of: usize, fluid: bool, body: &Body, (volume, moment): (f64, DVec3)) -> Piece {
        let faces = body.faces.iter().map(|(s, p)| (*s, Patch::of(p)));
        Piece {
            of,
            fluid,
            faces: faces.collect(),
            rims: Vec::new(),
            volume,
            moment,
        }
    }

    fn with_rims(self, body: &Body) -> Piece {
        let rim = |p: &Vec<Corner>| p.iter().map(|c| c.at).collect();
        Piece {
            rims: body.faces.iter().map(|f| rim(&f.1)).collect(),
            ..self
        }
    }

    fn rim(&self, face: usize) -> Vec<DVec3> {
        self.rims.get(face).cloned().unwrap_or_default()
    }
}

/// The same with the diagonal from the first corner to the last.
fn cut_seen(
    corners: &[Spot; 8],
    walls: &[([usize; 2], Crossing)],
    size: DVec3,
    wet: bool,
    rims: bool,
) -> Cut {
    let opened = corners.iter().any(|c| c.before < 0.0);
    let small = NO_VOLUME * size.element_product();
    let mut pieces: Vec<Piece> = Vec::new();
    let mut beyond = [[None; 2]; 6];
    // The sides towards the others of bodies of which an opening left nothing.
    let mut taken: [Vec<(u8, Patch)>; 6] = Default::default();
    for (t, way) in WAYS.iter().enumerate() {
        let at = [0, 1 << way[0], 1 << way[0] | 1 << way[1], 7];
        let c = at.map(|i| Corner {
            at: corners[i].at,
            value: corners[i].distance,
        });
        let mut keep = |fluid: bool, body: Option<Body>| {
            if let Some(b) = body {
                let v = b.volume();
                if v.0 > small {
                    let new = Piece::new(t, fluid, &b, v);
                    pieces.push(if rims { new.with_rims(&b) } else { new });
                }
            }
        };
        let mut look = |body: &Body| {
            for (skin, polygon) in &body.faces {
                if let Skin::Side(side, triangle) = skin {
                    beyond[*side as usize][*triangle as usize] = Some(Patch::of(polygon));
                }
            }
        };
        let flat = 1e-9 * size.length();
        let before = |b| before_opening(b, at.map(|i| corners[i]), flat);
        let own: Vec<_> = (walls.iter())
            .filter_map(|(ends, x)| {
                let place = |e: usize| at.iter().position(|i| *i == e);
                Some(([place(ends[0])?, place(ends[1])?], *x))
            })
            .collect();
        if !own.is_empty() {
            // The solid is what the fluid leaves.
            let whole = Body::tetrahedron(c, skins(t));
            let mut rest = Piece::new(t, false, &whole, whole.volume());
            for body in part(c, skins(t), &own) {
                let (volume, moment) = body.volume();
                if volume <= small {
                    continue;
                }
                rest.volume -= volume;
                rest.moment -= moment;
                for (skin, polygon) in &body.faces {
                    if let Some(r) = rest.faces.iter_mut().find(|r| r.0 == *skin) {
                        r.1.less(&Patch::of(polygon));
                    }
                }
                if opened {
                    look(&body);
                    let sides = inner(&body);
                    let left = before(body);
                    if left.is_none() {
                        taken[t].extend(sides);
                    }
                    keep(true, left);
                } else {
                    keep(true, Some(body));
                }
            }
            if rest.volume > NO_REST * size.element_product() {
                pieces.push(rest);
            }
            continue;
        }
        let body = Body::tetrahedron(c, skins(t));
        let body = if c.iter().all(|c| c.value == 0.0) {
            body.valued(|_| if wet { 1.0 } else { -1.0 })
        } else {
            body
        };
        keep(false, body.clone().valued(|c| -c.value).cut(Skin::Wall));
        let fluid = body.cut(Skin::Wall);
        if opened {
            fluid.iter().for_each(&mut look);
        }
        if opened && fluid.is_some() {
            let sides = fluid.as_ref().map(inner).unwrap_or_default();
            let left = fluid.and_then(before);
            if left.is_none() {
                taken[t] = sides;
            }
            keep(true, left);
        } else {
            keep(true, fluid);
        }
    }
    Cut {
        beyond,
        thin: !walls.is_empty(),
        ..gather(&pieces, size, &taken, !walls.is_empty())
    }
}

/// The sides of a piece towards the other tetrahedra of the cell.
fn inner(body: &Body) -> Vec<(u8, Patch)> {
    (body.faces.iter())
        .filter_map(|(skin, polygon)| match skin {
            Skin::Inner(k) => Some((*k, Patch::of(polygon))),
            _ => None,
        })
        .collect()
}

/// What of a piece of a tetrahedron with these corners lies before the opening.
fn before_opening(b: Body, c: [Spot; 4], flat: f64) -> Option<Body> {
    if c.iter().all(|c| c.before >= 0.0) {
        return Some(b);
    }
    let edges = DMat3::from_cols(c[1].at - c[0].at, c[2].at - c[0].at, c[3].at - c[0].at);
    let rise = DVec3::new(
        c[1].before - c[0].before,
        c[2].before - c[0].before,
        c[3].before - c[0].before,
    );
    let slope = edges.transpose().inverse() * rise;
    let b = b.valued(|k| {
        let v = c[0].before + slope.dot(k.at - c[0].at);
        if v.abs() < flat {
            0.0
        } else {
            v
        }
    });
    b.cut(Skin::Opening)
}

/// What lies behind the faces of a tetrahedron.
fn skins(t: usize) -> [Skin; 4] {
    let way = WAYS[t];
    let number = |w: [usize; 3]| WAYS.iter().position(|x| *x == w).unwrap_or(0) as u8;
    [
        // Opposite the low corner: on the high side of the first axis; the
        // corner that is not on the diagonal is far along the second axis.
        Skin::Side(2 * way[0] as u8 + 1, triangle_of(way[0], way[1])),
        Skin::Inner(number([way[1], way[0], way[2]])),
        Skin::Inner(number([way[0], way[2], way[1]])),
        Skin::Side(2 * way[2] as u8, triangle_of(way[2], way[0])),
    ]
}

/// Whether two patches are the same side of two pieces.
pub(super) fn is_same(a: &Patch, b: &Patch, size: DVec3) -> bool {
    a.centre().distance(b.centre()) < 1e-6 * size.max_element()
}

/// Joins pieces that touch to parts, and collects their skins; `thin`: with walls between
/// corners, so that a tetrahedron may hold several pieces of fluid.
fn gather(pieces: &[Piece], size: DVec3, taken: &[Vec<(u8, Patch)>; 6], thin: bool) -> Cut {
    let small = NO_AREA * size.max_element().powi(2);
    let mut part: Vec<usize> = (0..pieces.len()).collect();
    // The piece behind a side that leads from tetrahedron `from` to `t`.
    let behind = |from: usize, t: usize, fluid: bool, patch: &Patch| {
        let touches = |p: &Piece| {
            (p.faces.iter()).any(|(skin, own)| {
                *skin == Skin::Inner(from as u8) && own.size() > small && is_same(own, patch, size)
            })
        };
        (pieces.iter())
            .position(|p| p.of == t && p.fluid == fluid && (!thin || !fluid || touches(p)))
    };
    for (i, p) in pieces.iter().enumerate() {
        for (skin, patch) in &p.faces {
            if let Skin::Inner(t) = skin {
                if patch.size() <= small {
                    continue;
                }
                if let Some(k) = behind(p.of, *t as usize, p.fluid, patch) {
                    let (a, b) = (part[i], part[k]);
                    part.iter_mut()
                        .filter(|p| **p == a.max(b))
                        .for_each(|p| *p = a.min(b));
                }
            }
        }
    }
    let mut names = part.clone();
    names.sort_unstable();
    names.dedup();
    let part: Vec<u8> = (part.iter())
        .map(|p| names.binary_search(p).unwrap_or(0) as u8)
        .collect();
    let mut out = Cut {
        parts: vec![
            Part {
                fluid: true,
                volume: 0.0,
                moment: DVec3::ZERO
            };
            names.len()
        ],
        ..Cut::default()
    };
    let solid = |t: usize| {
        let at = pieces.iter().position(|p| p.of == t && !p.fluid);
        at.map(|k| part[k])
    };
    for (i, p) in pieces.iter().enumerate() {
        let own = &mut out.parts[part[i] as usize];
        own.fluid = p.fluid;
        own.volume += p.volume;
        own.moment += p.moment;
        for (at, (skin, patch)) in p.faces.iter().enumerate() {
            if patch.size() <= small {
                continue;
            }
            let patch = *patch;
            match *skin {
                Skin::Side(side, triangle) => {
                    let place = &mut out.sides[side as usize][triangle as usize];
                    let place = &mut place[usize::from(!p.fluid)];
                    if place.is_none() {
                        *place = Some((part[i], patch));
                    } else {
                        out.more.push(More {
                            side,
                            triangle,
                            part: part[i],
                            patch,
                        });
                    }
                }
                Skin::Wall if p.fluid => out.walls.push(Skinned {
                    part: part[i],
                    behind: solid(p.of),
                    patch,
                    face: None,
                    rim: p.rim(at),
                }),
                Skin::Sheet(face) => out.walls.push(Skinned {
                    part: part[i],
                    behind: solid(p.of),
                    patch,
                    face: Some(face),
                    rim: p.rim(at),
                }),
                Skin::Opening => out.openings.push((part[i], patch)),
                Skin::Inner(k) if p.fluid => {
                    let k = k as usize;
                    if behind(p.of, k, true, &patch).is_some() {
                        continue;
                    }
                    // The opening or the wall runs exactly between two of the tetrahedra.
                    // Beside a thin wall only what touches says which of the two.
                    let gone = |(from, own): &(u8, Patch)| {
                        !thin || usize::from(*from) == p.of && is_same(own, &patch, size)
                    };
                    if taken[k].iter().any(gone) {
                        out.openings.push((part[i], patch));
                    } else {
                        out.walls.push(Skinned {
                            part: part[i],
                            behind: solid(k),
                            patch,
                            face: None,
                            rim: p.rim(at),
                        });
                    }
                }
                Skin::Wall | Skin::Inner(_) => {}
            }
        }
    }
    out
}

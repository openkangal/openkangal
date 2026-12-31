// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bends shorter than their edge (docs/design/general-options.md,
//! "Sheet metal"): a wall or flange that starts and ends at a distance
//! from the ends of its edge, and the reliefs cut into the support beside
//! the bend there.

use super::*;

/// The relief beside the end of a bend that stops short of its edge's end.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum BendRelief {
    /// None: the sheet is only slit along the end of the bend.
    #[default]
    None,
    /// A rectangular slot `width` wide along the edge, reaching `depth`
    /// into the support past the bend's tangent line.
    Square { depth: f64, width: f64 },
    /// The same slot closed by a half round of diameter `width`.
    Round { depth: f64, width: f64 },
}

impl BendRelief {
    fn size(self) -> (f64, f64) {
        match self {
            BendRelief::None => (0.0, 0.0),
            BendRelief::Square { depth, width } | BendRelief::Round { depth, width } => {
                (depth, width)
            }
        }
    }

    pub(super) fn validate(self) -> Result<(), SheetError> {
        let (depth, width) = self.size();
        if self != BendRelief::None
            && !(depth.is_finite() && depth > LINEAR && width.is_finite() && width > LINEAR)
        {
            return Err(SheetError::BadValue(
                "the relief's depth and width must be greater than 0",
            ));
        }
        if matches!(self, BendRelief::Round { .. }) && depth < width / 2.0 - LINEAR {
            return Err(SheetError::BadValue(
                "a round relief must be at least half as deep as it is wide",
            ));
        }
        Ok(())
    }
}

/// How far a bend stays from the two ends of its edge (0: up to the end),
/// and the relief beside it there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BendLimits {
    pub start: f64,
    pub end: f64,
    pub relief: BendRelief,
}

impl BendLimits {
    pub(super) fn validate(&self) -> Result<(), SheetError> {
        for d in [self.start, self.end] {
            if !(d.is_finite() && d >= 0.0) {
                return Err(SheetError::BadValue(
                    "a wall's distance from the end of its edge cannot be negative",
                ));
            }
        }
        self.relief.validate()
    }

    /// Whether the bend stops short of the edge's start and of its end.
    pub(super) fn limited(&self) -> [bool; 2] {
        [self.start > LINEAR, self.end > LINEAR]
    }
}

/// The corners one relief adds, from the edge `foot` (where the bend's end
/// meets the uncut edge) to `tangent` (the bend's end on its tangent
/// line): `along` runs away from the bend along the edge, `o` out of the
/// support. The arc runs clockwise at the start of a bend.
fn slot(
    foot: DVec2,
    tangent: DVec2,
    along: DVec2,
    o: DVec2,
    relief: BendRelief,
) -> (Vec<DVec2>, Vec<Seg>) {
    let (depth, width) = relief.size();
    let bottom = tangent - o * depth;
    // Measured into the support from the edge. Where the bend stands
    // outside the edge by more than the depth there is nothing to relieve.
    if relief == BendRelief::None || (foot - bottom).dot(o) <= LINEAR {
        return if foot.distance(tangent) <= LINEAR {
            (Vec::new(), Vec::new())
        } else {
            (vec![foot, tangent], vec![Seg::Line])
        };
    }
    let mouth = foot + along * width;
    match relief {
        BendRelief::Round { .. } => {
            let r = width / 2.0;
            let center = bottom + along * r + o * r;
            let (near, far) = (center - along * r, center + along * r);
            let mut points = vec![mouth, far, near];
            let mut segs = vec![
                Seg::Line,
                Seg::Arc {
                    center,
                    radius: r,
                    ccw: false,
                },
            ];
            if near.distance(tangent) > LINEAR {
                points.push(tangent);
                segs.push(Seg::Line);
            } else {
                points[2] = tangent;
            }
            (points, segs)
        }
        _ => (
            vec![mouth, bottom + along * width, bottom, tangent],
            vec![Seg::Line; 3],
        ),
    }
}

/// The ends of the bend on its tangent line, `d` inside the edge `pa`-`pb`.
pub(super) fn tangent_ends(pa: DVec2, pb: DVec2, d: f64, limits: &BendLimits) -> [DVec2; 2] {
    let e = (pb - pa).normalize();
    let o = outward(pa, pb);
    [pa + e * limits.start - o * d, pb - e * limits.end - o * d]
}

/// Notches edge `edge` of `part`'s wall for bend `bend`, whose ends on its
/// tangent line are `ends`, `d` inside the edge, and whose limited ends are
/// `limited`. Returns the index of the edge the bend stands on now; the
/// records of the bends made before are shifted.
pub(super) fn relieve_ends(
    part: &mut SheetPart,
    edge: EdgeRef,
    ends: [DVec2; 2],
    d: f64,
    limits: &BendLimits,
    bend: usize,
) -> Result<usize, SheetError> {
    let misfit = |what| SheetError::DoesNotFit { edge, what };
    let limited = limits.limited();
    if limited == [false; 2] {
        return Ok(edge.edge);
    }
    let [na, nb] = ends;
    let Some(e) = (nb - na).try_normalize() else {
        return Err(misfit("the limits leave no room for the wall"));
    };
    let outer = &part.walls[edge.wall].region.outer;
    let n = outer.points.len();
    let (pa, pb) = (outer.points[edge.edge], outer.points[(edge.edge + 1) % n]);
    if (pb - pa).dot(e) <= LINEAR {
        return Err(misfit("the limits leave no room for the wall"));
    }
    let o = outward(na, nb);
    let relief = limits.relief;
    let (_, width) = relief.size();
    let room = [limits.start, limits.end]
        .into_iter()
        .zip(limited)
        .any(|(room, limited)| limited && room <= width + LINEAR);
    if relief != BendRelief::None && room {
        return Err(misfit(
            "the relief is wider than the edge left beside the wall",
        ));
    }
    let src = |end: usize, piece: usize| RELIEF_SRC + 8 * bend + 4 * end + piece;
    let mut index = edge.edge;
    let own = outer.src[edge.edge];
    let mut notches: Vec<Vec<DVec2>> = Vec::new();
    // The end of the bend first: the start's index is still the edge's.
    if limited[1] {
        let (mut points, segs) = slot(nb + o * d, nb, e, o, relief);
        points.reverse();
        let mut kinds: Vec<Seg> = segs.into_iter().rev().collect();
        let mut srcs: Vec<usize> = (0..kinds.len()).map(|p| src(1, p)).collect();
        if !points.is_empty() {
            // The rest of the edge, from the relief's mouth on.
            kinds.push(Seg::Line);
            srcs.push(own);
            notches.push(points.clone());
            insert(part, edge.wall, edge.edge + 1, points, kinds, srcs);
        }
    }
    if limited[0] {
        let (points, segs) = slot(na + o * d, na, -e, o, relief);
        if !points.is_empty() {
            // The edge up to the relief keeps the edge's place; the bend's
            // edge follows the relief.
            let mut srcs: Vec<usize> = (0..segs.len()).map(|p| src(0, p)).collect();
            let mut kinds = segs;
            kinds.push(Seg::Line);
            srcs.push(own);
            index += points.len();
            notches.push(points.clone());
            insert(part, edge.wall, edge.edge + 1, points, kinds, srcs);
        }
    }
    let wall = &part.walls[edge.wall];
    let line = wall.region.outer.outline();
    let holes_inside = (wall.region.holes.iter())
        .map(|h| h.outline())
        .all(|h| h.iter().all(|&q| contains(&line, q)) && !line.iter().any(|&q| contains(&h, q)));
    let cut_through = |p: &[DVec2]| {
        p.windows(2)
            .any(|w| cutout::touch_segment(&wall.cuts, w[0], w[1]))
    };
    if !flat::is_simple(&line) || !holes_inside || notches.iter().any(|n| cut_through(n)) {
        return Err(misfit("the relief reaches other material of the wall"));
    }
    Ok(index)
}

/// Puts corners into the outer loop of wall `wall` before loop point `at`;
/// `segs[i]` leaves `points[i]`. The bends made before keep their edges.
fn insert(
    part: &mut SheetPart,
    wall: usize,
    at: usize,
    points: Vec<DVec2>,
    segs: Vec<Seg>,
    src: Vec<usize>,
) {
    let m = points.len();
    let outer = &mut part.walls[wall].region.outer;
    outer.points.splice(at..at, points);
    outer.segs.splice(at..at, segs);
    outer.src.splice(at..at, src);
    super::wall::shift_edges(part, wall, at, m);
}

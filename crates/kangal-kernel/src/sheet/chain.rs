// SPDX-License-Identifier: AGPL-3.0-or-later
//! The first walls from an open line (docs/design/sheetmetal-walls.md): the
//! section of a channel as one draws it, lines with sharp corners or arcs
//! between them, swept along the normal of its plane. Every line is a wall,
//! every corner and arc a bend.
//!
//! The line is the outer face, the inner face or the middle of the sheet, by
//! the side the material lies on. Going along the line it is the outer face of
//! a bend that turns towards the material and the inner one of a bend that
//! turns away from it.

use super::wall::wall_records;
use super::*;

/// Lines that turn by less than this run on as one, radians (0.01 degrees).
const STRAIGHT_ON: f64 = 0.01 * PI / 180.0;

/// A wall of the line: from `start` along `dir`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Leg {
    start: DVec2,
    dir: DVec2,
    length: f64,
    /// The piece of the line it comes from.
    src: usize,
    /// An arc begins or ends here, or runs on into the next one: no wall.
    bare: bool,
}

/// A bend between two legs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineBend {
    /// The inner radius.
    pub radius: f64,
    /// The angle the line turns by, radians, above 0 to the left.
    pub turn: f64,
}

/// The walls and bends a line makes ([`line_bends`]).
#[derive(Clone, Debug, PartialEq)]
pub struct LineBends {
    legs: Vec<Leg>,
    pub bends: Vec<LineBend>,
    side: MaterialSide,
}

impl LineBends {
    /// One arc about the outer radius `radius + thickness`, turning left from
    /// `start` along `dir`, with straight pieces before and after it; a piece
    /// of no length is left out.
    pub(super) fn round(
        start: DVec2,
        dir: DVec2,
        radius: f64,
        turn: f64,
        straight: [f64; 2],
    ) -> LineBends {
        let leg = |k: usize, start: DVec2, dir: DVec2| Leg {
            start,
            dir,
            length: straight[k],
            src: k,
            bare: straight[k] <= LINEAR,
        };
        // Where the arc ends does not matter: that wall is placed by its bend.
        LineBends {
            legs: vec![leg(0, start - dir * straight[0], dir), leg(1, start, dir)],
            bends: vec![LineBend { radius, turn }],
            side: MaterialSide::Positive,
        }
    }

    /// The number of the wall that stays flat when wall `asked` cannot: the
    /// first one with a width.
    pub fn root(&self, asked: usize) -> usize {
        match self.legs.get(asked) {
            Some(l) if !l.bare => asked,
            _ => self.legs.iter().position(|l| !l.bare).unwrap_or(0),
        }
    }

    /// The length of every wall between its bends.
    pub fn straights(&self) -> Vec<f64> {
        self.legs.iter().map(|l| l.length).collect()
    }

    /// The piece of the line each wall comes from.
    pub fn sources(&self) -> Vec<usize> {
        self.legs.iter().map(|l| l.src).collect()
    }
}

fn refuse<T>(what: &'static str) -> Result<T, SheetError> {
    Err(SheetError::Refused(what))
}

/// A piece of the line before its corners are bent.
enum Piece {
    Point { at: DVec2, dir: DVec2, src: usize },
    Line { a: DVec2, b: DVec2, src: usize },
    Arc { radius: f64, turn: f64 },
}

fn pieces(points: &[DVec2], segs: &[Seg]) -> Result<Vec<Piece>, SheetError> {
    let mut out: Vec<Piece> = Vec::new();
    // The direction the line has so far, and whether it came out of an arc.
    let mut way: Option<(DVec2, bool)> = None;
    for (src, seg) in segs.iter().enumerate() {
        let (a, b) = (points[src], points[src + 1]);
        match seg {
            Seg::Line => {
                let Some(d) = (b - a).try_normalize() else {
                    return refuse("a piece of the line has no length");
                };
                if let Some((before, from_arc)) = way {
                    let turn = before.perp_dot(d).atan2(before.dot(d));
                    if from_arc && turn.abs() > STRAIGHT_ON {
                        return refuse(
                            "an arc of the line has to run on smoothly into the lines beside it",
                        );
                    }
                    if let (false, true, Some(Piece::Line { b: end, .. })) =
                        (from_arc, turn.abs() < STRAIGHT_ON, out.last_mut())
                    {
                        *end = b;
                        continue;
                    }
                }
                way = Some((d, false));
                out.push(Piece::Line { a, b, src });
            }
            Seg::Arc {
                center,
                radius,
                ccw,
            } => {
                let sweep = match ccw {
                    true => arc_sweep(*center, a, b),
                    false => -arc_sweep(*center, b, a),
                };
                let tangent = |p: DVec2| (p - *center).perp().normalize() * sweep.signum();
                // The sheet may begin with an arc, and arcs may follow each other.
                if !matches!(way, Some((_, false))) {
                    out.push(Piece::Point {
                        at: a,
                        dir: tangent(a),
                        src: src.saturating_sub(1),
                    });
                }
                match way {
                    Some((before, _)) => {
                        let d = tangent(a);
                        let turn = before.perp_dot(d).atan2(before.dot(d));
                        if turn.abs() > STRAIGHT_ON {
                            return refuse("an arc of the line has to run on smoothly into the lines beside it");
                        }
                    }
                    None => {}
                }
                way = Some((tangent(b), true));
                out.push(Piece::Arc {
                    radius: *radius,
                    turn: sweep,
                });
            }
            Seg::Spline { .. } => return refuse("the line of a wall holds lines and arcs only"),
        }
    }
    if let (Some((dir, true)), Some(at)) = (way, points.last()) {
        out.push(Piece::Point {
            at: *at,
            dir,
            src: segs.len() - 1,
        });
    }
    Ok(out)
}

/// What the open line `points`, joined by `segs`, makes: a wall for every
/// straight piece, a bend of inner radius `radius` in every sharp corner, and
/// every arc a bend of its own radius. `Positive` puts the sheet on the left of
/// the line.
pub fn line_bends(
    points: &[DVec2],
    segs: &[Seg],
    side: MaterialSide,
    thickness: f64,
    radius: f64,
) -> Result<LineBends, SheetError> {
    if segs.is_empty() || points.len() != segs.len() + 1 {
        return Err(SheetError::NoProfile);
    }
    if !(radius.is_finite() && radius > LINEAR) {
        return Err(SheetError::BadValue(
            "the bend radius must be greater than 0",
        ));
    }
    // How far the drawn line lies outside the inner face in a bend.
    let drawn = |turn: f64| match side {
        MaterialSide::Symmetric => thickness / 2.0,
        MaterialSide::Positive if turn > 0.0 => thickness,
        MaterialSide::Negative if turn < 0.0 => thickness,
        _ => 0.0,
    };
    let mut legs: Vec<Leg> = Vec::new();
    let mut bends: Vec<LineBend> = Vec::new();
    for piece in pieces(points, segs)? {
        match piece {
            Piece::Arc { radius, turn } => {
                let inner = radius - drawn(turn);
                if inner <= LINEAR {
                    return refuse("an arc of the line is too small for the thickness inside it");
                }
                bends.push(LineBend {
                    radius: inner,
                    turn,
                });
            }
            Piece::Point { at, dir, src } => legs.push(Leg {
                start: at,
                dir,
                length: 0.0,
                src,
                bare: true,
            }),
            Piece::Line { a, b, src } => {
                let length = a.distance(b);
                let mut leg = Leg {
                    start: a,
                    dir: (b - a) / length,
                    length,
                    src,
                    bare: false,
                };
                // A sharp corner: the legs lose what its bend takes.
                if let (true, Some(last)) = (bends.len() < legs.len(), legs.last_mut()) {
                    let turn = last.dir.perp_dot(leg.dir).atan2(last.dir.dot(leg.dir));
                    if turn.abs() >= PI - ANGULAR {
                        return refuse("the line turns back on itself");
                    }
                    let cut = (radius + drawn(turn)) * (turn.abs() / 2.0).tan();
                    last.length -= cut;
                    leg.length -= cut;
                    leg.start += leg.dir * cut;
                    bends.push(LineBend { radius, turn });
                }
                legs.push(leg);
            }
        }
    }
    if legs.iter().any(|l| !l.bare && l.length <= LINEAR) {
        return refuse("a piece of the line is too short for the bends at its ends");
    }
    Ok(LineBends { legs, bends, side })
}

/// The sheet of a line on `plane`, swept from `from` to `to` along the normal.
/// `factors` are the K factors of its bends; wall `root` of the line is the
/// first wall, which stays where it is when the sheet is laid flat. The walls
/// come in the order `root`, the ones after it, the ones before it; returned
/// with the part: the wall of the line and the bend each record stands for.
pub fn bent_line(
    plane: &Plane,
    line: &LineBends,
    factors: &[KFactor],
    [from, to]: [f64; 2],
    params: &SheetParams,
    root: usize,
) -> Result<(Plate, Vec<usize>, Vec<usize>), SheetError> {
    if !(from.is_finite() && to.is_finite() && to - from > LINEAR) {
        return Err(SheetError::BadValue(
            "the length of the wall must be greater than 0",
        ));
    }
    if factors.len() != line.bends.len() {
        return Err(SheetError::BadValue("a bend of the line has no K factor"));
    }
    let Some(first) = line.legs.get(root) else {
        return refuse("the line has no wall of that number to stay flat");
    };
    // x along the leg, the normal to its left.
    let lift = |v: DVec2| plane.x * v.x + plane.y * v.y;
    let own = Plane {
        origin: plane.point(first.start, 0.0),
        x: lift(first.dir),
        y: -plane.normal(),
    };
    let corners = vec![
        DVec2::new(0.0, -to),
        DVec2::new(first.length, -to),
        DVec2::new(first.length, -from),
        DVec2::new(0.0, -from),
    ];
    let region = Region {
        outer: Loop::polygon(corners, vec![0, 1, 2, 3]),
        holes: Vec::new(),
    };
    let mut part = plate_records(&own, region, params, line.side)?;
    let (mut walls, mut bends) = (vec![root], Vec::new());
    // On from the root, then back from it. A bend goes to the same side of the
    // sheet whichever way one comes to it.
    let on = (root + 1..line.legs.len()).map(|w| (w, w - 1, 1));
    let back = (0..root).rev().map(|w| (w, w, 3));
    for (w, b, at_root) in on.chain(back) {
        let edge = match w.abs_diff(root) {
            1 => EdgeRef {
                wall: 0,
                edge: at_root,
            },
            _ => EdgeRef {
                wall: part.walls.len() - 1,
                edge: 1,
            },
        };
        let bend = line.bends[b];
        let side = match bend.turn > 0.0 {
            true => BendSide::Positive,
            false => BendSide::Negative,
        };
        let mut spec = WallOnEdgeSpec::new(edge, line.legs[w].length, bend.turn.abs(), side)
            .with_height_type(HeightType::Straight)
            .keeping_support()
            .with_radius(bend.radius)
            .with_k_factor(factors[b]);
        spec.bare = line.legs[w].bare;
        part = wall_records(&part, &spec)?.0;
        walls.push(w);
        bends.push(b);
    }
    let solid = part.solid()?;
    Ok((Plate { part, solid }, walls, bends))
}

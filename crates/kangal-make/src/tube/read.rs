// SPDX-License-Identifier: AGPL-3.0-or-later
//! Reads a body as a bent tube: round faces and rings of one radius in turn,
//! each going on in the direction the one before ends with. A bend that is
//! drawn as a free-form face is taken for the ring it lies on.

use super::{Piece, Tube};
use crate::part::Part;
use glam::DVec3;
use kangal_kernel::brep::FaceId;
use kangal_kernel::surface::Surface;
use std::f64::consts::{PI, TAU};

/// Ends of two pieces so near are one place, mm.
const NEAR: f64 = 1e-3;
/// Directions so near are one.
const ALONG: f64 = 1e-4;
/// How far a free-form bend may lie off a ring, mm.
const ROUND: f64 = 1e-2;
/// The share of the skin that may belong to something else.
const OTHERS: f64 = 0.15;
/// Shorter straight tubes over their diameter are rings and bushings.
const LONG: f64 = 3.0;
/// Places on an edge.
const PLACES: usize = 16;

/// Why a body is no tube.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoTube {
    /// It is another shape.
    Other,
    /// It closes on itself: there is no end to begin at.
    Closed,
    /// Between its round faces are some that are no arc of a circle.
    FreeBend,
}

/// The middle line under a round face.
#[derive(Clone, Copy, Debug)]
enum Line {
    Straight {
        on: DVec3,
        along: DVec3,
    },
    Ring {
        center: DVec3,
        axis: DVec3,
        major: f64,
    },
}

struct Skin {
    faces: Vec<FaceId>,
    line: Line,
}

pub fn read(part: &Part) -> Result<Tube, NoTube> {
    let faces = 0..part.solid.faces.len();
    let round: Vec<(FaceId, bool, f64, Line)> =
        faces.clone().filter_map(|f| round_face(part, f)).collect();
    let whole: f64 = faces.clone().map(|f| part.area(f)).sum();
    let radius = common(part, &round, true).ok_or(NoTube::Other)?;
    let inner = common(part, &round, false).filter(|r| *r < radius);
    let mut used = vec![false; part.solid.faces.len()];
    let mut skins: [Vec<Skin>; 2] = [Vec::new(), Vec::new()];
    for (f, outside, r, line) in &round {
        let own = if *outside { Some(radius) } else { inner };
        if own.is_some_and(|own| (own - r).abs() < NEAR) {
            used[*f] = true;
            gather(&mut skins[usize::from(!*outside)], *f, *line);
        }
    }
    // What is neither round nor flat may be a bend drawn free-form.
    let free: Vec<FaceId> = faces
        .clone()
        .filter(|f| !used[*f] && !matches!(part.solid.faces[*f].surface, Surface::Plane(_)))
        .collect();
    let mut odd = false;
    for f in free {
        if round.iter().any(|r| r.0 == f) {
            continue;
        }
        let outer = fitted(part, f, radius).map(|l| (0, l));
        let made = outer.or_else(|| fitted(part, f, -inner?).map(|l| (1, l)));
        match made {
            Some((side, line)) => {
                used[f] = true;
                gather(&mut skins[side], f, line);
            }
            None => odd = true,
        }
    }
    let [outer, bore] = skins;
    let pieces: Vec<Piece> = (outer.iter()).flat_map(|s| stretches(part, s)).collect();
    let failed = if odd { NoTube::FreeBend } else { NoTube::Other };
    let pieces = joined(chained(pieces, failed)?);
    // The bore runs along the same line.
    if !bore
        .iter()
        .all(|b| outer.iter().any(|o| same(&o.line, &b.line)))
    {
        return Err(NoTube::Other);
    }
    let ends = [pieces[0], pieces[pieces.len() - 1].back()].map(|p| (p.from(), p.ways()[0]));
    for f in faces.clone() {
        if used[f] {
            continue;
        }
        let Some(plane) = part.solid.faces[f].plane() else {
            continue;
        };
        // An end may be cut slanted, so its middle lies on the line.
        let at_end = |(p, way): &(DVec3, DVec3)| {
            let lean = plane.normal().dot(*way).abs();
            let off = (*p - plane.origin).dot(plane.normal()).abs();
            lean > 0.1 && off <= radius / lean + NEAR
        };
        used[f] = ends.iter().any(at_end) && part.area(f) <= 11.0 * PI * radius * radius;
    }
    let left = || faces.clone().filter(|f| !used[*f]);
    if left().map(|f| part.area(f)).sum::<f64>() > OTHERS * whole {
        return Err(failed);
    }
    let tube = Tube {
        diameter: 2.0 * radius,
        wall: inner.filter(|_| !bore.is_empty()).map(|r| radius - r),
        pieces,
        others: left().count(),
    };
    let bent = (tube.pieces.iter()).any(|p| matches!(p, Piece::Bend { .. }));
    let long = tube.wall.is_some() && tube.length() >= LONG * tube.diameter;
    (bent || long).then_some(tube).ok_or(NoTube::Other)
}

/// A cylinder or a ring: is its material inside, its radius, its middle line.
fn round_face(part: &Part, f: FaceId) -> Option<(FaceId, bool, f64, Line)> {
    let face = &part.solid.faces[f];
    let (radius, line) = match &face.surface {
        Surface::Cylinder(c) => (
            c.radius,
            Line::Straight {
                on: c.frame.origin,
                along: c.frame.z,
            },
        ),
        Surface::Torus(t) if t.major > t.minor => (
            t.minor,
            Line::Ring {
                center: t.frame.origin,
                axis: t.frame.z,
                major: t.major,
            },
        ),
        _ => return None,
    };
    let spot = part.on(f).first()?;
    let away = spot.p - middle(&line, spot.p);
    Some((f, away.dot(spot.n) > 0.0, radius, line))
}

/// The point of the middle line nearest to `p`.
fn middle(line: &Line, p: DVec3) -> DVec3 {
    match line {
        Line::Straight { on, along } => *on + *along * (p - *on).dot(*along),
        Line::Ring {
            center,
            axis,
            major,
        } => {
            let d = p - *center;
            let flat = (d - *axis * d.dot(*axis)).normalize_or_zero();
            *center + flat * *major
        }
    }
}

/// The radius most of the round faces on one side of the material have.
fn common(part: &Part, all: &[(FaceId, bool, f64, Line)], outside: bool) -> Option<f64> {
    let own = || all.iter().filter(|r| r.1 == outside);
    let area = |r: f64| -> f64 {
        let same = own().filter(|o| (o.2 - r).abs() < NEAR);
        same.map(|o| part.area(o.0)).sum()
    };
    own()
        .map(|o| (o.2, area(o.2)))
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|o| o.0)
}

fn same(a: &Line, b: &Line) -> bool {
    match (a, b) {
        (Line::Straight { on, along }, Line::Straight { on: p, along: d }) => {
            along.cross(*d).length() < ALONG && (*p - *on).cross(*along).length() < NEAR
        }
        (
            Line::Ring {
                center,
                axis,
                major,
            },
            Line::Ring {
                center: c,
                axis: n,
                major: r,
            },
        ) => {
            axis.cross(*n).length() < ALONG
                && center.distance(*c) < NEAR
                && (major - r).abs() < NEAR
        }
        _ => false,
    }
}

fn gather(skins: &mut Vec<Skin>, face: FaceId, line: Line) {
    match skins.iter_mut().find(|s| same(&s.line, &line)) {
        Some(s) => s.faces.push(face),
        None => skins.push(Skin {
            faces: vec![face],
            line,
        }),
    }
}

/// The line or ring that a free-form face runs about at the distance
/// `radius` (negative: the face of a bore).
fn fitted(part: &Part, f: FaceId, radius: f64) -> Option<Line> {
    let on: Vec<DVec3> = part.on(f).iter().map(|s| s.p - s.n * radius).collect();
    let far = |from: &dyn Fn(DVec3) -> f64| {
        let best = on.iter().max_by(|a, b| from(**a).total_cmp(&from(**b)));
        best.copied()
    };
    let first = *on.first()?;
    let a = far(&|p| p.distance(first))?;
    let b = far(&|p| p.distance(a))?;
    let along = (b - a).try_normalize()?;
    let bow = |p: DVec3| (p - a).cross(along).length();
    let c = far(&bow)?;
    let line = if bow(c) < ROUND {
        Line::Straight { on: a, along }
    } else {
        // The circle through three points far apart.
        let (u, v) = (b - a, c - a);
        let n = u.cross(v);
        let to = (n.cross(u) * v.length_squared() + v.cross(n) * u.length_squared())
            / (2.0 * n.length_squared());
        Line::Ring {
            center: a + to,
            axis: n.normalize(),
            major: to.length(),
        }
    };
    let off = |p: &DVec3| p.distance(middle(&line, *p));
    on.iter().all(|p| off(p) < ROUND).then_some(line)
}

/// The parts of its line a skin covers: one, or more where the line is met
/// again.
fn stretches(part: &Part, skin: &Skin) -> Vec<Piece> {
    let solid = part.solid;
    let places = move |f: FaceId| {
        let edges = solid.faces[f].loops.iter().flatten();
        edges.flat_map(move |ce| {
            let e = &solid.edges[ce.edge];
            (0..=PLACES).map(move |k| e.eval(e.t0 + (e.t1 - e.t0) * k as f64 / PLACES as f64))
        })
    };
    let merged = |mut spans: Vec<[f64; 2]>, near: f64| {
        spans.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let mut out: Vec<[f64; 2]> = Vec::new();
        for s in spans {
            match out.last_mut() {
                Some(last) if s[0] <= last[1] + near => last[1] = last[1].max(s[1]),
                _ => out.push(s),
            }
        }
        out
    };
    let span = |all: &mut dyn Iterator<Item = f64>| {
        all.fold([f64::INFINITY, f64::NEG_INFINITY], |[lo, hi], x| {
            [lo.min(x), hi.max(x)]
        })
    };
    match skin.line {
        Line::Straight { on, along } => {
            let own = |f: &FaceId| span(&mut places(*f).map(|p| (p - on).dot(along)));
            let spans = merged(skin.faces.iter().map(own).collect(), NEAR);
            let piece = |[a, b]: [f64; 2]| Piece::Straight {
                from: on + along * a,
                to: on + along * b,
            };
            spans.into_iter().map(piece).collect()
        }
        Line::Ring {
            center,
            axis,
            major,
        } => {
            // The angle of a face goes on from that of its own middle, so no
            // face lies across the jump; half a turn each way at most.
            let x = axis.any_orthonormal_vector();
            let y = axis.cross(x);
            let angle = |p: DVec3| (p - center).dot(y).atan2((p - center).dot(x));
            let near = |a: f64, m: f64| m + (a - m + PI).rem_euclid(TAU) - PI;
            let own = |f: &FaceId| {
                let m = angle(part.middle(*f));
                span(&mut places(*f).map(|p| near(angle(p), m)))
            };
            let mut spans: Vec<[f64; 2]> = skin.faces.iter().map(own).collect();
            // All on the turn of the first.
            let base = spans.first().map_or(0.0, |s| s[0]);
            for s in &mut spans {
                let by = TAU * ((s[0] - base + 1e-6) / TAU).floor();
                *s = [s[0] - by, s[1] - by];
            }
            let small = NEAR / major;
            let mut spans = merged(spans, small);
            if spans.len() > 1 && spans[spans.len() - 1][1] - TAU >= spans[0][0] - small {
                let last = spans.pop().unwrap_or_default();
                spans[0][0] = last[0] - TAU;
            }
            let piece = |[a, b]: [f64; 2]| Piece::Bend {
                center,
                axis,
                from: center + (x * a.cos() + y * a.sin()) * major,
                angle: b - a,
            };
            spans.into_iter().map(piece).collect()
        }
    }
}

/// The pieces one after the other from one end to the other.
fn chained(all: Vec<Piece>, failed: NoTube) -> Result<Vec<Piece>, NoTube> {
    let on = |a: &Piece, b: &Piece| {
        a.to().distance(b.from()) < NEAR && a.ways()[1].distance(b.ways()[0]) < 10.0 * ALONG
    };
    // From piece `first`, which is number `own`, on to an end.
    let walk = |first: Piece, own: usize| {
        let mut free = vec![true; all.len()];
        free[own] = false;
        let (mut out, mut last) = (vec![first], own);
        loop {
            let from = out[out.len() - 1];
            let found = (0..all.len()).filter(|i| free[*i]).find_map(|i| {
                let ways = [all[i], all[i].back()];
                ways.into_iter().find(|p| on(&from, p)).map(|p| (i, p))
            });
            let Some((i, p)) = found else {
                return (out, last);
            };
            free[i] = false;
            last = i;
            out.push(p);
        }
    };
    let begin = all.first().ok_or(failed)?.back();
    let (back, end) = walk(begin, 0);
    let last = back[back.len() - 1];
    if on(&last, &begin) {
        return Err(NoTube::Closed);
    }
    let (out, _) = walk(last.back(), end);
    match out.len() == all.len() {
        true => Ok(out),
        false => Err(failed),
    }
}

/// Pieces of one straight or of one bend in turn made one; those without
/// length left out.
fn joined(pieces: Vec<Piece>) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    for p in pieces {
        match (out.last_mut(), p) {
            (Some(Piece::Straight { to, .. }), Piece::Straight { to: end, .. }) => *to = end,
            (
                Some(Piece::Bend {
                    center,
                    axis,
                    angle,
                    ..
                }),
                Piece::Bend {
                    center: c,
                    axis: n,
                    angle: more,
                    ..
                },
            ) if center.distance(c) < NEAR && axis.dot(n) > 1.0 - ALONG => *angle += more,
            _ => out.push(p),
        }
    }
    out
}

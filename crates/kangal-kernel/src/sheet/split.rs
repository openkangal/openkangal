// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bend From Flat (docs/design/sheetmetal-flanges.md): a line drawn on a
//! wall becomes the middle (or a tangent line) of a bend. The wall is split at the two tangent
//! lines, `BA / 2` either side of the line, so the flat pattern keeps the
//! outline it had, and the part past the line turns with everything bent
//! off it.

use super::flat::map_loop;
use super::{
    bend_allowance, convex_wall, outward, walls_overlap, BendFrame, BendRecord, BendSide, Cut,
    EdgeRef, Iso2, KFactor, SheetError, SheetPart, Wall, WallOnEdge,
};
use crate::profile::{Loop, LoopKind, Region, Seg};
use crate::tol::{ANGULAR, LINEAR};
use glam::{DVec2, DVec3};
use std::f64::consts::PI;

/// Where the drawn line lies in the strip the bend takes from the wall.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BendLinePlace {
    /// In the middle.
    #[default]
    Middle,
    /// On the tangent line at the side that stays.
    Fixed,
    /// On the tangent line at the side that turns.
    Moving,
    /// Where the outer faces of both walls meet when the sheet is bent: the
    /// side that stays keeps the size it is drawn with.
    Mould,
}

/// The inputs of a bend from a flat wall.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BendLineSpec {
    pub wall: usize,
    /// Two points of the bend line, in the wall's plane coordinates.
    pub line: [DVec2; 2],
    /// The angle the sheet turns, radians in `(0, π)`.
    pub angle: f64,
    pub side: BendSide,
    pub radius: Option<f64>,
    pub k_factor: Option<KFactor>,
    /// Keep the other side of the line in place (the larger side stays
    /// otherwise). A wall that stands on a bend keeps the side on its bend.
    pub flip_fixed: bool,
    pub place: BendLinePlace,
}

/// The `src` of the edges a bend line adds to a wall's outline; a bend sits
/// on them, so they never make a face.
const SPLIT_SRC: usize = 1 << (usize::BITS - 3);

fn refuse<T>(what: &'static str) -> Result<T, SheetError> {
    Err(SheetError::Refused(what))
}

/// Twice the signed area of a polygon.
fn area(p: &[DVec2]) -> f64 {
    let m = p.len();
    (0..m).map(|i| p[i].perp_dot(p[(i + 1) % m])).sum::<f64>()
}

/// Where the outline is split: for each side of the line the loop, the
/// place of the new edge (always the last), and the two crossing edges.
struct Split {
    fixed: Loop,
    moving: Loop,
    /// The edges the strip cuts: `a` from the fixed to the moving side,
    /// `b` back.
    a: usize,
    b: usize,
}

/// Splits `outer` at the lines `d = -h` and `d = h`, `d` the distance from
/// `on` along `n` (positive on the moving side).
fn split_loop(outer: &Loop, on: DVec2, n: DVec2, h: f64) -> Result<Split, SheetError> {
    let p = &outer.points;
    let m = p.len();
    let d: Vec<f64> = p.iter().map(|&q| (q - on).dot(n)).collect();
    if d.iter().any(|x| x.abs() < h + LINEAR) {
        return refuse("a corner of the wall lies in the bend");
    }
    let mut a = None;
    let mut b = None;
    for i in 0..m {
        let j = (i + 1) % m;
        let straight = outer.segs[i] == Seg::Line;
        if (d[i] < 0.0) != (d[j] < 0.0) {
            if !straight || (p[j] - p[i]).normalize().perp_dot(n).abs() > 1e-7 {
                return refuse(
                    "the wall's edges crossing the bend must be square to the bend line",
                );
            }
            let slot = if d[i] < 0.0 { &mut a } else { &mut b };
            if slot.replace(i).is_some() {
                return refuse("the bend line crosses the wall more than once");
            }
        } else if !straight {
            let deep = outer.segs[i]
                .samples(p[i], p[j])
                .iter()
                .any(|&q| (q - on).dot(n).abs() < h + LINEAR);
            if deep {
                return refuse("a curved edge of the wall reaches the bend");
            }
        }
    }
    let (Some(a), Some(b)) = (a, b) else {
        return refuse("the bend line does not cross the wall");
    };
    // The point of edge `i` at distance `x` from the line.
    let at = |i: usize, x: f64| {
        let j = (i + 1) % m;
        p[i] + (p[j] - p[i]) * ((x - d[i]) / (d[j] - d[i]))
    };
    // From the crossing on edge `from` round to the one on edge `to`.
    let part = |from: usize, to: usize, x: f64| {
        let mut points = vec![at(from, x)];
        let mut segs = vec![Seg::Line];
        let mut src = vec![outer.src[from]];
        let mut k = (from + 1) % m;
        loop {
            points.push(p[k]);
            src.push(outer.src[k]);
            if k == to {
                segs.push(Seg::Line);
                break;
            }
            segs.push(outer.segs[k].clone());
            k = (k + 1) % m;
        }
        points.push(at(to, x));
        segs.push(Seg::Line);
        src.push(SPLIT_SRC);
        Loop {
            points,
            kind: LoopKind::Chain,
            src,
            segs,
        }
    };
    Ok(Split {
        fixed: part(b, a, -h),
        moving: part(a, b, h),
        a,
        b,
    })
}

/// Splits wall `spec.wall` at the line and bends the moving side up.
pub fn bend_from_flat(part: &SheetPart, spec: &BendLineSpec) -> Result<WallOnEdge, SheetError> {
    let (part, bend) = bend_records(part, spec)?;
    let solid = part.solid()?;
    Ok(WallOnEdge { part, solid, bend })
}

/// The records of [`bend_from_flat`], its solid not made.
pub(super) fn bend_records(
    part: &SheetPart,
    spec: &BendLineSpec,
) -> Result<(SheetPart, BendRecord), SheetError> {
    part.validate()?;
    if !(spec.angle.is_finite() && spec.angle > ANGULAR && spec.angle < PI - ANGULAR) {
        return Err(SheetError::BadValue(
            "the bend angle must be between 0 and 180 degrees",
        ));
    }
    let t = part.params.thickness;
    let radius = spec.radius.unwrap_or(part.params.bend_radius);
    if !(radius.is_finite() && radius > LINEAR) {
        return Err(SheetError::BadValue(
            "the bend radius must be greater than 0",
        ));
    }
    let k_factor = spec.k_factor.unwrap_or(part.params.k_factor);
    k_factor.validate()?;
    let k = k_factor.value(radius, t);
    let ba = bend_allowance(spec.angle, radius, t, k);
    let w = spec.wall;
    let wall = part.wall(w)?;
    if wall.region.outer.kind != LoopKind::Chain {
        return refuse("a round wall cannot be bent along a line");
    }
    let [p0, p1] = spec.line;
    let Some(dir) = (p1 - p0).try_normalize() else {
        return refuse("the bend line has no length");
    };
    let m = wall.region.outer.points.len();
    // The side on the wall's own bend stays; else the larger one.
    let mut n = dir.perp();
    let attach = part.bends.iter().find(|b| b.child == w);
    let fixed_is_negative = match attach {
        Some(b) => {
            let o = &wall.region.outer;
            let mid = (o.points[b.child_edge] + o.points[(b.child_edge + 1) % m]) / 2.0;
            (mid - p0).dot(n) < 0.0
        }
        None => {
            let h = match spec.place {
                BendLinePlace::Middle => ba / 2.0,
                _ => 0.0,
            };
            let negative = split_loop(&wall.region.outer, p0, n, h)?;
            let larger = area(&negative.fixed.points).abs() >= area(&negative.moving.points).abs();
            larger != spec.flip_fixed
        }
    };
    if !fixed_is_negative {
        n = -n;
    }
    // The middle of the strip.
    let p0 = match spec.place {
        BendLinePlace::Middle => p0,
        BendLinePlace::Fixed => p0 + n * (ba / 2.0),
        BendLinePlace::Moving => p0 - n * (ba / 2.0),
        BendLinePlace::Mould => p0 + n * (ba / 2.0 - (radius + t) * (spec.angle / 2.0).tan()),
    };
    let split = split_loop(&wall.region.outer, p0, n, ba / 2.0)?;
    let cut_edge = split.fixed.points.len() - 1;
    let pa = split.fixed.points[cut_edge];
    let pb = split.fixed.points[0];
    let o = outward(pa, pb);
    let child = part.walls.len();
    let to_parent = Iso2 {
        origin: pa + o * ba,
        x: o,
    };
    let into_child = to_parent.inverse();

    // Holes and cutouts go to their side; none may lie in the bend.
    let side_of = |l: &Loop| -> Result<bool, SheetError> {
        let d: Vec<f64> = l.outline().iter().map(|&q| (q - p0).dot(n)).collect();
        if d.iter().all(|&x| x < -ba / 2.0 - LINEAR) {
            Ok(false)
        } else if d.iter().all(|&x| x > ba / 2.0 + LINEAR) {
            Ok(true)
        } else {
            refuse("a hole, a cutout, a stamp or a mark lies in the bend")
        }
    };
    let mut fixed_region = Region {
        outer: split.fixed.clone(),
        holes: Vec::new(),
    };
    let mut moving_region = Region {
        outer: map_loop(&split.moving, &into_child),
        holes: Vec::new(),
    };
    for h in &wall.region.holes {
        if side_of(h)? {
            moving_region.holes.push(map_loop(h, &into_child));
        } else {
            fixed_region.holes.push(h.clone());
        }
    }
    let mut fixed_cuts = Vec::new();
    let mut moving_cuts = Vec::new();
    for c in &wall.cuts {
        if side_of(&c.region.outer)? {
            moving_cuts.push(Cut {
                tag: c.tag,
                region: Region {
                    outer: map_loop(&c.region.outer, &into_child),
                    holes: c
                        .region
                        .holes
                        .iter()
                        .map(|h| map_loop(h, &into_child))
                        .collect(),
                },
            });
        } else {
            fixed_cuts.push(c.clone());
        }
    }

    let mut fixed_stamps = Vec::new();
    let mut moving_stamps = Vec::new();
    for s in &wall.stamps {
        if side_of(&s.outline())? {
            moving_stamps.push(s.map(&|p| into_child.apply(p), false));
        } else {
            fixed_stamps.push(s.clone());
        }
    }

    let mut fixed_marks = Vec::new();
    let mut moving_marks = Vec::new();
    let ahead = |p: DVec2| (p - p0).dot(n) > 0.0;
    for m in &wall.marks {
        let (mut stay, mut go) = (m.clone(), m.clone());
        (stay.lines, go.lines) = (Vec::new(), Vec::new());
        (stay.areas, go.areas) = (Vec::new(), Vec::new());
        for (l, strip) in m.lines.iter().zip(m.strips()?) {
            match side_of(&strip)? {
                true => go.lines.push(l.clone()),
                false => stay.lines.push(l.clone()),
            }
        }
        for r in &m.areas {
            match side_of(&r.outer)? {
                true => go.areas.push(r.clone()),
                false => stay.areas.push(r.clone()),
            }
        }
        (go.texts, stay.texts) = m.texts.iter().cloned().partition(|t| ahead(t.at));
        if !go.is_empty() {
            moving_marks.push(go.map(&|p| into_child.apply(p), false));
        }
        if !stay.is_empty() {
            fixed_marks.push(stay);
        }
    }

    // The bends on the wall follow their edges to the side they are on.
    let (a, b) = (split.a, split.b);
    let place = |k: usize| -> Result<(bool, usize), SheetError> {
        if k == a || k == b {
            return Err(SheetError::Refused(
                "the bend line crosses an edge that carries a bend",
            ));
        }
        let run = |from: usize| (k + m - from) % m;
        // Fixed side: the edges after `b` and before `a`.
        if run(b) < (a + m - b) % m {
            Ok((false, run(b)))
        } else {
            Ok((true, run(a)))
        }
    };
    let mut out = part.clone();
    for bend in &mut out.bends {
        if bend.parent == w {
            let (moved, index) = place(bend.edge)?;
            bend.edge = index;
            if moved {
                bend.parent = child;
                bend.edge_points = bend.edge_points.map(|q| into_child.apply(q));
            }
        }
        if bend.child == w {
            let (moved, index) = place(bend.child_edge)?;
            debug_assert!(!moved);
            bend.child_edge = index;
        }
    }
    out.walls[w] = Wall {
        plane: wall.plane,
        region: fixed_region,
        cuts: fixed_cuts,
        stamps: fixed_stamps,
        marks: fixed_marks,
    };
    let mut bend = BendRecord {
        parent: w,
        edge: cut_edge,
        child,
        child_edge: split.moving.points.len() - 1,
        edge_points: [pa, pb],
        axis_origin: DVec3::ZERO,
        axis_dir: DVec3::ZERO,
        radius,
        thickness: t,
        k,
        angle: spec.angle,
        side: spec.side,
        cuts: Vec::new(),
    };
    let frame = BendFrame::new(&out.walls[w], &bend, out.offset);
    bend.axis_origin = frame.origin + frame.n * frame.za;
    bend.axis_dir = frame.e;
    out.walls.push(Wall {
        plane: frame.child_plane(),
        region: moving_region,
        cuts: moving_cuts,
        stamps: moving_stamps,
        marks: moving_marks,
    });
    out.bends.push(bend.clone());
    carry(part, &mut out);
    // Walls that turned may not run into the ones that stayed.
    for x in 1..out.walls.len() {
        for y in x + 1..out.walls.len() {
            let joined = out
                .bends
                .iter()
                .any(|q| (q.parent, q.child) == (x, y) || (q.parent, q.child) == (y, x));
            if let (false, Some(p), Some(q)) = (joined, convex_wall(&out, x), convex_wall(&out, y))
            {
                if walls_overlap(&p, &q) {
                    return Err(SheetError::DoesNotFit {
                        edge: EdgeRef { wall: w, edge: 0 },
                        what: "the bent side runs into another wall",
                    });
                }
            }
        }
    }
    Ok((out, bend))
}

impl SheetPart {
    /// The bends in an order where every bend comes after the one that made
    /// its support (a bend line made later may move a bend to a new wall).
    pub(crate) fn bend_order(&self) -> Vec<usize> {
        let mut made = vec![false; self.walls.len()];
        if let Some(root) = made.first_mut() {
            *root = true;
        }
        let mut done = vec![false; self.bends.len()];
        let mut order = Vec::with_capacity(self.bends.len());
        while let Some(i) = (0..self.bends.len()).find(|&i| !done[i] && made[self.bends[i].parent])
        {
            done[i] = true;
            made[self.bends[i].child] = true;
            order.push(i);
        }
        order
    }
}

/// Stands every wall bent off the split wall on its support's new place:
/// each keeps where it sat along its bend.
fn carry(old: &SheetPart, new: &mut SheetPart) {
    for i in new.bend_order() {
        if i >= old.bends.len() {
            continue;
        }
        let before = old.bend_frame(i);
        let child = new.bends[i].child;
        let along = (old.walls[child].plane.origin - before.origin).dot(before.e);
        let frame = new.bend_frame(i);
        let mut plane = frame.child_plane();
        plane.origin += frame.e * along;
        new.walls[child].plane = plane;
        // The axis abreast of the start of the bend.
        new.bends[i].axis_origin = frame.origin + frame.n * frame.za;
        new.bends[i].axis_dir = frame.e;
    }
}

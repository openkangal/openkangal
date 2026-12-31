// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bends of a sheet as strokes of the press, and a row for each
//! (docs/design/sheet-order.md, "Table of bends").

use super::press::{course, Course};
use super::search::Stroke;
use super::{bends, over, Metal};
use crate::shop::Shop;
use glam::{DVec2, DVec3};
use kangal_kernel::geom::Plane;
use kangal_kernel::sheet::{BendRecord, BendSide, FlatPattern, FormedLine, SheetPart};
use std::f64::consts::PI;

/// Lengths (mm) and angles that agree so well are equal.
const SAME: f64 = 1e-6;

/// Bends in one line that are made together.
#[derive(Clone, Debug, PartialEq)]
pub struct Together {
    /// Their places in the part.
    pub bends: Vec<usize>,
    pub stroke: Stroke,
}

impl Together {
    /// Every bend alone, their directions not known.
    pub(super) fn single(sheet: &SheetPart) -> Vec<Together> {
        let one = |(i, b): (usize, &BendRecord)| Together {
            bends: vec![i],
            stroke: Stroke {
                up: b.side == BendSide::Positive,
                radius: b.radius,
                heading: 0.0,
            },
        };
        sheet.bends.iter().enumerate().map(one).collect()
    }
}

/// A row of the table.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// Which of [`Strokes::all`].
    pub stroke: usize,
    pub up: bool,
    /// How far the sheet turns, radians.
    pub turn: f64,
    /// Inside, mm.
    pub radius: f64,
    /// Along the bend, all of the stroke, mm.
    pub length: f64,
    /// What is taken off both legs, measured to the sharp corner outside;
    /// `None` when they have none.
    pub deduction: Option<f64>,
    /// How far the part reaches from the bend line to either side when it is
    /// made: before it, behind it.
    pub reach: [f64; 2],
}

/// A line that a sheet without walls and bends of its own is folded along.
struct Fold {
    up: bool,
    turn: f64,
    length: f64,
    /// Of the flat sheet, towards the fold before it and the one behind.
    reach: [f64; 2],
}

pub struct Strokes {
    part: SheetPart,
    /// The bends, then the folds of a transition: these have no `bends`.
    pub all: Vec<Together>,
    folds: Vec<Fold>,
    /// For every bend, away from its parent in the parent's plane.
    away: Vec<DVec2>,
}

/// The folds of a transition, in the order they are met from the seam on;
/// their strokes are added to `all`.
fn folds(flat: &FlatPattern, all: &mut Vec<Together>) -> Vec<Fold> {
    let Some(formed) = &flat.part.formed else {
        return Vec::new();
    };
    let outline = flat.region.outer.outline();
    let middle = |i: usize| (formed.lines[i].ends[0] + formed.lines[i].ends[1]) / 2.0;
    let last = formed.lines.len().saturating_sub(1);
    let fold = |(i, l): (usize, &FormedLine)| {
        let along = (l.ends[1] - l.ends[0]).normalize_or_zero();
        // Behind is where the next one lies.
        let on = match i < last {
            true => middle(i + 1) - middle(i),
            false => middle(i) - middle(i.saturating_sub(1)),
        };
        let out = along.perp();
        let out = if out.dot(on) < 0.0 { -out } else { out };
        let mut reach = [0f64; 2];
        for q in &outline {
            let d = (*q - l.ends[0]).dot(out);
            reach = [reach[0].max(-d), reach[1].max(d)];
        }
        all.push(Together {
            bends: Vec::new(),
            stroke: Stroke {
                up: l.turn > 0.0,
                radius: formed.radius,
                heading: along.to_angle().rem_euclid(PI),
            },
        });
        Fold {
            up: l.turn > 0.0,
            turn: l.turn.abs(),
            length: l.ends[0].distance(l.ends[1]),
            reach,
        }
    };
    formed.lines.iter().enumerate().map(fold).collect()
}

impl Strokes {
    pub fn of(flat: &FlatPattern) -> Strokes {
        let part = flat.part.clone();
        let mut all: Vec<Together> = Vec::new();
        let mut lines: Vec<[DVec2; 2]> = Vec::new();
        let mut away = Vec::new();
        for (i, pair) in flat.bend_lines().chunks_exact(2).enumerate() {
            let b = &part.bends[i];
            let line = [0, 1].map(|k| (pair[0][k] + pair[1][k]) / 2.0);
            let out = (pair[1][0] - pair[0][0]).normalize_or_zero();
            let of = |wall: usize| flat.walls[wall].inverse().apply_vector(out);
            away.push(of(b.parent));
            let along = (line[1] - line[0]).normalize_or_zero();
            let same = |k: &usize| {
                let other = &part.bends[all[*k].bends[0]];
                let on = |p: DVec2| along.perp_dot(p - line[0]).abs() < SAME;
                other.side == b.side
                    && (other.angle - b.angle).abs() < SAME
                    && (other.radius - b.radius).abs() < SAME
                    && lines[*k].iter().all(|p| on(*p))
            };
            match (0..all.len()).find(same) {
                Some(k) => all[k].bends.push(i),
                None => {
                    lines.push(line);
                    all.push(Together {
                        bends: vec![i],
                        stroke: Stroke {
                            up: b.side == BendSide::Positive,
                            radius: b.radius,
                            heading: along.to_angle().rem_euclid(PI),
                        },
                    });
                }
            }
        }
        let folds = folds(flat, &mut all);
        Strokes {
            part,
            all,
            folds,
            away,
        }
    }

    /// Can the part be shown and judged between two strokes? Not when it is
    /// folded along lines that are no bends.
    pub fn stepwise(&self) -> bool {
        self.folds.is_empty()
    }

    fn fold(&self, stroke: usize) -> Option<&Fold> {
        let first = self.all.len() - self.folds.len();
        stroke.checked_sub(first).and_then(|k| self.folds.get(k))
    }

    /// The share of every bend from that of every stroke.
    fn shares(&self, of_strokes: &[f64]) -> Vec<f64> {
        let mut out = vec![0.0; self.part.bends.len()];
        for (t, share) in self.all.iter().zip(of_strokes) {
            for b in &t.bends {
                out[*b] = *share;
            }
        }
        out
    }

    fn planes(&self, of_strokes: &[f64]) -> Vec<Plane> {
        let made = self.part.opened(&self.shares(of_strokes));
        made.unwrap_or_else(|_| self.part.walls.iter().map(|w| w.plane).collect())
    }

    /// The outlines of the walls `up` above the lower face.
    fn walls(&self, planes: &[Plane], up: f64) -> Vec<Vec<DVec3>> {
        let walls = self.part.walls.iter().zip(planes);
        let outline = |(w, p): (&kangal_kernel::sheet::Wall, &Plane)| {
            let ring = w.region.outer.outline();
            ring.into_iter()
                .map(|q| p.point(q, self.part.offset + up))
                .collect()
        };
        walls.map(outline).collect()
    }

    /// The middle of a bend.
    fn middle(&self, planes: &[Plane], bend: usize) -> DVec3 {
        let b = &self.part.bends[bend];
        let up = self.part.offset + 0.5 * self.part.params.thickness;
        let outer = &self.part.walls[b.child].region.outer.points;
        let end = outer[b.child_edge];
        let (parent, child) = (&planes[b.parent], &planes[b.child]);
        let [pa, pb] = b.edge_points;
        let near = parent.point((pa + pb) / 2.0, up);
        // The wall's edge may be longer than the bend: abreast of its middle.
        let along = (parent.x * (pb - pa).x + parent.y * (pb - pa).y).normalize_or_zero();
        let far = child.point(end, up);
        (near + far + along * (near - far).dot(along)) / 2.0
    }

    /// The walls with stroke `i` made by `shares[i]`.
    pub fn outlines(&self, shares: &[f64]) -> Vec<Vec<DVec3>> {
        self.walls(&self.planes(shares), 0.5 * self.part.params.thickness)
    }

    /// How the press makes the strokes: in `order`, or in the cheapest one
    /// that goes.
    pub fn course(&self, shop: &Shop, metal: &Metal, order: Option<&[usize]>) -> Course {
        let over = over(&bends(&self.part, shop, metal));
        course(&self.part, &self.all, shop, &over, order)
    }

    /// The stroke a bend is made in.
    pub fn stroke_of(&self, bend: usize) -> Option<usize> {
        self.all.iter().position(|t| t.bends.contains(&bend))
    }

    /// The shares when the first `n` of `order` are made.
    pub fn after(&self, order: &[usize], n: usize) -> Vec<f64> {
        let mut out = vec![0.0; self.all.len()];
        for i in order.iter().take(n) {
            out[*i] = 1.0;
        }
        out
    }

    /// The rows of the strokes made in `order`.
    pub fn rows(&self, order: &[usize]) -> Vec<Row> {
        let row = |(n, i): (usize, &usize)| {
            let t = &self.all[*i];
            if let Some(f) = self.fold(*i) {
                return Row {
                    stroke: *i,
                    up: f.up,
                    turn: f.turn,
                    radius: t.stroke.radius,
                    length: f.length,
                    // Its flat is that of the middle layer with sharp edges.
                    deduction: None,
                    reach: f.reach,
                };
            }
            let b = &self.part.bends[t.bends[0]];
            let sharp = b.angle < PI - 1e-3;
            Row {
                stroke: *i,
                up: t.stroke.up,
                turn: b.angle,
                radius: b.radius,
                length: t.bends.iter().map(|b| self.part.bends[*b].length()).sum(),
                deduction: sharp.then(|| 2.0 * b.setback() - b.allowance()),
                reach: self.reach(&self.after(order, n), t.bends[0]),
            }
        };
        order.iter().enumerate().map(row).collect()
    }

    /// The row of every stroke as the first one made, by its place.
    pub fn alone(&self) -> Vec<Row> {
        let one = |i| self.rows(&[i]);
        (0..self.all.len()).flat_map(one).collect()
    }

    /// How far the part reaches from bend `bend`, still flat, to both sides.
    fn reach(&self, shares: &[f64], bend: usize) -> [f64; 2] {
        let planes = self.planes(shares);
        let at = self.middle(&planes, bend);
        let b = &self.part.bends[bend];
        let (p, out) = (&planes[b.parent], self.away[bend]);
        let out = p.x * out.x + p.y * out.y;
        let faces = [0.0, self.part.params.thickness].map(|up| self.walls(&planes, up));
        let mut reach = [0f64; 2];
        for q in faces.iter().flatten().flatten() {
            let d = (*q - at).dot(out);
            reach = [reach[0].max(-d), reach[1].max(d)];
        }
        reach
    }
}

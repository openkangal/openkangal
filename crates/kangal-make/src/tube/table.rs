// SPDX-License-Identifier: AGPL-3.0-or-later
//! The table for the bending machine and the points it stands for, both ways.
//!
//! Every bend has three values: the push, how far the tube goes on straight
//! before it; the turn of the tube about itself, the signed angle from the
//! plane of the bend before to its own, counter-clockwise seen against the
//! push; and the angle of the bend.

use super::{turned, Piece};
use glam::DVec3;

/// Bends that turn the tube right back have no corner.
const BACK: f64 = std::f64::consts::PI - 1e-3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    /// mm
    pub push: f64,
    /// Radians from -π to π; 0 for the first bend.
    pub turn: f64,
    /// Radians
    pub angle: f64,
    /// Of the middle line, mm.
    pub radius: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    pub rows: Vec<Row>,
    /// The straight after the last bend, mm.
    pub rest: f64,
}

impl Table {
    pub(super) fn of(pieces: &[Piece]) -> Table {
        let mut out = Table::default();
        let mut push = 0.0;
        let mut before: Option<DVec3> = None;
        for piece in pieces {
            match piece {
                Piece::Straight { from, to } => push += from.distance(*to),
                Piece::Bend {
                    center,
                    axis,
                    from,
                    angle,
                } => {
                    let way = piece.ways()[0];
                    let turn = before.map_or(0.0, |b| b.cross(*axis).dot(way).atan2(b.dot(*axis)));
                    before = Some(*axis);
                    out.rows.push(Row {
                        push: std::mem::take(&mut push),
                        turn,
                        angle: *angle,
                        radius: center.distance(*from),
                    });
                }
            }
        }
        out.rest = push;
        out
    }

    /// The table of a tube through `points`, its corners rounded with
    /// `radii`. `None`: a corner has no room for its bend, or is none.
    pub fn through(points: &[DVec3], radii: &[f64]) -> Option<Table> {
        if points.len() < 2 || radii.len() + 2 != points.len() {
            return None;
        }
        let legs: Vec<DVec3> = points.windows(2).map(|w| w[1] - w[0]).collect();
        let mut straight: Vec<f64> = legs.iter().map(|l| l.length()).collect();
        let mut out = Table::default();
        let mut before: Option<DVec3> = None;
        for (i, radius) in radii.iter().enumerate() {
            let (a, b) = (legs[i].try_normalize()?, legs[i + 1].try_normalize()?);
            let axis = a.cross(b).try_normalize()?;
            let angle = a.angle_between(b);
            let taken = radius * (0.5 * angle).tan();
            straight[i] -= taken;
            straight[i + 1] -= taken;
            let turn = before.map_or(0.0, |b| b.cross(axis).dot(a).atan2(b.dot(axis)));
            before = Some(axis);
            out.rows.push(Row {
                push: straight[i],
                turn,
                angle,
                radius: *radius,
            });
        }
        out.rest = *straight.last()?;
        let short = |l: &f64| *l < -1e-9;
        let all = out.rows.iter().map(|r| r.push).chain([out.rest]);
        (!all.into_iter().any(|l| short(&l))).then_some(out)
    }

    /// The straights and bends of the table, begun at `start` along `way`,
    /// the first bend turning about `axis`.
    pub(crate) fn pieces(&self, start: DVec3, way: DVec3, axis: DVec3) -> Vec<Piece> {
        let (mut at, mut way, mut axis) = (start, way, axis);
        let mut out = Vec::new();
        let on = |at: &mut DVec3, way: DVec3, by: f64, out: &mut Vec<Piece>| {
            if by > 0.0 {
                let to = *at + way * by;
                out.push(Piece::Straight { from: *at, to });
                *at = to;
            }
        };
        for r in &self.rows {
            on(&mut at, way, r.push, &mut out);
            axis = turned(axis, way, r.turn);
            let bend = Piece::Bend {
                center: at + axis.cross(way) * r.radius,
                axis,
                from: at,
                angle: r.angle,
            };
            at = bend.to();
            way = turned(way, axis, r.angle);
            out.push(bend);
        }
        on(&mut at, way, self.rest, &mut out);
        out
    }

    /// The points the table stands for: its start, the corner of each bend
    /// (`None` where the tube turns back and has none) and its end.
    pub fn points(&self, start: DVec3, way: DVec3, axis: DVec3) -> Vec<Option<DVec3>> {
        corners(&self.pieces(start, way, axis))
    }
}

pub(super) fn corners(pieces: &[Piece]) -> Vec<Option<DVec3>> {
    let mut out: Vec<Option<DVec3>> = pieces.first().map(|p| Some(p.from())).into_iter().collect();
    for p in pieces {
        if let Piece::Bend {
            center,
            from,
            angle,
            ..
        } = p
        {
            let ahead = center.distance(*from) * (0.5 * angle).tan();
            out.push((*angle < BACK).then(|| *from + p.ways()[0] * ahead));
        }
    }
    out.extend(pieces.last().map(|p| Some(p.to())));
    out
}

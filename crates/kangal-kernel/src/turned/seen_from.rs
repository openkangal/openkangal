// SPDX-License-Identifier: AGPL-3.0-or-later
//! A profile by the axis of another body: the same line in space, with its
//! heights from another place and perhaps the other way.

use super::image::{Area, Image, Piece};
use super::line::Line;
use super::outline::Round;
use super::Profile;
use crate::geom::Frame;
use glam::DVec2;

impl Profile {
    /// `axis` is the same line as its own.
    pub(super) fn seen_from(&self, axis: &Frame) -> Profile {
        let up = self.axis.z.dot(axis.z).signum();
        let from = axis.to_local(self.axis.origin).z;
        let at = |q: DVec2| DVec2::new(q.x, up * q.y + from);
        // The heights of a box change places when they are turned over.
        let boxed = |lo: DVec2, hi: DVec2| {
            let (a, b) = (at(lo), at(hi));
            (a.min(b), a.max(b))
        };
        let round = |r: &Round| Round {
            line: match r.line {
                Line::Straight { a, b } => Line::Straight { a: at(a), b: at(b) },
                Line::Arc {
                    centre,
                    radius,
                    from,
                    span,
                } => Line::Arc {
                    centre: at(centre),
                    radius,
                    from: if up > 0.0 { from } else { -(from + span) },
                    span,
                },
            },
            // The normal of a straight line is to the left of it, which turned
            // over is its right.
            outwards: match r.line {
                Line::Straight { .. } => r.outwards == (up > 0.0),
                Line::Arc { .. } => r.outwards,
            },
            ..r.clone()
        };
        let piece = |p: &Piece| {
            let (lo, hi) = boxed(p.lo, p.hi);
            Piece {
                l: p.l.map(|c| axis.to_local(self.axis.to_world(c))),
                lo,
                hi,
                sag: p.sag,
            }
        };
        let area = |a: &Area| {
            let (lo, hi) = boxed(a.lo, a.hi);
            Area {
                pieces: a.pieces.iter().map(piece).collect(),
                lo,
                hi,
            }
        };
        let (lo, hi) = boxed(self.lo, self.hi);
        Profile {
            axis: *axis,
            rounds: self.rounds.iter().map(round).collect(),
            others: self.others.clone(),
            drawn: Image {
                areas: self.drawn.areas.iter().map(area).collect(),
            },
            loose: self.loose.iter().map(|q| at(*q)).collect(),
            lo,
            hi,
        }
    }
}

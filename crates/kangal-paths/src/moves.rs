// SPDX-License-Identifier: AGPL-3.0-or-later
//! The path: one list of moves. The program, its reader, the picture and the
//! checks all go by it (docs/design/tool-paths.md, "The path").

use crate::piece::Piece;
use glam::{DVec2, DVec3, Vec3Swizzles};

/// How a hole is made.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cycle {
    /// Down with feed, out fast.
    Drill,
    /// The same, waiting so many seconds at the bottom.
    Dwell(f64),
    /// Out of the hole after every so many mm.
    Peck(f64),
    /// The thread: the spindle turns back at the bottom, out with feed.
    Tap,
    /// Out with feed, for a smooth wall.
    Ream,
}

/// Where the tool waits between two holes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Return {
    /// At the height it had before the first.
    #[default]
    High,
    /// Where the feed starts.
    Low,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Coolant {
    #[default]
    None,
    Mist,
    Flood,
}

/// Feeds in mm a minute.
#[derive(Clone, Debug, PartialEq)]
pub enum Move {
    Tool {
        number: u32,
        name: String,
        /// Turns a minute.
        turns: f64,
        coolant: Coolant,
    },
    /// Not cutting, as fast as the machine goes.
    Rapid(DVec3),
    Line {
        to: DVec3,
        feed: f64,
    },
    /// About an upright axis; it may go down on its way.
    Arc {
        to: DVec3,
        centre: DVec2,
        ccw: bool,
        feed: f64,
    },
    /// A hole at `at` down to `bottom`, the tip of the tool; the feed begins
    /// at `from`.
    Hole {
        cycle: Cycle,
        at: DVec2,
        from: f64,
        bottom: f64,
        back: Return,
        feed: f64,
    },
    /// The spindle all the way up, then the table to these angles, radians. The
    /// tool is nowhere in particular after it: a rapid move has to follow.
    Turn {
        tilt: f64,
        turn: f64,
    },
    /// Standing still, seconds.
    Wait(f64),
    /// Words for the person at the machine.
    Note(String),
}

/// How far above the last depth a peck begins again, mm.
const AGAIN: f64 = 0.5;

impl Move {
    /// Where the tool is after it, from `before`.
    pub fn end(&self, before: DVec3) -> DVec3 {
        match self {
            Move::Rapid(to) | Move::Line { to, .. } | Move::Arc { to, .. } => *to,
            Move::Hole { at, from, back, .. } => at.extend(match back {
                Return::High => before.z.max(*from),
                Return::Low => *from,
            }),
            Move::Tool { .. } | Move::Turn { .. } | Move::Wait(_) | Move::Note(_) => before,
        }
    }

    /// The same as moves without cycles; every other move as it is.
    pub fn plain(&self, before: DVec3) -> Vec<Move> {
        let Move::Hole {
            cycle,
            at,
            from,
            bottom,
            feed,
            ..
        } = self
        else {
            return vec![self.clone()];
        };
        let (feed, up) = (*feed, |z: f64| Move::Rapid(at.extend(z)));
        let down = |z: f64| Move::Line {
            to: at.extend(z),
            feed,
        };
        // Sideways at the height it has, unless that is below the start.
        let mut out = vec![up(before.z.max(*from))];
        out.push(up(*from));
        match cycle {
            Cycle::Peck(by) if *by > 0.0 => {
                let mut z = *from;
                while z > bottom + 1e-9 {
                    let next = (z - by).max(*bottom);
                    if z < *from {
                        out.push(up((z + AGAIN).min(*from)));
                    }
                    out.push(down(next));
                    out.push(up(*from));
                    z = next;
                }
            }
            Cycle::Ream | Cycle::Tap => {
                out.push(down(*bottom));
                out.push(down(*from));
            }
            Cycle::Dwell(seconds) => {
                out.push(down(*bottom));
                out.push(Move::Wait(*seconds));
            }
            _ => out.push(down(*bottom)),
        }
        out.push(Move::Rapid(self.end(before)));
        out
    }
}

/// `moves` without cycles.
pub fn plain(moves: &[Move]) -> Vec<Move> {
    let mut at = DVec3::ZERO;
    let mut out = Vec::new();
    for m in moves {
        out.extend(m.plain(at));
        at = m.end(at);
    }
    out
}

/// The moves along `pieces` at height `z`.
pub fn along(pieces: &[Piece], z: f64, feed: f64) -> Vec<Move> {
    let of = |p: &Piece| match *p {
        Piece::Line { b, .. } => Move::Line {
            to: b.extend(z),
            feed,
        },
        Piece::Arc { b, centre, ccw, .. } => Move::Arc {
            to: b.extend(z),
            centre,
            ccw,
            feed,
        },
    };
    pieces.iter().map(of).collect()
}

/// The way of a cutting or rapid move from `before`, seen from above.
pub fn seen_from_above(m: &Move, before: DVec3) -> Option<Piece> {
    let a = before.xy();
    match m {
        Move::Rapid(to) | Move::Line { to, .. } => Some(Piece::Line { a, b: to.xy() }),
        Move::Arc {
            to, centre, ccw, ..
        } => Some(Piece::Arc {
            a,
            b: to.xy(),
            centre: *centre,
            ccw: *ccw,
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hole(cycle: Cycle, back: Return) -> Move {
        Move::Hole {
            cycle,
            at: DVec2::new(10.0, 5.0),
            from: 2.0,
            bottom: -20.0,
            back,
            feed: 100.0,
        }
    }

    #[test]
    fn a_pecked_hole_comes_out_every_time() {
        let before = DVec3::new(0.0, 0.0, 30.0);
        let all = hole(Cycle::Peck(10.0), Return::High).plain(before);
        let downs: Vec<f64> = (all.iter())
            .filter_map(|m| match m {
                Move::Line { to, .. } => Some(to.z),
                _ => None,
            })
            .collect();
        assert_eq!(downs, [-8.0, -18.0, -20.0]);
        let end = |m: &Move| m.end(before);
        assert_eq!(end(&all[all.len() - 1]), DVec3::new(10.0, 5.0, 30.0));
        let low = hole(Cycle::Drill, Return::Low);
        assert_eq!(end(&low), DVec3::new(10.0, 5.0, 2.0));
    }
}

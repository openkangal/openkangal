// SPDX-License-Identifier: AGPL-3.0-or-later
//! The room of a case and how fine its cells are when nobody says it.

use super::case::{FlowCase, FluidPlace, Stream, Warmth};
use super::compute::SEGMENTS;
use super::conditions::{width, Closed};
use super::skins::Rows;
use super::PER_MM;
use super::{closes, layers};
use crate::AnalysisError;
use glam::DVec3;
use kangal_flow::{Fineness, Finer, Opening, Room, Space};
use std::collections::HashMap;

/// Cells across the narrowest opening, before those at the walls are halved.
const ACROSS: f64 = 10.0;
/// Cells across an opening where it is narrowest, at least, when nobody types a size.
const LEAST_ACROSS: f64 = 3.0;
/// Cells are halved this often at most around a narrow opening.
const DEEPEST: u32 = 5;
/// Cells along the size of a body in a stream, the same.
const ALONG: f64 = 16.0;
/// How far the box around bodies reaches before, beside and behind them, in their
/// size.
const BEFORE: f64 = 3.0;
const BESIDE: f64 = 3.0;
const BEHIND: f64 = 8.0;
/// Cells are halved this often at most to have as many across a gap as were asked for.
const GAP_HALVINGS: u32 = 4;
/// Cells far away are this often twice as large as those near the bodies.
const NEARER: u32 = 2;

pub(super) struct Fine {
    pub fineness: Fineness,
    /// Of the cells near the walls before they are halved there, m.
    pub near: f64,
    pub notes: Vec<String>,
}

impl Fine {
    pub fn of(
        case: &FlowCase,
        closed: &Closed,
        rows: &Rows,
        (low, high): (DVec3, DVec3),
    ) -> Result<Fine, AnalysisError> {
        let cells = &case.cells;
        let good = |v: f64| v.is_finite() && v > 0.0;
        if !good(cells.finer) || cells.size.is_some_and(|s| !good(s)) {
            return Err(AnalysisError::BadInput("the size of the cells"));
        }
        let size = high - low;
        let mut notes = Vec::new();
        let mut near = match (cells.size, case.place) {
            (Some(own), _) => own * PER_MM,
            (None, FluidPlace::Around(_)) => size.max_element() / (ALONG * cells.finer),
            (None, _) => closed.narrowest().min(size.min_element()) / (ACROSS * cells.finer),
        };
        if cells.size.is_none() {
            // A large room with a small opening: no more cells than there may be.
            let most = 0.4 * cells.most as f64;
            let least = (size.element_product() / most).cbrt();
            if near < least {
                notes.push(
                    "The cells are larger than usual, since the room is large beside its openings: \
                     type a size to have them finer"
                        .to_owned(),
                );
                near = least;
            }
        }
        // The openings that are narrow for these cells have smaller ones around them.
        let mut finer = match case.place {
            FluidPlace::Around(s) => vec![wake(low, high, &s)],
            _ => Vec::new(),
        };
        if cells.size.is_none() {
            finer.extend(
                closed
                    .openings
                    .iter()
                    .filter_map(|o| narrow(&o.plane, near)),
            );
        }
        let solid = case.warmth.heating().is_some_and(|h| h.solid.is_some());
        let around = matches!(case.place, FluidPlace::Around(_));
        let fineness = Fineness {
            at_walls: cells.at_walls + if around { NEARER } else { 0 },
            in_gaps: match (cells.in_gaps, around) {
                (Some(_), true) => NEARER + GAP_HALVINGS,
                (Some(_), false) => GAP_HALVINGS,
                (None, true) => NEARER + 1,
                (None, false) => 1,
            },
            across: cells.in_gaps.unwrap_or(Fineness::even(1.0).across),
            finer,
            within: cells.within.iter().map(in_metres).collect(),
            on_faces: on_faces(case, rows)?,
            layers: layers::of(case, closed, rows, (low, high)),
            solid,
            allowed: cells.most,
            ..Fineness::even(if around {
                near * f64::from(1 << NEARER)
            } else {
                near
            })
        };
        Ok(Fine {
            fineness,
            near,
            notes,
        })
    }

    /// Length of a triangle in pictures, mm.
    pub fn drawn(&self) -> f64 {
        self.near / PER_MM
    }
}

fn in_metres(f: &Finer) -> Finer {
    let place = match f.place {
        Space::Ball { middle, radius } => Space::Ball {
            middle: middle * PER_MM,
            radius: radius * PER_MM,
        },
        Space::Block { low, high } => Space::Block {
            low: low * PER_MM,
            high: high * PER_MM,
        },
        Space::Turned { middle, axes, half } => Space::Turned {
            middle: middle * PER_MM,
            axes,
            half: half * PER_MM,
        },
        Space::Rod { ends, radius } => Space::Rod {
            ends: ends.map(|p| p * PER_MM),
            radius: radius * PER_MM,
        },
    };
    Finer {
        place,
        size: f.size * PER_MM,
    }
}

/// The largest cells at each face of the walls, m; the smallest of all sizes on it.
fn on_faces(case: &FlowCase, rows: &Rows) -> Result<HashMap<u32, f64>, AnalysisError> {
    let mut out = closes::by_bending(case, rows, SEGMENTS)?;
    for (f, size) in &case.cells.on_faces {
        if let Some(wall) = rows.wall(f.body, f.face) {
            let own = out.entry(wall).or_insert(f64::INFINITY);
            *own = own.min(size * PER_MM);
        }
    }
    Ok(out)
}

/// The box around an opening in which cells of this size are halved until enough of them
/// lie across it.
fn narrow(o: &Opening, size: f64) -> Option<(DVec3, DVec3, u32)> {
    let wide = width(o);
    let often = (LEAST_ACROSS * size / wide).log2().ceil();
    // Not a number is no answer either.
    let deep = (often > 0.0).then(|| (often as u32).min(DEEPEST))?;
    let start = (DVec3::INFINITY, DVec3::NEG_INFINITY);
    let points = o.rim.iter().flatten();
    let (low, high) = points.fold(start, |(l, h), p| (l.min(*p), h.max(*p)));
    Some((low - 0.5 * wide, high + 0.5 * wide, deep))
}

/// The box with smaller cells around the bodies and in what they leave behind.
fn wake(low: DVec3, high: DVec3, s: &Stream) -> (DVec3, DVec3, u32) {
    let size = (high - low).max_element();
    let way = s.velocity.normalize_or_zero() * 2.0 * size;
    let (low, high) = (low - 0.3 * size, high + 0.3 * size);
    (low.min(low + way), high.max(high + way), NEARER - 1)
}

/// The box a stream is computed in: its sides, m.
fn around(low: DVec3, high: DVec3, s: &Stream, rising: bool) -> (DVec3, DVec3) {
    let size = (high - low).max_element();
    let way = s.velocity.normalize_or_zero();
    let mut out = [low, high];
    for k in 0..3 {
        for (side, end) in out.iter_mut().enumerate() {
            let sign = if side == 0 { -1.0 } else { 1.0 };
            let along = way[k] * sign;
            let far = if along > 0.3 {
                BEHIND
            } else if along < -0.3 {
                BEFORE
            } else if rising {
                // The plume is free to go where it wants.
                0.5 * (BESIDE + BEHIND)
            } else {
                BESIDE
            };
            end[k] += sign * far * size;
        }
    }
    for side in [s.ground.map(|g| g.side), s.mirror].into_iter().flatten() {
        let k = usize::from(side / 2).min(2);
        let own = [low, high][usize::from(side % 2)][k];
        out[usize::from(side % 2)][k] = own;
    }
    (out[0], out[1])
}

pub(super) fn room(case: &FlowCase, closed: &Closed, bounds: (DVec3, DVec3)) -> Room {
    match whole_room(case, bounds) {
        Room::Inside(_) => Room::Inside(closed.openings.iter().map(|o| o.plane.clone()).collect()),
        room => room,
    }
}

/// The room without its openings.
pub(super) fn whole_room(case: &FlowCase, (low, high): (DVec3, DVec3)) -> Room {
    match case.place {
        FluidPlace::Around(s) => {
            let rising = matches!(case.warmth, Warmth::Rising(..));
            let (low, high) = around(low, high, &s, rising);
            Room::Box {
                low,
                high,
                openings: Vec::new(),
                repeats: [false; 3],
            }
        }
        _ => Room::Inside(Vec::new()),
    }
}

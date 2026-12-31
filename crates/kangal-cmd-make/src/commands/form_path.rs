// SPDX-License-Identifier: AGPL-3.0-or-later
//! From what is asked in the window of Form Program to a path, and what is to
//! be said of it.

use super::lying::Lying;
use crate::naming::SubName;
use glam::{DVec2, Vec3Swizzles};
use kangal_paths::form::chain::{self, Chain};
use kangal_paths::form::check::{worst, Fault};
use kangal_paths::form::contour::Tips;
use kangal_paths::form::cutter::Cutter;
use kangal_paths::form::finish::{by_height, by_lines, over};
use kangal_paths::form::holder::Holder;
use kangal_paths::form::leftover::Leftover;
use kangal_paths::form::reach;
use kangal_paths::form::ridge;
use kangal_paths::form::rough::{self, Layers};
use kangal_paths::form::skin::Over;
use kangal_paths::form::split;
use kangal_paths::form::stock::Stock;
use kangal_paths::form::traced;
use kangal_paths::mill::{Feeds, Heights};
use kangal_paths::moves::Move;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Layers,
    Lines,
    Height,
    Corners,
}

/// How far a cutter may be in the part besides the triangles' own error, mm.
const SLACK: f64 = 0.02;
/// The holder keeps so far over the part, mm.
const GAP: f64 = 1.0;
/// A layer of its own for a floor larger than so many ends of the cutter.
const FLOOR: f64 = 1.0;

#[derive(Clone, Debug)]
pub struct Asked {
    pub kind: Kind,
    pub cutter: Cutter,
    /// Left standing on all sides.
    pub left: f64,
    /// Deeper each time, at most.
    pub deep: f64,
    /// Between rows of a layer, mm.
    pub rows: f64,
    /// Between lines or heights: typed, or by the ridge on a slope.
    pub apart: Apart,
    /// Of rows and lines to X, radians.
    pub angle: f64,
    pub one_way: bool,
    pub climb: bool,
    /// Down into the metal, radians; `None`: straight.
    pub ramp: Option<f64>,
    pub tolerance: f64,
    /// The raw piece above and beside the part.
    pub above: f64,
    pub beside: f64,
    /// The lowest tip above the lowest place of the part.
    pub lowest: f64,
    pub away: Vec<SubName>,
    pub away_by: f64,
    pub holder: Option<Holder>,
    /// Lines only up to this slope, heights only from it on, radians.
    pub split: Option<f64>,
    /// Only where this larger one left more than so much.
    pub before: Option<(Cutter, f64)>,
    /// Ways to each side of an inner corner.
    pub corners: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Apart {
    Typed(f64),
    /// No higher than so much, up to a slope for lines, from it on for heights.
    Ridge {
        high: f64,
        slope: f64,
    },
}

pub struct Path {
    pub moves: Vec<Move>,
    /// Between lines or heights, mm.
    pub apart: Option<f64>,
    /// Taken away, mm3; only of layers, where the raw piece is known.
    pub removed: Option<f64>,
    /// How far the cutter must stand out of its holder, mm.
    pub out: Option<f64>,
    pub wrong: Option<Wrong>,
}

pub enum Wrong {
    In(Fault),
    Holder(Fault),
    /// A rapid move through metal.
    Fast(kangal_paths::field::Crash),
}

impl Asked {
    /// How far apart lines or heights lie.
    fn apart(&self) -> Result<f64, &'static str> {
        let (high, slope) = match self.apart {
            Apart::Typed(v) => return Ok(v),
            Apart::Ridge { high, slope } => (high, slope),
        };
        if self.cutter.round <= 0.0 {
            return Err("err_frm_round");
        }
        let along = ridge::step(self.cutter.round, f64::INFINITY, high).ok_or("err_tpa_number")?;
        Ok(match self.kind {
            Kind::Height => along * slope.sin(),
            _ => along * slope.cos(),
        })
    }

    pub fn path(
        &self,
        on: &Lying,
        travel: f64,
        start: f64,
        feeds: Feeds,
    ) -> Result<Path, &'static str> {
        let away = match self.away.is_empty() {
            true => None,
            false => Some(on.only(&self.away).ok_or("err_frm_away")?),
        };
        let skin = &on.skin;
        let radius = self.cutter.radius();
        let lowest = on.lo.z + self.lowest;
        if lowest >= on.hi.z {
            return Err("err_mil_flat");
        }
        let over_part = Over {
            skin,
            cutter: self.cutter,
            left: self.left,
            away: away.as_ref().map(|s| (s, self.away_by)),
            lowest,
        };
        let heights = Heights {
            travel: self.above + travel,
            start: self.above + start,
        };
        let sag = 0.5 * self.tolerance;
        let (lo, hi) = (on.lo.xy(), on.hi.xy());
        let cell = (radius / 10.0).max(0.05);
        let mut apart = None;
        let moves = match self.kind {
            Kind::Layers => {
                let (lo, hi) = (lo - self.beside, hi + self.beside);
                let tips = Tips::new(over_part, lo - radius, hi + radius, cell);
                let end = std::f64::consts::PI * radius * radius;
                let floors = skin.flats(FLOOR * end);
                let floors: Vec<f64> = floors.iter().map(|z| z + self.left).collect();
                let zs = rough::heights(self.above, lowest, self.deep, &floors);
                let layers = Layers {
                    top: self.above,
                    lo,
                    hi,
                    apart: self.rows,
                    angle: self.angle,
                    ramp: self.ramp,
                    climb: self.climb,
                    sag,
                };
                rough::moves(&tips, &over_part, &zs, &layers, heights, feeds)
            }
            Kind::Corners => {
                let step = self.apart()?;
                if self.cutter.round <= 0.0 {
                    return Err("err_frm_round");
                }
                let rows = (radius / 4.0).max(0.1);
                let own = traced::corners(&over_part, [lo, hi], rows, self.corners, step, sag);
                if own.is_empty() {
                    return Err("err_frm_corners");
                }
                apart = (self.corners > 0).then_some(step);
                self.joined(&over_part, vec![own], step, heights, feeds)
            }
            Kind::Lines | Kind::Height => {
                let step = self.apart()?;
                apart = Some(step);
                let mut groups = match self.kind {
                    Kind::Lines => vec![by_lines(&over_part, lo, hi, self.angle, step, sag)],
                    _ => {
                        // Round the part from outside, too.
                        let more = radius + self.left + cell;
                        let tips = Tips::new(over_part, lo - more, hi + more, cell);
                        by_height(&tips, lowest, step, sag)
                    }
                };
                if let Some(limit) = self.split {
                    let steep = self.kind == Kind::Height;
                    let own = |g| split::parted(g, &over_part, limit, steep, 2.0 * step);
                    groups = groups.into_iter().map(own).collect();
                }
                if let Some((larger, least)) = self.before {
                    if larger.radius() <= radius {
                        return Err("err_frm_before");
                    }
                    let left = Leftover::new(&over_part, larger, least, lo, hi);
                    groups = groups.into_iter().map(|g| left.parted(g)).collect();
                    if groups.iter().all(Vec::is_empty) {
                        return Err("err_mil_rest");
                    }
                }
                self.joined(&over_part, groups, step, heights, feeds)
            }
        };
        if !moves.iter().any(|m| matches!(m, Move::Line { .. })) {
            return Err("err_mil_flat");
        }
        let within = on.sag + self.tolerance + SLACK;
        let found = worst(&moves, skin, &self.cutter, within);
        let held = self.holder.and_then(|h| h.worst(&moves, skin, within));
        let (removed, crash) = match self.kind {
            Kind::Layers => {
                let (lo, hi) = (lo - self.beside, hi + self.beside);
                let mut raw = Stock::new(lo, hi, self.above, (radius / 8.0).max(0.1));
                let crash = raw.run(&moves, &self.cutter).first().copied();
                (Some(raw.removed()), crash)
            }
            _ => (None, None),
        };
        Ok(Path {
            apart,
            removed,
            out: self
                .holder
                .map(|h| reach::out_of_holder(&moves, skin, h.radius, GAP)),
            wrong: (found.map(Wrong::In))
                .or(held.map(Wrong::Holder))
                .or(crash.map(Wrong::Fast)),
            moves,
        })
    }

    /// The moves along lines or heights: neighbours without a lift.
    fn joined(
        &self,
        on: &Over,
        groups: Vec<Vec<Chain>>,
        step: f64,
        heights: Heights,
        feeds: Feeds,
    ) -> Vec<Move> {
        let sag = 0.5 * self.tolerance;
        let link = |a: glam::DVec3, b: glam::DVec3| {
            let near = !self.one_way && a.xy().distance(b.xy()) < 3.0 * step;
            near.then(|| over(on, a.xy(), b.xy(), sag))
        };
        chain::moves(groups, &link, heights, feeds, !self.one_way)
    }
}

/// The box of the part, and what is cut and not, seen from above.
pub fn lines(moves: &[Move], on: &Lying) -> [Vec<[f64; 2]>; 3] {
    const GAP: [f64; 2] = [f64::NAN; 2];
    let (lo, hi) = (on.lo.xy(), on.hi.xy());
    let corners = [lo, DVec2::new(hi.x, lo.y), hi, DVec2::new(lo.x, hi.y), lo];
    let (mut cut, mut fast) = (Vec::new(), Vec::new());
    let mut at: Option<glam::DVec3> = None;
    // Whether the last point of either line is where the tool is.
    let mut last = None;
    for m in moves {
        let was = at.unwrap_or_else(|| m.end(glam::DVec3::ZERO));
        let to = m.end(was);
        at = Some(to);
        let is_fast = matches!(m, Move::Rapid(_));
        if to.xy().distance(was.xy()) < 1e-9 {
            continue;
        }
        let line = if is_fast { &mut fast } else { &mut cut };
        if last != Some(is_fast) {
            line.push(GAP);
            line.push(was.xy().to_array());
        }
        line.push(to.xy().to_array());
        last = Some(is_fast);
    }
    [corners.map(|p| p.to_array()).to_vec(), cut, fast]
}

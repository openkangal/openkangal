// SPDX-License-Identifier: AGPL-3.0-or-later
//! An explicit profile that is turned and sized on its way along the guide
//! (docs/design/surface-options.md §4): held against a surface or a direction,
//! stretched between two guides, scaled by a law.

use super::fitted::Row;
use super::options::chain_at;
use super::paths::PathLimits;
use super::subtypes::{Station, Stations};
use super::track::turned;
use super::value::Value;
use super::{Chain, Frame, SurfError};
use crate::brep::Solid;
use crate::gsd_ops::support_normal;
use crate::tol;
use glam::{DMat3, DVec3};
use std::rc::Rc;

/// The profile in a plane of the sweep.
type Placed<'a> = Box<dyn Fn(&Station) -> Option<Row<'a>> + 'a>;

/// Points per curve of a profile its reach is read at, and of a fold's path.
const PROFILE_POINTS: usize = 16;
const PATH_POINTS: usize = 24;

/// What the profile's planes are turned by along the guide.
#[derive(Clone, Copy, Debug, Default)]
pub enum HeldBy<'a> {
    /// The frame that turns least.
    #[default]
    Frame,
    /// Its angle to the surface the guide lies on.
    Surface(&'a Solid),
    /// Its angle to a direction.
    Direction(DVec3),
    /// A second guide: the profile's point there at the start stays on it.
    Guide {
        second: &'a Chain,
        /// The profile keeps its proportions; else only its width follows.
        uniform: bool,
    },
}

/// How an explicit profile is carried along its guide.
#[derive(Clone, Debug)]
pub struct Carry<'a> {
    pub spine: Option<&'a Chain>,
    pub held: HeldBy<'a>,
    /// Radians the profile is turned by about the guide; not used with a
    /// second guide.
    pub angle: Value,
    /// The size of the profile about the guide, 1 as drawn; with a second
    /// guide its height above the line between the guides.
    pub scale: Value,
    /// The part of the path the profile is swept along; it is carried there
    /// from the start of the whole one, where it is drawn.
    pub limits: PathLimits,
    /// Stretches the profile folds along are left out.
    pub leave_folds: bool,
}

impl Default for Carry<'_> {
    fn default() -> Self {
        Carry {
            spine: None,
            held: HeldBy::Frame,
            angle: Value::Constant(0.0),
            scale: Value::Constant(1.0),
            limits: [None; 2],
            leave_folds: false,
        }
    }
}

/// The explicit sweep of `profile` along `guide`, carried as `carry` says.
/// The profile is swept from where it is drawn: its place about the guide is
/// the one at the start of the sweep.
pub fn sweep_explicit_carried(
    profile: &Chain,
    guide: &Chain,
    carry: &Carry<'_>,
) -> Result<Solid, SurfError> {
    let guides: Vec<&Chain> = match &carry.held {
        HeldBy::Guide { second, .. } => vec![guide, second],
        _ => vec![guide],
    };
    if (0..=64).any(|k| {
        let s = carry.scale.at(f64::from(k) / 64.0);
        !(s.is_finite() && s > 1e-6)
    }) {
        return Err(SurfError::Scale);
    }
    // A closed guide ends where it starts, and so must the size and the turn.
    let around = |v: &Value| (v.at(1.0) - v.at(0.0)).abs();
    let turns = around(&carry.angle) / std::f64::consts::TAU;
    let whole = carry.limits.iter().all(Option::is_none);
    if whole
        && guide.closed
        && carry.spine.is_none_or(|s| s.closed)
        && (around(&carry.scale) > 1e-9 || (turns - turns.round()).abs() > 1e-9)
    {
        return Err(SurfError::NotRound);
    }
    let mut stations = Stations::new(&guides, carry.spine)?;
    let drawn = stations.from;
    if !whole {
        stations.keep(&carry.limits)?;
    }
    let shown = placed(profile, &stations, drawn, carry)?;
    let make = |st: &Station| -> Option<Row<'_>> { shown(st) };
    let n = profile.curves.len();
    let columns = if profile.closed && n == 1 {
        vec![[0.0, 0.5], [0.5, 1.0]]
    } else {
        (0..n).map(|k| [k as f64, k as f64 + 1.0]).collect()
    };
    if !carry.leave_folds {
        return stations.sheet(&make, columns, profile.closed, false);
    }
    let folds = folded(&stations, &shown, n);
    if folds.is_empty() {
        return stations.sheet(&make, columns, profile.closed, false);
    }
    // The parts between the folds, each a sheet by itself.
    let mut from = stations.from;
    let mut parts = Vec::new();
    for to in folds.iter().map(|f| f.from).chain([stations.to]) {
        // A sliver beside a fold is as sharp as the fold itself.
        if to - from > 1e-3 * (stations.to - stations.from) {
            let part = stations.part([from, to]);
            let make = |st: &Station| -> Option<Row<'_>> { shown(st) };
            parts.push(part.sheet(&make, columns.clone(), profile.closed, false)?);
        }
        from = folds.iter().find(|f| f.from >= to).map_or(to, |f| f.to);
    }
    if parts.is_empty() {
        return Err(SurfError::NoShape { at: 0.0 });
    }
    let refs: Vec<&Solid> = parts.iter().collect();
    Ok(Solid::side_by_side(&refs))
}

/// The profile in every plane of the sweep, as `carry` holds it; it is drawn in
/// the plane at `drawn`.
fn placed<'a>(
    profile: &'a Chain,
    stations: &Stations,
    drawn: f64,
    carry: &'a Carry<'a>,
) -> Result<Placed<'a>, SurfError> {
    // The frame about the guide, and the distance of the second guide.
    let frame = move |st: &Station| -> Option<(Frame, f64)> {
        let at = st.at[0];
        let along = |r: DVec3| Frame { at, r, ..st.frame };
        match &carry.held {
            HeldBy::Frame => Some((along(st.frame.r), 1.0)),
            HeldBy::Surface(s) => Some((along(st.lay(support_normal(s, at)?.0)?), 1.0)),
            HeldBy::Direction(d) => Some((along(st.lay(*d)?), 1.0)),
            HeldBy::Guide { .. } => {
                let to = st.at[1] - at;
                (to.length() > 10.0 * tol::LINEAR)
                    .then(|| st.lay(to))
                    .flatten()
                    .map(|r| (along(r), to.length()))
            }
        }
    };
    let first = stations.station(drawn)?;
    let (start, width) = frame(&first).ok_or(SurfError::NoShape { at: 0.0 })?;
    Ok(Box::new(move |st: &Station| {
        let (here, w) = frame(st)?;
        let (a, s) = (carry.angle.at(st.share), carry.scale.at(st.share));
        let k = w / width;
        let (here, size) = match carry.held {
            HeldBy::Guide { uniform: true, .. } => (here, DVec3::new(1.0, k, k * s)),
            HeldBy::Guide { .. } => (here, DVec3::new(1.0, k, s)),
            _ if a.is_finite() => (turned(&here, a), DVec3::new(1.0, s, s)),
            _ => return None,
        };
        let m = here.matrix() * DMat3::from_diagonal(size) * start.matrix().transpose();
        Some(Rc::new(move |u: f64| here.at + m * (chain_at(profile, u) - start.at)) as Row<'a>)
    }))
}

/// A stretch of the path the profile folds over itself along: there it reaches
/// further in than the path's radius.
#[derive(Clone, Debug, PartialEq)]
pub struct Fold {
    /// Lengths on the path.
    pub from: f64,
    pub to: f64,
    /// The path there.
    pub path: Vec<DVec3>,
    /// How far the profile reaches in: the least radius the path needs.
    pub needs: f64,
    /// The least radius it has there.
    pub has: f64,
}

/// Where the sweep of `profile` folds.
pub fn sweep_folds(
    profile: &Chain,
    guide: &Chain,
    carry: &Carry<'_>,
) -> Result<Vec<Fold>, SurfError> {
    let guides: Vec<&Chain> = match &carry.held {
        HeldBy::Guide { second, .. } => vec![guide, second],
        _ => vec![guide],
    };
    let mut stations = Stations::new(&guides, carry.spine)?;
    let drawn = stations.from;
    if carry.limits.iter().any(Option::is_some) {
        stations.keep(&carry.limits)?;
    }
    let shown = placed(profile, &stations, drawn, carry)?;
    Ok(folded(&stations, &shown, profile.curves.len()))
}

/// The surface runs along the path as fast as `1 - p . k` tells, `p` a point of
/// the profile seen from the path and `k` the bend of it: turning and sizing
/// the profile in its plane add nothing along the path. Not above 0 it folds.
fn folded(stations: &Stations, shown: &Placed<'_>, curves: usize) -> Vec<Fold> {
    let count = PROFILE_POINTS * curves;
    // The free share, the reach of the profile and the radius of the path.
    let read = |s: f64| -> Option<(f64, f64, f64)> {
        let bend = stations.bend(s);
        let k = bend.length();
        if k < 1e-12 {
            return Some((1.0, 0.0, f64::INFINITY));
        }
        let st = stations.station(s).ok()?;
        let row = shown(&st)?;
        let reach = (0..=count)
            .map(|j| row(curves as f64 * j as f64 / count as f64))
            .map(|p| (p - st.frame.at).dot(bend / k))
            .fold(f64::NEG_INFINITY, f64::max);
        Some((1.0 - k * reach, reach, 1.0 / k))
    };
    let folds = |s: f64| read(s).is_some_and(|r| r.0 <= 0.0);
    let places = stations.places();
    let edge = |mut free: f64, mut fold: f64| {
        for _ in 0..50 {
            let mid = 0.5 * (free + fold);
            if folds(mid) {
                fold = mid;
            } else {
                free = mid;
            }
        }
        free
    };
    let mut out = Vec::new();
    let mut k = 0;
    while k < places.len() {
        if !folds(places[k]) {
            k += 1;
            continue;
        }
        let mut last = k;
        while last + 1 < places.len() && folds(places[last + 1]) {
            last += 1;
        }
        let from = if k == 0 {
            places[0]
        } else {
            edge(places[k - 1], places[k])
        };
        let to = if last + 1 == places.len() {
            places[last]
        } else {
            edge(places[last + 1], places[last])
        };
        let there: Vec<(f64, f64, f64)> =
            places[k..=last].iter().filter_map(|&s| read(s)).collect();
        let along = |j: usize| from + (to - from) * j as f64 / PATH_POINTS as f64;
        out.push(Fold {
            from,
            to,
            path: (0..=PATH_POINTS)
                .map(|j| stations.on_path(along(j)))
                .collect(),
            needs: there.iter().map(|r| r.1).fold(0.0, f64::max),
            has: there.iter().map(|r| r.2).fold(f64::INFINITY, f64::min),
        });
        k = last + 1;
    }
    out
}

#[cfg(test)]
#[path = "guided_profile_tests.rs"]
mod tests;

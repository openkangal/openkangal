// SPDX-License-Identifier: AGPL-3.0-or-later
//! A fillet between two surfaces that bound no solid
//! (docs/design/fillet-options.md §11): the ball rolls between a face of each
//! sheet as between two faces of a body ([`super::face_face`]), as long as it
//! touches both. The round is a sheet of its own; the two sheets can be cut
//! at its edges and joined to it.

use super::super::fit::no_ball;
use super::super::general::GeneralError;
use super::super::skin::{skin, skin_between, Skin};
use super::super::LawKind;
use super::ball_size::BallSize;
use super::face_face::{FaceFillet, Roller, GRID};
use super::limits::{FilletLimit, LimitAt};
use super::stretches::halved;
use crate::brep::{EdgeId, FaceId, Solid};
use crate::bspline::BsplineSurface;
use crate::check::check_sheet;
use crate::gsd_ops::{cut_along_from, CutAlongError};
use crate::gsd_surface::{grid_sheet, Chain};
use crate::sew::{join, JoinError, JoinOptions};
use crate::tol;
use glam::DVec3;
use std::fmt;

/// Places looked at along the ball's path.
const LOOKS: usize = 512;

/// A face of a sheet a fillet rolls on.
#[derive(Clone, Copy, Debug)]
pub struct SheetSide<'a> {
    pub sheet: &'a Solid,
    pub face: FaceId,
    /// The ball lies on the side away from the face's normal.
    pub behind: bool,
}

/// A fillet between two sheets.
#[derive(Clone, Debug)]
pub struct SheetFillet {
    /// The round alone.
    pub round: Solid,
    /// Where it touches the first and the second sheet.
    pub contacts: [Chain; 2],
    /// The round and what is left of the sheets, as one sheet; `None` when
    /// they were not to be trimmed.
    pub joined: Option<Solid>,
    /// Where every face of `joined` comes from; empty without it.
    pub faces: Vec<SheetFace>,
}

/// Where a face of the round joined to its sheets comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheetFace {
    /// This face of the round.
    Round(FaceId),
    /// This face of the first (0) or second sheet as it was given.
    Sheet { side: usize, face: FaceId },
}

/// Why there is no fillet between two sheets.
#[derive(Clone, Debug)]
pub enum SheetFilletError {
    BadRadius,
    /// A side is no face of its sheet.
    NoFace,
    /// The ball does not roll between them; why.
    Ball(String),
    /// Sheet `side` cannot be cut at the round's edge.
    Cut {
        side: usize,
        error: CutAlongError,
    },
    Join(JoinError),
    /// The stop of this number cuts nothing off the round, or all of it.
    Stop(usize),
    /// The round is no valid sheet: it turns over itself.
    Folded,
}

impl fmt::Display for SheetFilletError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SheetFilletError::BadRadius => write!(f, "the radius must be positive"),
            SheetFilletError::NoFace => write!(f, "pick a face of each surface"),
            SheetFilletError::Ball(why) => write!(f, "{why}"),
            SheetFilletError::Cut { side, error } => write!(
                f,
                "surface {} cannot be trimmed at the fillet ({error}); extrapolate it or keep it untrimmed",
                side + 1
            ),
            SheetFilletError::Join(e) => write!(f, "the fillet and the surfaces do not join: {e}"),
            SheetFilletError::Stop(k) => {
                write!(f, "the round does not reach stop {}, or nothing is left of it", k + 1)
            }
            SheetFilletError::Folded => {
                write!(f, "the fillet turns over itself: the radius is too large")
            }
        }
    }
}

impl std::error::Error for SheetFilletError {}

pub(super) fn ball(e: GeneralError) -> SheetFilletError {
    SheetFilletError::Ball(match e {
        GeneralError::Unsupported(why) => why.to_string(),
        other => format!("{other:?}"),
    })
}

/// How large the ball between two sheets is along its way.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum SheetBall {
    /// The radius of the fillet all along.
    #[default]
    Even,
    /// From the radius of the fillet to this one, from the end of the round
    /// from which the first sheet lies on the left, seen from the ball.
    To(f64, LawKind),
    /// So large that the contacts are this far apart.
    Width(f64),
    /// So large that the ball touches the face of `side` along these edges
    /// of it.
    Hold { side: usize, edges: Vec<EdgeId> },
}

/// Where a round between two sheets ends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RoundEnds {
    /// Where the ball leaves the first of the two.
    #[default]
    Short,
    /// Where it leaves the second one: past the end of the shorter sheet it
    /// rolls on where that sheet would go on.
    Long,
}

/// A fillet between two sheets as asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct SheetRound {
    pub spec: FaceFillet,
    pub ball: SheetBall,
    pub ends: RoundEnds,
    /// Where the round begins or ends before that. With one of them the longer
    /// part stays, with [`FilletLimit::flip`] the other one; with two what
    /// lies between them.
    pub stops: Vec<FilletLimit>,
    /// Which sheets lose what lies between the round's edges and are joined to
    /// it.
    pub trim: [bool; 2],
}

/// The fillet between a face of one sheet and a face of another. Two sheets
/// that cross leave four corners: the ball lies in the one both faces look
/// into ([`SheetSide::behind`] turns one). With `trim` the sheets lose what
/// lies between the round's edges and are joined to it.
pub fn fillet_surfaces(
    sides: [SheetSide; 2],
    spec: &FaceFillet,
    trim: bool,
) -> Result<SheetFillet, SheetFilletError> {
    let round = SheetRound {
        spec: *spec,
        ball: SheetBall::Even,
        ends: RoundEnds::Short,
        stops: Vec::new(),
        trim: [trim; 2],
    };
    fillet_surfaces_with(sides, &round)
}

/// [`fillet_surfaces`] with everything there is to set. The ball goes on over
/// the edges a face runs into its neighbours smoothly over; the round has a
/// face for every two faces it touches on its way, in their order.
pub fn fillet_surfaces_with(
    sides: [SheetSide; 2],
    asked: &SheetRound,
) -> Result<SheetFillet, SheetFilletError> {
    let spec = &asked.spec;
    let good = |r: f64| r.is_finite() && r > 10.0 * tol::LINEAR && r < tol::MODEL_SIZE;
    let sized = match asked.ball {
        SheetBall::Even => good(spec.radius),
        SheetBall::To(end, _) => good(spec.radius) && good(end),
        SheetBall::Width(w) => good(w),
        SheetBall::Hold { .. } => true,
    };
    if !(sized && spec.shape.valid()) {
        return Err(SheetFilletError::BadRadius);
    }
    if sides.iter().any(|s| s.face >= s.sheet.faces.len()) {
        return Err(SheetFilletError::NoFace);
    }
    let sheets = sides.map(|s| s.sheet);
    let size = match &asked.ball {
        SheetBall::Even => BallSize::Even,
        SheetBall::To(end, kind) => BallSize::To(*end, *kind),
        SheetBall::Width(w) => BallSize::Width(*w),
        SheetBall::Hold { side, edges } => {
            let shift = if *side == 0 { 0 } else { sheets[0].edges.len() };
            BallSize::Hold(edges.iter().map(|e| e + shift).collect())
        }
    };
    let both = beside(&sides);
    let faces = [sides[0].face, sheets[0].faces.len() + sides[1].face];
    let whole = |r: &Roller| touching(r, asked.ends);
    let roller = Roller::between_sheets(&both, faces, spec, &size, &whole).map_err(ball)?;
    let length = roller.length();
    let around = roller.is_closed() && asked.stops.is_empty();
    let range = if roller.is_closed() {
        [0.0, length]
    } else {
        whole(&roller).ok_or_else(|| ball(no_ball()))?
    };
    let range = stopped(&roller, range, &asked.stops)?;
    let skins = skins(
        &roller,
        range,
        around,
        crate::parallel::worth_threads(&both),
    )
    .map_err(ball)?;
    let patches: Vec<BsplineSurface> = skins.iter().map(|s| s.surface.clone()).collect();
    let round = grid_sheet(&[patches], around, false).map_err(|_| SheetFilletError::Folded)?;
    check_sheet(&round).map_err(|_| SheetFilletError::Folded)?;
    let contacts = [0, 1].map(|side| Chain {
        curves: skins.iter().map(|s| s.rows[side].clone()).collect(),
        closed: around,
    });
    let (joined, faces) = if asked.trim == [false; 2] {
        (None, Vec::new())
    } else {
        let (sheet, faces) = trimmed(
            sheets,
            &[&round],
            &contacts,
            [&contacts[1], &contacts[0]],
            asked.trim,
        )?;
        (Some(sheet), faces)
    };
    Ok(SheetFillet {
        round,
        contacts,
        joined,
        faces,
    })
}

/// The sheets side by side as one, the faces the ball lies behind of turned
/// to it, with all of their sheet.
pub(super) fn beside(sides: &[SheetSide]) -> Solid {
    let turned: Vec<Solid> = (sides.iter())
        .map(|s| {
            let mut sheet = s.sheet.clone();
            if s.behind {
                sheet.invert_faces();
            }
            sheet
        })
        .collect();
    Solid::side_by_side(&turned.iter().collect::<Vec<_>>())
}

/// The skins of the round over `range`: one for every two faces touched, one
/// that closes on itself where they never change.
fn skins(
    roller: &Roller,
    range: [f64; 2],
    around: bool,
    many: bool,
) -> Result<Vec<Skin>, GeneralError> {
    let length = roller.length();
    let first = roller.breaks().next().map(|x| x.0);
    let make = |x: f64| roller.profile(x);
    let places = |a: f64, b: f64| -> Vec<f64> {
        (0..=GRID)
            .map(|k| a + (b - a) * k as f64 / GRID as f64)
            .collect()
    };
    if around && first.is_none() {
        let mut s = places(0.0, length);
        s.pop();
        return Ok(vec![skin(&make, s, Some(length), many)?]);
    }
    let [from, to] = match first {
        Some(first) if around => [first, first + length],
        _ => range,
    };
    let mut bounds = vec![from];
    bounds.extend(roller.changes(from, to));
    bounds.push(to);
    let parted = bounds.len() > 2 || around;
    (bounds.windows(2))
        .map(|w| {
            let s = places(w[0], w[1]);
            match parted {
                true => skin_between(&make, s, many),
                false => skin(&make, s, None, many),
            }
        })
        .collect()
}

/// What `stops` leave of `range`.
fn stopped(
    roller: &Roller,
    range: [f64; 2],
    stops: &[FilletLimit],
) -> Result<[f64; 2], SheetFilletError> {
    let mut at = Vec::new();
    for (k, stop) in stops.iter().enumerate() {
        at.push(place_of(roller, range, &stop.at).ok_or(SheetFilletError::Stop(k))?);
    }
    let [lo, hi] = range;
    let out = match at[..] {
        [] => range,
        [s] => {
            let longer = s - lo >= hi - s;
            if longer != stops[0].flip {
                [lo, s]
            } else {
                [s, hi]
            }
        }
        _ => [
            at.iter().copied().fold(f64::INFINITY, f64::min),
            at.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        ],
    };
    if out[1] - out[0] <= 100.0 * tol::LINEAR {
        return Err(SheetFilletError::Stop(0));
    }
    Ok(out)
}

/// Where on the way the round comes to `stop`: the ball's centre stands on
/// the plane or the face, or square beside the point.
fn place_of(roller: &Roller, [lo, hi]: [f64; 2], stop: &LimitAt) -> Option<f64> {
    let off = |s: f64| -> Option<f64> {
        let (c, t) = roller.at(s)?;
        Some(match stop {
            LimitAt::Plane(p) => (c - p.origin).dot(p.normal()),
            LimitAt::Face(f) => {
                let uv = f.surface.project(c);
                (c - f.surface.eval(uv)).dot(f.normal(uv))
            }
            LimitAt::Point(p) => (c - *p).dot(t),
        })
    };
    let far = |s: f64| match stop {
        LimitAt::Point(p) => roller.at(s).map_or(f64::INFINITY, |x| x.0.distance(*p)),
        _ => 0.0,
    };
    let at = |k: usize| lo + (hi - lo) * k as f64 / LOOKS as f64;
    let offs: Vec<Option<f64>> = (0..=LOOKS).map(|k| off(at(k))).collect();
    let k = (0..LOOKS)
        .filter(|&k| matches!((offs[k], offs[k + 1]), (Some(a), Some(b)) if (a < 0.0) != (b < 0.0)))
        .min_by(|&a, &b| far(at(a)).total_cmp(&far(at(b))))?;
    let before = offs[k]? < 0.0;
    Some(halved(
        &|s| off(s).is_some_and(|x| (x < 0.0) == before),
        at(k),
        at(k + 1),
    ))
}

/// The longest part of the way over which the ball touches both sheets, or
/// one of them.
fn touching(roller: &Roller, ends: RoundEnds) -> Option<[f64; 2]> {
    let [start, end] = roller.span();
    let at = |k: usize| start + (end - start) * k as f64 / LOOKS as f64;
    let on = |s: f64| match ends {
        RoundEnds::Short => roller.touches_both(s),
        RoundEnds::Long => roller.touches_one(s),
    };
    let ons: Vec<bool> = (0..=LOOKS).map(|k| on(at(k))).collect();
    let mut best: Option<(usize, usize)> = None;
    let mut from = None;
    for k in 0..=LOOKS + 1 {
        match (ons.get(k).copied().unwrap_or(false), from) {
            (true, None) => from = Some(k),
            (false, Some(first)) => {
                if best.is_none_or(|(a, b)| k - 1 - first > b - a) {
                    best = Some((first, k - 1));
                }
                from = None;
            }
            _ => {}
        }
    }
    let (first, last) = best.filter(|(a, b)| b > a)?;
    // The end between a place where it touches and one where not.
    let end = |mut good: f64, mut bad: f64| {
        for _ in 0..50 {
            let middle = 0.5 * (good + bad);
            if on(middle) {
                good = middle;
            } else {
                bad = middle;
            }
        }
        good
    };
    let lo = match first {
        0 => start,
        k => end(at(k), at(k - 1)),
    };
    let hi = match last {
        LOOKS => roller.span()[1],
        k => end(at(k), at(k + 1)),
    };
    Some([lo, hi])
}

/// The sheets of `trim` cut at the contacts, joined to the parts of the round;
/// what lies on the way from a contact to its line of `to` goes.
pub(super) fn trimmed(
    sheets: [&Solid; 2],
    round: &[&Solid],
    contacts: &[Chain; 2],
    to: [&Chain; 2],
    trim: [bool; 2],
) -> Result<(Solid, Vec<SheetFace>), SheetFilletError> {
    let mut parts: Vec<Solid> = round.iter().map(|&s| s.clone()).collect();
    let mut sources: Vec<Vec<SheetFace>> = Vec::new();
    let mut before = 0;
    for part in round {
        let own = before..before + part.faces.len();
        before = own.end;
        sources.push(own.map(SheetFace::Round).collect());
    }
    for side in (0..2).filter(|&side| trim[side]) {
        let towards = |p: DVec3| {
            let feet = to[side].curves.iter().map(|c| c.closest(p).1);
            let near = feet.min_by(|a, b| a.distance(p).total_cmp(&b.distance(p)));
            let other = near.unwrap_or(p);
            let normal = crate::gsd_ops::support_normal(sheets[side], p);
            let n = normal.map_or(DVec3::ZERO, |x| x.0);
            let d = other - p;
            (d - n * d.dot(n)).normalize_or_zero()
        };
        let cut = cut_along_from(sheets[side], &contacts[side], &towards)
            .map_err(|error| SheetFilletError::Cut { side, error })?;
        let whole = || {
            (
                sheets[side].clone(),
                (0..sheets[side].faces.len()).collect(),
            )
        };
        let (left, from) = cut.unwrap_or_else(whole);
        parts.push(left);
        sources.push(
            from.iter()
                .map(|&face| SheetFace::Sheet { side, face })
                .collect(),
        );
    }
    let parts: Vec<&Solid> = parts.iter().collect();
    let joined = join(&parts, &JoinOptions::default()).map_err(SheetFilletError::Join)?;
    let faces = joined.faces.iter().map(|&(k, f)| sources[k][f]).collect();
    Ok((joined.body, faces))
}

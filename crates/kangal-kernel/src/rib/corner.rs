// SPDX-License-Identifier: AGPL-3.0-or-later
//! Corners of a center curve between two lines (docs/design/tubes.md §2):
//! rounded with an arc, cut in several segments that touch the arc, or left
//! sharp for legs that meet on the mitre ([`super::mitre`]). Also a center
//! curve made of points, and one made longer or shorter at its ends.

use super::{CenterCurve, PathSeg, SweepError, JOIN, TANGENT};
use glam::{DMat3, DVec3};

/// The sharpest corner taken (radians): the tip of a mitre would be longer
/// than 3.7 widths.
pub(super) const SHARPEST: f64 = 150.0 * std::f64::consts::PI / 180.0;

/// Points nearer than this to each other are one (mm).
const SAME: f64 = 1e-3;
/// A turn below this is none (radians): 0.1 degree.
const STRAIGHT: f64 = 0.1 * std::f64::consts::PI / 180.0;

/// What becomes of the corners.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Corner {
    /// Cut at half the angle: the corners stay in the center curve.
    Mitre,
    /// An arc of this radius.
    Round(f64),
    /// A bend of `radius` in `cuts` equal corners.
    Segments { radius: f64, cuts: u32 },
}

/// A center curve through `points`; `closed`: back to the first. Points twice
/// in one place and points on a straight line are left out; their number is
/// told.
pub fn through(points: &[DVec3], closed: bool) -> Result<(CenterCurve, usize), SweepError> {
    if points.iter().any(|p| !p.is_finite()) {
        return Err(SweepError::BadInput("a point of the center curve"));
    }
    let mut kept: Vec<DVec3> = Vec::new();
    for &p in points {
        if kept.last().is_none_or(|q| q.distance(p) > SAME) {
            kept.push(p);
        }
    }
    if closed && kept.len() > 1 && kept[0].distance(kept[kept.len() - 1]) <= SAME {
        kept.pop();
    }
    // Where nothing turns.
    let mut i = 0;
    while kept.len() > 2 && i < kept.len() {
        let n = kept.len();
        let inside = closed || (i > 0 && i + 1 < n);
        let (a, b) = (kept[i] - kept[(i + n - 1) % n], kept[(i + 1) % n] - kept[i]);
        if inside && a.angle_between(b) < STRAIGHT {
            kept.remove(i);
        } else {
            i += 1;
        }
    }
    let n = kept.len();
    if n < 2 || (closed && n < 3) {
        return Err(SweepError::Empty);
    }
    let legs = if closed { n } else { n - 1 };
    let segs = (0..legs)
        .map(|k| PathSeg::Line {
            a: kept[k],
            b: kept[(k + 1) % n],
        })
        .collect();
    let given =
        points.len() - usize::from(closed && points[0].distance(points[points.len() - 1]) <= SAME);
    Ok((CenterCurve { segs, closed }, given - n))
}

/// Does the direction turn at joint `j` of `path` (between segment `j` and the
/// next one)?
pub(super) fn turns_at(path: &CenterCurve, j: usize) -> Option<(DVec3, DVec3)> {
    let next = &path.segs[(j + 1) % path.segs.len()];
    let (a, b) = (path.segs[j].end().1, next.start().1);
    (a.angle_between(b) > TANGENT).then_some((a, b))
}

/// `path` with its corners between lines made as `corner` says. A corner that
/// is not between two lines stays, and the sweep refuses it.
pub fn with_corners(path: &CenterCurve, corner: Corner) -> Result<CenterCurve, SweepError> {
    let (radius, cuts) = match corner {
        Corner::Mitre => return Ok(path.clone()),
        Corner::Round(r) => (r, 0),
        Corner::Segments { radius, cuts } => (radius, cuts.max(1)),
    };
    if !(radius.is_finite() && radius > JOIN) {
        return Err(SweepError::BadInput("the radius of the corners"));
    }
    let n = path.segs.len();
    let joints = if path.closed { n } else { n - 1 };
    // What a corner takes from its two legs, and what stands there.
    let mut taken = vec![[0.0; 2]; n];
    let mut between: Vec<Vec<PathSeg>> = vec![Vec::new(); n];
    // The points a cut corner puts at the ends of the legs beside it.
    let mut moved: Vec<Option<[DVec3; 2]>> = vec![None; n];
    for j in 0..joints {
        let k = (j + 1) % n;
        let Some((a, b)) = turns_at(path, j) else {
            continue;
        };
        let (PathSeg::Line { b: p, .. }, PathSeg::Line { .. }) = (&path.segs[j], &path.segs[k])
        else {
            continue;
        };
        let angle = a.angle_between(b);
        if angle > SHARPEST {
            return Err(SweepError::TooSharp { joint: j });
        }
        let back = radius * (angle / 2.0).tan();
        taken[j][1] = back;
        taken[k][0] = back;
        let axis = a.cross(b).normalize();
        let start = *p - a * back;
        let center = start + axis.cross(a) * radius;
        if cuts == 0 {
            between[j].push(PathSeg::Arc {
                center,
                axis,
                start,
                angle,
            });
            continue;
        }
        // The corners lie on the outside of the arc, in the middle of each cut.
        let step = angle / f64::from(cuts);
        let out = (start - center) / (step / 2.0).cos();
        let corners: Vec<DVec3> = (0..cuts)
            .map(|i| center + DMat3::from_axis_angle(axis, step * (f64::from(i) + 0.5)) * out)
            .collect();
        for w in corners.windows(2) {
            between[j].push(PathSeg::Line { a: w[0], b: w[1] });
        }
        moved[j] = Some([corners[0], corners[corners.len() - 1]]);
    }
    let mut segs = Vec::new();
    for (k, seg) in path.segs.iter().enumerate() {
        match seg {
            PathSeg::Line { a, b } => {
                let [first, last] = taken[k];
                let long = a.distance(*b);
                let rest = long - first - last;
                if rest < -JOIN {
                    return Err(SweepError::ShortLeg { segment: k });
                }
                let way = (*b - *a) / long;
                let before = moved[(k + n - 1) % n].filter(|_| first > 0.0);
                let after = moved[k].filter(|_| last > 0.0);
                let a = before.map_or(*a + way * first, |m| m[1]);
                let b = after.map_or(*b - way * last, |m| m[0]);
                // Two bends that meet leave no straight between them.
                if a.distance(b) > JOIN {
                    segs.push(PathSeg::Line { a, b });
                }
            }
            other => segs.push(other.clone()),
        }
        segs.append(&mut between[k]);
    }
    Ok(CenterCurve {
        segs,
        closed: path.closed,
    })
}

/// The open `path` longer by `by[0]` at its start and `by[1]` at its end, along
/// the tangents there; below 0 shorter, which only a line or an arc can be.
pub fn lengthened(path: &CenterCurve, by: [f64; 2]) -> Result<CenterCurve, SweepError> {
    if by.iter().any(|v| !v.is_finite()) {
        return Err(SweepError::BadInput("the length at the ends"));
    }
    if path.closed || path.segs.is_empty() || by == [0.0; 2] {
        return Ok(path.clone());
    }
    let mut segs = path.segs.clone();
    let last = segs.len() - 1;
    if by[0] != 0.0 {
        let (p, t) = segs[0].start();
        match &mut segs[0] {
            PathSeg::Line { a, .. } => *a -= t * by[0],
            PathSeg::Arc {
                center,
                axis,
                start,
                angle,
            } if by[0] < 0.0 => {
                let turn = -by[0] / center.distance(*start);
                *start = *center + DMat3::from_axis_angle(*axis, turn) * (*start - *center);
                *angle -= turn;
            }
            _ if by[0] > 0.0 => segs.insert(
                0,
                PathSeg::Line {
                    a: p - t * by[0],
                    b: p,
                },
            ),
            _ => return Err(SweepError::ShortLeg { segment: 0 }),
        }
    }
    let end = segs.len() - 1;
    if by[1] != 0.0 {
        let (p, t) = segs[end].end();
        match &mut segs[end] {
            PathSeg::Line { b, .. } => *b += t * by[1],
            PathSeg::Arc {
                center,
                start,
                angle,
                ..
            } if by[1] < 0.0 => *angle += by[1] / center.distance(*start),
            _ if by[1] > 0.0 => segs.push(PathSeg::Line {
                a: p,
                b: p + t * by[1],
            }),
            _ => return Err(SweepError::ShortLeg { segment: last }),
        }
    }
    // Nothing may be shortened away: a leg would run backwards.
    let whole = |s: &PathSeg, was: Option<&PathSeg>| match (s, was) {
        (PathSeg::Arc { angle, .. }, _) => *angle > 1e-9,
        (PathSeg::Line { a, b }, Some(PathSeg::Line { a: a0, b: b0 })) => {
            (*b - *a).dot(*b0 - *a0) > 0.0 && a.distance(*b) > JOIN
        }
        _ => true,
    };
    let (from, to) = (segs.first(), segs.last());
    if !from.is_some_and(|s| whole(s, path.segs.first())) {
        return Err(SweepError::ShortLeg { segment: 0 });
    }
    if !to.is_some_and(|s| whole(s, path.segs.last())) {
        return Err(SweepError::ShortLeg { segment: last });
    }
    Ok(CenterCurve {
        segs,
        closed: false,
    })
}

impl CenterCurve {
    /// Its length; along a spline within a few parts in 10 000.
    pub fn length(&self) -> f64 {
        self.segs.iter().map(PathSeg::length).sum()
    }

    /// The angles of its corners (radians), in their order.
    pub fn corners(&self) -> Vec<f64> {
        let n = self.segs.len();
        let joints = if self.closed { n } else { n.saturating_sub(1) };
        (0..joints)
            .filter_map(|j| turns_at(self, j))
            .map(|(a, b)| a.angle_between(b))
            .collect()
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sides from curves of the kernel, and back.

use crate::area::{Area, Loop, Side, MEET};
use crate::error::LayupError;
use crate::skin::Skin;
use glam::DVec3;
use kangal_kernel::bspline::{BsplineCurve, Interpolation};
use kangal_kernel::curve::{Curve, Line};
use kangal_kernel::tol;
use kangal_kernel::wireframe::Piece;
use std::sync::Arc;

/// Halvings of a piece of a curve.
const DEEPEST: usize = 16;

/// The curve in points, the lines between them within `close` of it. It has to
/// lie on the skin as closely.
pub fn side(skin: &Skin, piece: &Piece, close: f64) -> Result<Side, LayupError> {
    if !(close > 0.0) {
        return Err(LayupError::Value("a tolerance above 0 is needed"));
    }
    let (curve, [a, b]) = piece;
    let at = |t: f64| skin.on_within(curve.eval(t), close).map(|s| s.point);
    let mut points = vec![at(*a)?];
    // Cut first, so that waves and whole circles are not taken for a line.
    const FIRST: usize = 8;
    let mut waiting: Vec<(f64, f64, usize)> = (0..FIRST)
        .rev()
        .map(|n| {
            let t = |n: usize| a + (b - a) * n as f64 / FIRST as f64;
            (t(n), t(n + 1), 0)
        })
        .collect();
    let straight = matches!(curve, Curve::Line(_)) && skin_is_flat(skin);
    if straight {
        waiting = vec![(*a, *b, DEEPEST)];
    }
    while let Some((from, to, depth)) = waiting.pop() {
        let (p, q) = (points[points.len() - 1], at(to)?);
        let middle = 0.5 * (from + to);
        let off = at(middle)?.distance(0.5 * (p + q));
        // Half the way along the curve need not be half the way of the chord.
        let across = (at(middle)? - p).reject_from((q - p).normalize_or_zero());
        let bent = if p.distance(q) > MEET {
            across.length()
        } else {
            off
        };
        if bent > close && depth < DEEPEST {
            waiting.push((middle, to, depth + 1));
            waiting.push((from, middle, depth + 1));
        } else {
            points.push(q);
        }
    }
    Ok(Side { points })
}

fn skin_is_flat(skin: &Skin) -> bool {
    use kangal_kernel::surface::Surface;
    matches!(skin.single(), Some((Surface::Plane(_), _)))
}

/// Closed contours from curves in any order and direction, whose ends lie
/// within `close` of each other.
pub fn contours(skin: &Skin, pieces: &[Piece], close: f64) -> Result<Vec<Loop>, LayupError> {
    let mut left = pieces
        .iter()
        .map(|p| side(skin, p, close))
        .collect::<Result<Vec<_>, _>>()?;
    let mut out = Vec::new();
    while !left.is_empty() {
        let mut sides = vec![left.remove(0)];
        while sides[sides.len() - 1].end().distance(sides[0].start()) > close {
            let end = sides[sides.len() - 1].end();
            let gap = |s: &Side| s.start().distance(end).min(s.end().distance(end));
            let nearest = (0..left.len()).min_by(|&i, &j| gap(&left[i]).total_cmp(&gap(&left[j])));
            let open = |gap: f64| LayupError::Open { at: end, gap };
            let Some(n) = nearest else {
                return Err(open(end.distance(sides[0].start())));
            };
            let next = left.remove(n);
            if gap(&next) > close {
                return Err(open(gap(&next)));
            }
            let ahead = next.start().distance(end) <= next.end().distance(end);
            let mut next = if ahead { next } else { next.reversed() };
            // Each was fitted for itself: they meet in the end of the first.
            next.points[0] = end;
            sides.push(next);
        }
        let start = sides[0].start();
        if let Some(last) = sides.last_mut().and_then(|s| s.points.last_mut()) {
            *last = start;
        }
        out.push(Loop::new(sides)?);
    }
    Ok(out)
}

/// A side as a curve: a line when it is one, else a spline through its points.
pub fn curve(side: &Side) -> Result<Piece, LayupError> {
    let (a, b) = (side.start(), side.end());
    let along = (b - a).normalize_or_zero();
    let off = |p: &DVec3| (*p - a).reject_from(along).length();
    if along != DVec3::ZERO && side.points.iter().all(|p| off(p) <= tol::LINEAR) {
        return Ok((Curve::Line(Line::through(a, b)), [0.0, a.distance(b)]));
    }
    let closed = a.distance(b) <= MEET;
    let n = side.points.len() - usize::from(closed);
    let options = Interpolation {
        closed,
        ..Interpolation::default()
    };
    let fit = BsplineCurve::interpolate(&side.points[..n], &options)
        .map_err(|e| LayupError::Body(format!("a side is no curve: {e}")))?;
    let range = fit.domain();
    Ok((Curve::Bspline(Arc::new(fit)), range))
}

impl Area {
    /// What closed curves bound: the largest one outside, the others as holes.
    pub fn within(skin: &Skin, pieces: &[Piece], close: f64) -> Result<Area, LayupError> {
        let mut loops = contours(skin, pieces, close)?;
        loops.sort_by(|a, b| enclosed(b).total_cmp(&enclosed(a)));
        Area::new(skin, loops)
    }

    /// All of the skin. Its edges know their inside, so that a tube with an
    /// edge at each end is one as well.
    pub fn whole(skin: &Skin, close: f64) -> Result<Area, LayupError> {
        let sheet = skin.sheet();
        let free = sheet.free_edges();
        let used = sheet.faces.iter().flat_map(|f| f.loops.iter().flatten());
        let pieces: Vec<Piece> = used
            .filter(|c| free.contains(&c.edge))
            .map(|c| {
                let e = &sheet.edges[c.edge];
                let along = if c.reversed {
                    [e.t1, e.t0]
                } else {
                    [e.t0, e.t1]
                };
                (e.curve.clone(), along)
            })
            .collect();
        if pieces.is_empty() {
            return Err(LayupError::Skin("it is closed and has no edge".into()));
        }
        Ok(Area::turned(contours(skin, &pieces, close)?, true))
    }

    /// The contours as curves, for the document and the drawing.
    pub fn curves(&self) -> Result<Vec<Vec<Piece>>, LayupError> {
        let own = |l: &Loop| l.sides.iter().map(curve).collect();
        self.loops.iter().map(own).collect()
    }
}

/// Twice the flat area a contour goes round.
fn enclosed(l: &Loop) -> f64 {
    let points: Vec<DVec3> = l.points().collect();
    let around = points
        .windows(3)
        .map(|w| (w[1] - points[0]).cross(w[2] - points[0]));
    around.sum::<DVec3>().length()
}

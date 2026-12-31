// SPDX-License-Identifier: AGPL-3.0-or-later
//! A ply cut into pieces that are laid one by one (docs/design/composites.md,
//! "Draping"): cuts run over it from edge to edge.

use crate::area::{Area, Side};
use crate::border::{cut, joined};
use crate::curves::side;
use crate::error::LayupError;
use crate::rosette::Rosette;
use crate::skin::Skin;
use glam::DVec3;
use kangal_kernel::wireframe::Piece;

/// Steps a cut is followed in to find where it enters and leaves the ply.
const STEPS: usize = 400;

/// One piece of a contour or of a cut on the way round.
struct Way {
    side: Side,
    /// The number of the cut, for its two directions.
    cut: Option<usize>,
}

/// Curves that meet end to end, in any order and direction, as rows of points.
pub fn chains(skin: &Skin, pieces: &[Piece], close: f64) -> Result<Vec<Side>, LayupError> {
    let read = pieces.iter().map(|p| side(skin, p, close));
    let mut left = read.collect::<Result<Vec<_>, _>>()?;
    let mut out = Vec::new();
    while let Some(mut own) = left.pop() {
        // Once ahead from its end, then once more from its start.
        for _ in 0..2 {
            loop {
                let end = own.end();
                let meets = |p: DVec3| p.distance(end) <= close;
                let next = (left.iter()).position(|s| meets(s.start()) || meets(s.end()));
                let Some(next) = next.map(|n| left.remove(n)) else {
                    break;
                };
                let ahead = meets(next.start());
                let next = if ahead { next } else { next.reversed() };
                own.points.extend(&next.points[1..]);
            }
            own = own.reversed();
        }
        out.push(own);
    }
    Ok(out)
}

/// Straight over the skin through `at`, both ways to the edge of the area,
/// `angle` degrees from the rosette there.
pub fn straight(
    skin: &Skin,
    area: &Area,
    rosette: &Rosette,
    at: DVec3,
    angle: f64,
    close: f64,
) -> Result<Side, LayupError> {
    let from = skin.on(at)?;
    let along = rosette.direction(&from, angle)?;
    let points = area.loops.iter().flat_map(|l| l.points());
    let reach = points.map(|p| p.distance(at)).fold(0.0, f64::max);
    let step = 4.0 * reach / STEPS as f64;
    let run = |along: DVec3| {
        let (mut spot, mut along) = (from, along);
        let mut out = Vec::new();
        for _ in 0..STEPS {
            (spot, along) = skin.walk(spot, along, step);
            out.push(spot.point);
            let near = area.nearest(spot.point, spot.normal);
            if !near.is_some_and(|n| n.inside && n.distance > close) {
                break;
            }
        }
        out
    };
    let mut points = run(-along);
    points.reverse();
    points.push(from.point);
    points.extend(run(along));
    Ok(Side { points })
}

impl Area {
    /// The pieces a cut leaves; the area itself when it does not meet it.
    pub fn divided(&self, skin: &Skin, along: &Side, close: f64) -> Result<Vec<Area>, LayupError> {
        let runs = self.runs(skin, along, close)?;
        if runs.is_empty() {
            return Ok(vec![self.clone()]);
        }
        let ends: Vec<DVec3> = runs.iter().flat_map(|r| [r.start(), r.end()]).collect();
        let sides = self.loops.iter().flat_map(|l| &l.sides);
        let mut left: Vec<Way> = sides
            .flat_map(|s| cut(s, &ends, close))
            .map(|side| Way { side, cut: None })
            .collect();
        for (n, run) in runs.into_iter().enumerate() {
            for side in [run.reversed(), run] {
                left.push(Way { side, cut: Some(n) });
            }
        }
        let (mut outer, mut holes) = (Vec::new(), Vec::new());
        while !left.is_empty() {
            let ring = ring(&mut left, close)?;
            let cuts: Vec<usize> = ring.iter().filter_map(|w| w.cut).collect();
            // On both sides of a cut lies the same piece.
            if (1..cuts.len()).any(|n| cuts[..n].contains(&cuts[n])) {
                return Err(LayupError::OnePiece);
            }
            let own: Vec<Side> = ring.into_iter().map(|w| w.side).collect();
            match cuts.is_empty() {
                true => holes.push(own),
                false => outer.push(vec![own]),
            }
        }
        for hole in holes {
            let at = skin.at(hole[0].start(), None);
            let mut around = None;
            for (n, own) in outer.iter().enumerate() {
                let area = joined(vec![own[0].clone()])?;
                let near = area.nearest(at.point, at.normal).filter(|n| n.inside);
                let off = near.map(|n| n.distance);
                if off.is_some_and(|d| around.is_none_or(|(least, _)| d < least)) {
                    around = off.map(|d| (d, n));
                }
            }
            let (_, n) = around.ok_or(LayupError::OnePiece)?;
            outer[n].push(hole);
        }
        outer.into_iter().map(joined).collect()
    }

    /// The parts of a cut that lie in the area, each from edge to edge.
    fn runs(&self, skin: &Skin, along: &Side, close: f64) -> Result<Vec<Side>, LayupError> {
        let near = |p: DVec3| {
            let spot = skin.at(p, None);
            (spot.point, self.nearest(spot.point, spot.normal))
        };
        let within = |p: DVec3| near(p).1.is_some_and(|n| n.inside && n.distance > close);
        let step = along.length() / STEPS as f64;
        let mut points = vec![along.start()];
        for w in along.points.windows(2) {
            let count = (w[0].distance(w[1]) / step).ceil().max(1.0) as usize;
            points.extend((1..=count).map(|k| near(w[0].lerp(w[1], k as f64 / count as f64)).0));
        }
        // On the contour between a point outside and one inside.
        let border = |mut out: DVec3, mut inside: DVec3| {
            for _ in 0..60 {
                let middle = near(0.5 * (out + inside)).0;
                match within(middle) {
                    true => inside = middle,
                    false => out = middle,
                }
            }
            near(inside).1.map_or(inside, |n| n.point)
        };
        let mut runs = Vec::new();
        let mut open: Option<Vec<DVec3>> = None;
        for (n, p) in points.iter().enumerate() {
            let last = n.checked_sub(1).map(|n| points[n]);
            match (within(*p), open.take(), last) {
                (true, Some(mut run), _) => {
                    run.push(*p);
                    open = Some(run);
                }
                (true, None, Some(last)) => open = Some(vec![border(last, *p), *p]),
                (true, None, None) => return Err(LayupError::CutEnds { at: *p }),
                (false, Some(mut run), Some(last)) => {
                    run.push(border(*p, last));
                    run.dedup_by(|a, b| a.distance(*b) <= 1e-9);
                    runs.push(Side { points: run });
                }
                (false, ..) => {}
            }
        }
        match open {
            Some(run) => Err(LayupError::CutEnds {
                at: run[run.len() - 1],
            }),
            None => Ok(runs),
        }
    }
}

/// The way round one piece: from the contour into a cut, and out of a cut onto
/// the contour.
fn ring(left: &mut Vec<Way>, close: f64) -> Result<Vec<Way>, LayupError> {
    let mut out = vec![left.remove(0)];
    loop {
        let last = &out[out.len() - 1];
        let (end, off_cut) = (last.side.end(), last.cut.is_some());
        let first = &out[0];
        let gap = |w: &Way| w.side.start().distance(end);
        let nearest = |cuts: bool| {
            let own = (0..left.len()).filter(|n| left[*n].cut.is_some() == cuts);
            own.map(|n| (gap(&left[n]), n))
                .min_by(|a, b| a.0.total_cmp(&b.0))
        };
        let into_cut = nearest(true).filter(|n| !off_cut && n.0 <= 2.0 * close);
        // The first one was the way out of a cut when that one ends in it.
        let home = gap(first);
        if into_cut.is_none() && home <= 2.0 * close && (first.cut.is_none() || !off_cut) {
            return Ok(out);
        }
        let next = into_cut.or(nearest(false));
        let Some((_, n)) = next.filter(|n| n.0 <= 2.0 * close) else {
            let gap = next.map_or(home, |n| n.0);
            return Err(LayupError::Open { at: end, gap });
        };
        out.push(left.remove(n));
    }
}

#[cfg(test)]
#[path = "divide_tests.rs"]
mod tests;

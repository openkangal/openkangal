// SPDX-License-Identifier: AGPL-3.0-or-later
//! Plies in pieces: along curves, or straight through their start; and which
//! straight cuts help where the cloth of a ply locks.

use super::build::{Laid, CLOSE};
use super::start::start;
use glam::DVec3;
use kangal_kernel::wireframe::Piece;
use kangal_layup::area::{Area, Side};
use kangal_layup::divide::{chains, straight};
use kangal_layup::skin::Spot;
use kangal_layup::LayupError;

/// Directions of a cut that are tried, degrees from 0 of the layup: one alone
/// first, then a cross.
const TRIED: [&[f64]; 6] = [
    &[0.0],
    &[90.0],
    &[45.0],
    &[-45.0],
    &[0.0, 90.0],
    &[45.0, -45.0],
];

fn cut_by(laid: &Laid, whole: &Area, cuts: &[Side]) -> Result<Vec<Area>, LayupError> {
    let mut pieces = vec![whole.clone()];
    for cut in cuts {
        let before = pieces.len();
        let each = pieces.iter().map(|p| p.divided(&laid.skin, cut, CLOSE));
        pieces = each.collect::<Result<Vec<_>, _>>()?.concat();
        if pieces.len() == before {
            return Err(LayupError::Value("a cut does not meet its ply"));
        }
    }
    Ok(pieces)
}

/// Straight cuts through the start of a ply, each at its angle and moved
/// sideways by so much over the skin.
fn through(laid: &Laid, whole: &Area, cuts: &[(f64, f64)]) -> Result<Vec<Side>, LayupError> {
    let from = start(&laid.skin, whole);
    let one = |(angle, by): &(f64, f64)| {
        let at = aside(laid, from, *angle, *by)?;
        straight(&laid.skin, whole, &laid.rosette, at.point, *angle, CLOSE)
    };
    cuts.iter().map(one).collect()
}

/// `by` to the left of a place when one looks along `angle` there.
pub(super) fn aside(laid: &Laid, from: DVec3, angle: f64, by: f64) -> Result<Spot, LayupError> {
    let at = laid.skin.on(from)?;
    if by == 0.0 {
        return Ok(at);
    }
    let along = laid.rosette.direction(&at, angle)?;
    let across = at.normal.cross(along) * by.signum();
    Ok(laid.skin.walk(at, across, by.abs()).0)
}

fn has_common_divisor(mut a: usize, mut b: usize) -> bool {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a > 1
}

/// The place of joint `n` of so many places, in steps from the middle.
fn place(n: usize, places: usize) -> f64 {
    if places == 3 {
        return [0.0, 1.0, -1.0][n % 3];
    }
    let on = (places.div_ceil(2)..places).find(|m| !has_common_divisor(*m, places));
    let at = n * on.unwrap_or(1) % places;
    // Those of the upper half lie on the other side of the middle.
    match 2 * at > places {
        true => at as f64 - places as f64,
        false => at as f64,
    }
}

/// How far aside the cut at each of the `angles` of a ply lies when `before` it
/// so many plies have one at the same angle. Over three places: in the middle,
/// to the one side, to the other, and again, so that of any three plies in turn
/// no two are the same. Over more of them each ply goes about half of the places
/// on, so that the joints of neighbours lie far apart.
pub(super) fn staggered<'a>(
    angles: &[f64],
    before: impl Iterator<Item = &'a [f64]> + Clone,
    stagger: f64,
    places: usize,
) -> Vec<(f64, f64)> {
    let aside = |a: &f64| {
        let same = before.clone().filter(|b| b.contains(a)).count();
        (*a, stagger * place(same, places))
    };
    angles.iter().map(aside).collect()
}

/// Ply `n` cut along curves, and straight at angles from 0 degrees at its start,
/// each moved aside.
pub(super) fn pieces(
    laid: &Laid,
    n: usize,
    along: &[Piece],
    straight: &[(f64, f64)],
) -> Result<Vec<Area>, LayupError> {
    let whole = &laid.plies[n].area;
    let mut cuts = chains(&laid.skin, along, CLOSE)?;
    cuts.extend(through(laid, whole, straight)?);
    cut_by(laid, whole, &cuts)
}

impl Laid {
    /// The straight cuts with which ply `n` can be laid, as few as there have to
    /// be and of these the ones with the least shear: none when it needs none,
    /// `None` when no cut that is tried helps.
    pub fn propose_cuts(&self, n: usize) -> Result<Option<Vec<f64>>, LayupError> {
        let ply = &self.plies[n];
        let (seed, mesh) = (start(&self.skin, &ply.area), self.mesh());
        let shear = |pieces: Vec<Area>| -> Result<Option<f64>, LayupError> {
            let cloth = self.lay_pieces(pieces, ply.layer.angle, seed, mesh)?;
            let laid = cloth.places()?.is_empty();
            Ok(laid.then(|| cloth.largest_shear().map_or(0.0, |s| s.0)))
        };
        if shear(vec![ply.area.clone()])?.is_some() {
            return Ok(Some(Vec::new()));
        }
        for count in 1..=2 {
            let mut best: Option<(f64, &[f64])> = None;
            for angles in TRIED.into_iter().filter(|t| t.len() == count) {
                let middle: Vec<(f64, f64)> = angles.iter().map(|a| (*a, 0.0)).collect();
                let cuts = through(self, &ply.area, &middle)
                    .and_then(|cuts| cut_by(self, &ply.area, &cuts))
                    .and_then(&shear);
                // One that does not run through is no answer; the next may be.
                let Ok(Some(own)) = cuts else { continue };
                if best.is_none_or(|(least, _)| own < least) {
                    best = Some((own, angles));
                }
            }
            if let Some((_, angles)) = best {
                return Ok(Some(angles.to_vec()));
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::place;

    #[test]
    fn joints_of_neighbours_lie_far_apart() {
        for places in 2..=12 {
            let all: Vec<f64> = (0..places).map(|n| place(n, places)).collect();
            // Every place once before one comes again.
            let mut sorted = all.clone();
            sorted.sort_by(f64::total_cmp);
            sorted.dedup();
            assert_eq!(sorted.len(), places, "{all:?}");
            assert_eq!(place(places, places), all[0]);
        }
        // Five places: two or three steps from one ply to the next.
        let five: Vec<f64> = (0..5).map(|n| place(n, 5)).collect();
        assert_eq!(five, [0.0, -2.0, 1.0, -1.0, 2.0]);
    }
}

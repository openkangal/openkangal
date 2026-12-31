// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two curves opposite each other, cut into places that belong together
//! (docs/design/form-finding.md): evenly by length between corners, a corner
//! of one on a corner of the other, or on the same share of its length when
//! the other has none.

use super::track::ArcTable;
use super::{four_sides, started_at, Chain, SurfError, TANGENT_BREAK};
use crate::bspline::BsplineCurve;
use glam::DVec3;

/// Samples of a curve when the direction of two is compared.
const COMPARED: usize = 16;

/// A curve with its places, by length from its start; on a closed one the
/// last is the first again.
#[derive(Clone, Debug)]
pub struct Paced {
    arc: ArcTable,
    places: Vec<f64>,
}

impl Paced {
    /// The points at the places.
    pub fn points(&self) -> Vec<DVec3> {
        self.places.iter().map(|&s| self.arc.at(s).0).collect()
    }

    /// The length of the curve.
    pub fn length(&self) -> f64 {
        self.arc.length()
    }

    pub(super) fn curves(&self) -> &[BsplineCurve] {
        &self.arc.curves
    }

    /// The point at `u`, counted in places.
    pub(super) fn at(&self, u: f64) -> DVec3 {
        let k = (u.max(0.0) as usize).min(self.places.len() - 2);
        let [a, b] = [self.places[k], self.places[k + 1]];
        self.arc.at(a + (b - a) * (u - k as f64)).0
    }
}

/// Two curves with as many places each.
#[derive(Clone, Debug)]
pub struct Pair {
    pub sides: [Paced; 2],
    /// The places of corners between the ends.
    pub breaks: Vec<usize>,
    /// Closed curves without any corner.
    pub smooth: bool,
}

/// Does the chain turn sharply where curve `j` starts?
fn sharp(chain: &Chain, j: usize) -> bool {
    let n = chain.curves.len();
    if j == 0 && !chain.closed {
        return false;
    }
    let before = chain.curves[(j + n - 1) % n].end_tangent();
    let after = chain.curves[j].start_tangent();
    before
        .normalize_or_zero()
        .angle_between(after.normalize_or_zero())
        > TANGENT_BREAK
}

/// How many corners the chain has.
pub fn corner_count(chain: &Chain) -> usize {
    (0..chain.curves.len()).filter(|&j| sharp(chain, j)).count()
}

/// The closed chain started where curve `j` starts.
fn from_joint(chain: &Chain, j: usize) -> Chain {
    let mut curves: Vec<BsplineCurve> = chain.curves.clone();
    curves.rotate_left(j);
    Chain {
        curves,
        closed: true,
    }
}

/// The corner nearest to `p` as the start; without one the place nearest.
fn started_near(chain: &Chain, p: DVec3) -> Result<Chain, SurfError> {
    let away = |j: &usize| chain.curves[*j].start().distance(p);
    let corner = (0..chain.curves.len())
        .filter(|&j| sharp(chain, j))
        .min_by(|a, b| away(a).total_cmp(&away(b)));
    match corner {
        Some(j) => Ok(from_joint(chain, j)),
        None => started_at(chain, p),
    }
}

/// `a` and `b` run the same way, closed ones from places near each other and
/// from a corner when there is one. Both open or both closed.
pub fn matched(a: &Chain, b: &Chain) -> Result<[Chain; 2], SurfError> {
    if a.closed != b.closed {
        return Err(SurfError::OpenAndClosed);
    }
    let (a, b) = if a.closed {
        match (0..a.curves.len()).find(|&j| sharp(a, j)) {
            Some(j) => {
                let a = from_joint(a, j);
                let b = started_near(b, a.start())?;
                (a, b)
            }
            None => {
                let b = started_near(b, a.start())?;
                (started_at(a, b.start())?, b)
            }
        }
    } else {
        (a.clone(), b.clone())
    };
    let samples = |c: &Chain| -> Result<Vec<DVec3>, SurfError> {
        let arc = ArcTable::new(&c.curves)?;
        let part = arc.length() / COMPARED as f64;
        Ok((0..=COMPARED).map(|k| arc.at(part * k as f64).0).collect())
    };
    let apart = |p: &[DVec3], q: &[DVec3]| -> f64 {
        p.iter().zip(q).map(|(p, q)| p.distance_squared(*q)).sum()
    };
    let turned = b.reversed();
    let own = samples(&a)?;
    let b = if apart(&own, &samples(&turned)?) < apart(&own, &samples(&b)?) {
        turned
    } else {
        b
    };
    Ok([a, b])
}

/// The places of `a` and `b`, which run the same way ([`matched`]): about
/// `cells` steps, an even number between two corners.
pub fn paired(a: &Chain, b: &Chain, cells: usize) -> Result<Pair, SurfError> {
    let arcs = [ArcTable::new(&a.curves)?, ArcTable::new(&b.curves)?];
    let inner = |chain: &Chain, arc: &ArcTable| -> Vec<f64> {
        let joints = arc.joints().into_iter().enumerate();
        joints
            .filter(|(k, _)| sharp(chain, k + 1))
            .map(|(_, s)| s / arc.length())
            .collect()
    };
    let own = [inner(a, &arcs[0]), inner(b, &arcs[1])];
    let shares: Vec<[f64; 2]> = match (own[0].len(), own[1].len()) {
        (n, m) if n == m => (own[0].iter().zip(&own[1]))
            .map(|(a, b)| [*a, *b])
            .collect(),
        (_, 0) => own[0].iter().map(|x| [*x; 2]).collect(),
        (0, _) => own[1].iter().map(|x| [*x; 2]).collect(),
        _ => return Err(SurfError::CornersApart),
    };
    let mut places = [vec![0.0], vec![0.0]];
    let mut breaks = Vec::new();
    let mut last = [0.0; 2];
    for next in shares.iter().copied().chain([[1.0; 2]]) {
        if last[0] > 0.0 {
            breaks.push(places[0].len() - 1);
        }
        let share = 0.5 * (next[0] - last[0] + next[1] - last[1]);
        let steps = 2 * ((0.5 * cells as f64 * share).round() as usize).max(1);
        for (side, own) in places.iter_mut().enumerate() {
            let long = arcs[side].length();
            own.extend((1..=steps).map(|k| {
                let t = k as f64 / steps as f64;
                long * (last[side] + (next[side] - last[side]) * t)
            }));
        }
        last = next;
    }
    let smooth = a.closed && shares.is_empty() && !sharp(a, 0) && !sharp(b, 0);
    let [first, second] = arcs;
    let [at, on] = places;
    Ok(Pair {
        sides: [
            Paced {
                arc: first,
                places: at,
            },
            Paced {
                arc: second,
                places: on,
            },
        ],
        breaks,
        smooth,
    })
}

/// The closed `boundary` as four open sides end to end, cut at its four
/// sharpest corners, the longest side halved while there are fewer.
pub fn sides_of(boundary: &Chain) -> Result<[Chain; 4], SurfError> {
    if !boundary.closed {
        return Err(SurfError::Open);
    }
    let four: Vec<Chain> = four_sides(boundary)?
        .into_iter()
        .map(|curves| Chain {
            curves,
            closed: false,
        })
        .collect();
    four.try_into().map_err(|_| SurfError::Degenerate)
}

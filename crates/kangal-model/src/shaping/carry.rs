// SPDX-License-Identifier: AGPL-3.0-or-later
//! Deform by pairs of curves (docs/design/ducts-and-edits.md §5): each start
//! curve goes onto its target, place by place at the same share of both
//! lengths.

use super::*;
use crate::law::Chain;
use glam::DVec3;
use kangal_kernel::brep::Solid;
use kangal_kernel::deform::{deformed_by, Carried, CarryPair};

/// Places by which a target is run the way, and begun where, its start curve
/// is least turned.
const PLACES: usize = 48;

/// A target run by the share of its length.
struct Target {
    curve: Chain,
    /// Where a closed one begins.
    shift: f64,
    back: bool,
}

fn at(c: &Chain, share: f64) -> DVec3 {
    c.at(c.length() * share).0
}

impl Target {
    fn at(&self, share: f64) -> DVec3 {
        let s = if self.back { 1.0 - share } else { share };
        if self.curve.closed() {
            at(&self.curve, (s + self.shift).rem_euclid(1.0))
        } else {
            at(&self.curve, s)
        }
    }

    /// What is left of the way between the curves without the common shift.
    fn strays(&self, from: &[DVec3]) -> f64 {
        let by: Vec<DVec3> = (from.iter().enumerate())
            .map(|(k, p)| self.at(k as f64 / PLACES as f64) - *p)
            .collect();
        let mean = by.iter().copied().sum::<DVec3>() / by.len() as f64;
        by.iter().map(|b| b.distance_squared(mean)).sum()
    }

    fn new(from: &Chain, curve: Chain) -> Target {
        let places: Vec<DVec3> = (0..PLACES)
            .map(|k| at(from, k as f64 / PLACES as f64))
            .collect();
        let mut made = Target {
            curve,
            shift: 0.0,
            back: false,
        };
        let shifts = if made.curve.closed() { PLACES } else { 1 };
        let mut best = (f64::INFINITY, 0.0, false);
        for back in [false, true] {
            for k in 0..shifts {
                (made.shift, made.back) = (k as f64 / PLACES as f64, back);
                let off = made.strays(&places);
                if off < best.0 {
                    best = (off, made.shift, back);
                }
            }
        }
        (made.shift, made.back) = (best.1, best.2);
        if shifts > 1 {
            // Between the places tried.
            let step = 1.0 / PLACES as f64;
            let (mut lo, mut hi) = (best.1 - step, best.1 + step);
            for _ in 0..50 {
                let third = (hi - lo) / 3.0;
                let mut off = |s: f64| {
                    made.shift = s;
                    made.strays(&places)
                };
                if off(lo + third) < off(hi - third) {
                    hi -= third;
                } else {
                    lo += third;
                }
            }
            made.shift = 0.5 * (lo + hi);
        }
        made
    }
}

/// `element` carried by the curves of `def`.
pub(super) fn carry(
    doc: &Document,
    built: &Build,
    def: &Deform,
    element: &Solid,
    body_of: BodyOf,
) -> Result<Solid, Failure> {
    if def.from.is_empty() || def.to.is_empty() {
        return Err("err_gsd_missing".into());
    }
    if def.from.len() != def.to.len() {
        return Err("err_deform_pairs_count".into());
    }
    let chain = |r: &Reference| Chain::gather(doc, built, body_of, r);
    let mut runs = Vec::with_capacity(def.from.len());
    for (from, to) in def.from.iter().zip(&def.to) {
        let (from, to) = (chain(from)?, chain(to)?);
        if from.closed() != to.closed() {
            return Err("err_gsd_ms_mixed".into());
        }
        let to = Target::new(&from, to);
        runs.push((from, to));
    }
    type Run<'a> = Box<dyn Fn(f64) -> DVec3 + 'a>;
    let ways: Vec<[Run; 2]> = (runs.iter())
        .map(|(from, to)| -> [Run; 2] {
            [Box::new(move |s| at(from, s)), Box::new(move |s| to.at(s))]
        })
        .collect();
    let pairs: Vec<CarryPair> = (ways.iter())
        .map(|[from, to]| CarryPair {
            from: from.as_ref(),
            to: to.as_ref(),
        })
        .collect();
    let reach = if def.fades { def.radius } else { 0.0 };
    if def.fades && !(reach > 0.0) {
        return Err("err_deform_value".into());
    }
    let map = Carried::new(&pairs, reach).map_err(super::deform::failed)?;
    deformed_by(element, &|p| map.point(p)).map_err(super::deform::failed)
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a chamfer is wider than its edge is bent (docs/design/chamfer.md):
//! there the line it leaves on a face runs back over itself, and the skin cut
//! along it is no face.

use super::general::{Chain, Ctx, GeneralError, Kind};

/// Places per edge at which the lines are looked at first.
const PLACES: usize = 48;
/// The span over which a line's way is told, a share of an edge.
const STEP: f64 = 1e-4;
/// A line may run back by this share of the edge's way: a loop so small is
/// far below the modelling tolerance.
const BACK: f64 = 1e-6;

/// Refuses a chamfer whose lines run back anywhere between the parameters
/// `range` of `chain`; `None`: all along it. (Beside a fillet no ball fits
/// there, which its sections find.)
pub(super) fn lines_run_on(
    ctx: &Ctx,
    chain: &Chain,
    range: Option<[f64; 2]>,
) -> Result<(), GeneralError> {
    if !matches!(ctx.kind(), Kind::Chamfer { .. }) {
        return Ok(());
    }
    let edges = chain.edges.len();
    let closed = chain.closed && range.is_none();
    let [mut lo, mut hi] = range.unwrap_or([0.0, edges as f64]);
    if !closed {
        (lo, hi) = (lo + STEP, hi - STEP);
    }
    // How far the slower line gets on for each unit the edge does.
    let pace = |s: f64| -> Option<f64> {
        let (a, b) = (ctx.section(s - STEP)?, ctx.section(s + STEP)?);
        let way = b.q - a.q;
        let on = |k: usize| (b.pts[k] - a.pts[k]).dot(way) / way.length_squared();
        Some(on(0).min(on(2)))
    };
    let n = PLACES * edges;
    let at = |i: f64| lo + (hi - lo) * i / n as f64;
    let paces: Vec<Option<f64>> = (0..=n).map(|i| pace(at(i as f64))).collect();
    let refused = || GeneralError::DoesNotFit(chain.faces());
    for i in 0..=n {
        let Some(here) = paces[i] else { continue };
        let before = i.checked_sub(1).and_then(|k| paces[k]);
        let after = paces.get(i + 1).copied().flatten();
        if [before, after].iter().flatten().any(|&p| p < here) {
            continue;
        }
        // The slowest place about a dip lies between its two neighbours.
        let (mut a, mut b) = (at(i as f64 - 1.0), at(i as f64 + 1.0));
        if !closed {
            (a, b) = (a.max(lo), b.min(hi));
        }
        let mut least = here;
        for _ in 0..40 {
            if least < -BACK || b - a < STEP {
                break;
            }
            let (c, d) = (a + (b - a) / 3.0, b - (b - a) / 3.0);
            let (Some(p), Some(q)) = (pace(c), pace(d)) else {
                break;
            };
            least = least.min(p).min(q);
            if p < q {
                b = d;
            } else {
                a = c;
            }
        }
        if least < -BACK {
            return Err(refused());
        }
    }
    Ok(())
}

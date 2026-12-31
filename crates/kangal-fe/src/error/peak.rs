// SPDX-License-Identifier: AGPL-3.0-or-later
//! Is a peak real? The value at one place on meshes made finer only there:
//! it settles, it still changes, or it has no limit.
//!
//! A value that rises by even or growing steps is not accepted as settled
//! however small the steps are (Sinclair and others, 2018,
//! doi 10.1115/1.4041766). Only a sharp corner or the border of a support
//! can make a stress endless: where there is none, the same steps say that
//! the mesh is still too coarse.
//!
//! Design: `docs/design/error-estimate.md`.

use super::trend::{extrapolate, triple, Watched, NO_LIMIT_ORDER};

/// What the value at a place does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Peak {
    /// It is real: about `value`, give or take `band`.
    Settled { value: f64, band: f64 },
    /// It changes with the mesh, and a finer one may settle it.
    Changing,
    /// It grows for ever: no mesh gives a value.
    Endless,
    /// The meshes are too alike to tell, or there are fewer than three.
    Unknown,
}

/// The last step may change a settled value by this part of it.
const SETTLED: f64 = 0.03;
/// Steps below this part of the value are rounding and the luck of the mesh.
const LEAST: f64 = 0.005;

/// Judges the element sizes and values of `steps`, coarse to fine;
/// `endless`: something at the place can make the stress endless.
pub fn judge_peak(steps: &[[f64; 2]], endless: bool) -> Peak {
    let watched = |&[size, value]: &[f64; 2]| {
        let place = None;
        let size = Some(size);
        (1, Watched { value, place, size })
    };
    let all: Vec<(usize, Watched)> = steps.iter().map(watched).collect();
    let good = |s: &[f64; 2]| s[0] > 0.0 && s.iter().all(|v| v.is_finite());
    let Some(three) = triple(&all).filter(|_| steps.iter().all(good)) else {
        return Peak::Unknown;
    };
    let [first, middle, last] = three.v.map(f64::abs);
    let step = (last - middle).abs();
    let rises = first < middle && middle < last && step > LEAST * last;
    // Two values that turn back have no order.
    if rises && three.order().is_some_and(|p| p < NO_LIMIT_ORDER) {
        return if endless {
            Peak::Endless
        } else {
            Peak::Changing
        };
    }
    if step > SETTLED * last {
        return Peak::Changing;
    }
    let own = Peak::Settled {
        value: three.v[2],
        band: 3.0 * step,
    };
    extrapolate(&all).map_or(own, |e| Peak::Settled {
        value: e.value,
        band: e.uncertainty,
    })
}

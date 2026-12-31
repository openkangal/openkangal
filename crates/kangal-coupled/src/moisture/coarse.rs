// SPDX-License-Identifier: AGPL-3.0-or-later
//! Are the elements small enough for how deep the moisture has come?
//!
//! What a corner of the mesh on a wet face stands for is full from the first
//! moment on, whatever its size. While the moisture is only in a thin layer,
//! large elements therefore take up far too much.

use super::{MoistureModel, Soaked};

/// From this part on a body takes up about 5 % too much or more. Worked out for
/// a plate that is wet on both faces after `D t = L²/40`, with 4, 6, 8 and 10
/// layers of elements: a part of 0.60, 0.44, 0.34 and 0.27, and 17, 7, 4 and 2.5 %
/// too much.
const PART: f64 = 0.35;

/// For each body, the part of all it has taken up or given off by the end that
/// its wet faces had at once; `None` where the elements are small enough for it.
pub fn coarse(model: &MoistureModel, all: &[Soaked]) -> Vec<Option<f64>> {
    let mesh = &model.mesh;
    let moved = |s: Option<&Soaked>| {
        let mut out = vec![0.0; model.bodies.len()];
        let Some(s) = s else {
            return out;
        };
        for (t, on) in mesh.tets.iter().enumerate() {
            let b = mesh.body[t] as usize;
            let away = on[..4].iter().map(|n| s.full[*n as usize] - model.start);
            let mean = 0.25 * away.map(f64::abs).sum::<f64>();
            out[b] += model.bodies[b].most * mesh.element(t).volume * mean;
        }
        out
    };
    let (at_once, by_the_end) = (moved(all.first()), moved(all.last()));
    let part = |(a, b): (&f64, &f64)| (*b > 0.0).then(|| a / b).filter(|p| *p > PART);
    at_once.iter().zip(&by_the_end).map(part).collect()
}

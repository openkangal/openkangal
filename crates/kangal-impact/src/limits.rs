// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which elements break. Design: `docs/design/impact.md`, "Failure".

use crate::bodies::{Bodies, State};
use crate::inner::CRUSHED;
use crate::{Body, Failure, ImpactError, Study};
use kangal_fe::nonlinear::{point::PointFault, Law};

/// What the look for broken elements found.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Broken {
    pub count: usize,
    /// The elastic energy they had, without what is counted at nodes.
    pub energy: f64,
    /// An element of a body that cannot break is crushed: body and element.
    pub crushed: Option<[usize; 2]>,
    /// An element strained beyond the end of the curve of its body: body and element,
    /// its plastic strain and that of the end.
    pub beyond: Option<([usize; 2], [f64; 2])>,
    /// An element whose law gave no answer: body and element.
    pub silent: Option<([usize; 2], PointFault)>,
}

/// The plastic strain at which a body leaves a curve that says nothing of what
/// follows. One that breaks by its strain keeps the last stress until then: a
/// curve from a tensile test ends at the largest force, always before the break.
fn curve_end(body: &Body) -> Option<f64> {
    match &body.law {
        Law::Plastic { hardening, .. } if body.failure.plastic_strain.is_none() => {
            hardening.last_strain()
        }
        _ => None,
    }
}

pub(crate) fn check(study: &Study) -> Result<(), ImpactError> {
    let positive = |v: Option<f64>| v.is_none_or(|v| v > 0.0 && v.is_finite());
    let sound = |f: &Failure| positive(f.plastic_strain) && positive(f.pull) && positive(f.step);
    if study.bodies.iter().all(|b| sound(&b.failure)) {
        Ok(())
    } else {
        Err(ImpactError::Input("a limit of failure must be above zero"))
    }
}

/// The number of its own by which the law of a body says that a point lets go.
fn verdict(body: &Body) -> Option<usize> {
    match &body.law {
        Law::Own(own) => own.about().lets_go,
        _ => None,
    }
}

/// Takes out the elements past the limits of their body, or let go by its law.
pub(crate) fn take_out(study: &Study, bodies: &Bodies, state: &mut State) -> Broken {
    let mut out = Broken::default();
    let all = study
        .bodies
        .iter()
        .zip(&bodies.solids)
        .zip(&mut state.cells);
    for (b, ((body, solid), cells)) in all.enumerate() {
        let limit = body.failure;
        let verdict = verdict(body);
        let breaks = limit != Failure::default() || verdict.is_some();
        let end = curve_end(body);
        for (e, cell) in cells.iter_mut().enumerate().filter(|c| c.1.whole) {
            let crushed = cell.ratio <= CRUSHED;
            if let Some(fault) = cell.answered.fault {
                out.silent.get_or_insert(([b, e], fault));
            }
            if let Some(last) = end {
                let strain = solid.flowed(e, cell)[0];
                if strain > last * (1.0 + 1e-9) {
                    out.beyond.get_or_insert(([b, e], [strain, last]));
                }
            }
            if !breaks {
                if crushed {
                    out.crushed.get_or_insert([b, e]);
                }
                continue;
            }
            let torn = limit.pull.is_some_and(|l| cell.answered.pull >= l);
            let strained = (limit.plastic_strain).is_some_and(|l| solid.flowed(e, cell)[0] >= l);
            // The rounding of a mean of ones.
            let let_go = verdict.is_some_and(|k| solid.number(e, cell, k) >= 1.0 - 1e-9);
            if !(crushed || torn || strained || let_go) {
                continue;
            }
            cell.whole = false;
            out.count += 1;
            out.energy += cell.elastic;
        }
    }
    out
}

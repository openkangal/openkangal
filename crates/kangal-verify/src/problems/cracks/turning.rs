// SPDX-License-Identifier: AGPL-3.0-or-later
//! The leaning crack of `plates.rs` grows and turns square to the pull. Both
//! ends go on by half of its first half length, twice, each time where the
//! stress around them pulls most (F. Erdogan and G. C. Sih 1963).
//!
//! The answer is that of an endless plate, computed apart from this program
//! with dislocations along the kinked line; its first step meets the closed
//! form of the leaning crack to 12 digits, and pieces of 1/20, 1/40 and 1/80
//! of the half length give K1 = 234.93, 235.27 and 235.51. The width of the
//! plate adds about 2 % at the end, which the accepted error of K holds.

use super::plates::{leaning, leaning_crack, slanted_inputs, SHORT, WIDE};
use super::{run, UNIT};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_analysis::structure::crack::CrackResult;
use kangal_crack::front::FrontPoint;
use kangal_crack::growth::{follow, Growing, Law, Steps};
use kangal_crack::Contour;

const STEP: f64 = 0.5 * SHORT;

pub(super) fn problem() -> Problem {
    let mut inputs = slanted_inputs();
    inputs.push(Input::new("growth of each end, twice", STEP, "mm"));
    Problem {
        id: "turning-crack",
        title: "Leaning crack that turns as it grows",
        physics: Physics::Fracture,
        about: "The wide plate with a crack at 45 degrees to the pull; the crack grows in two steps, each with a new mesh, and leaves its plane.",
        source: Source::ClosedForm("an endless plate, by dislocations along the crack"),
        inputs,
        checks: vec![
            Check::theory("K1 at the end", UNIT, 235.51, 0.06),
            Check::theory("end across the pull", "mm", 1.699_72, 0.01),
            Check::theory("end along the pull", "mm", 0.587_84, 0.05),
        ],
        status: Status::Solved(Method {
            // The rings lie beside the last step up to 0.15.
            sizes: &[0.15, 0.12],
            judged_from: 0,
            solve: turned,
        }),
    }
}

fn turned(size: f64) -> Result<Run, VerifyError> {
    let steps = Steps {
        most: 3,
        far: STEP,
        turns: true,
    };
    let mut last: Option<CrackResult> = None;
    follow::<VerifyError>(
        leaning_crack()?,
        // Both ends are pulled alike, so the law only has to let them grow.
        &Growing::steady(Law::paris(1e-12, 3.0), 0.0),
        steps,
        crate::engine::POISSON,
        &|_| true,
        &mut |contour: &Contour| {
            let r = leaning(contour.clone(), size)?;
            let points = r.front.iter().flat_map(|l| l.points.clone()).collect();
            last = Some(r);
            Ok(points)
        },
    )?;
    let r = last.ok_or(VerifyError::NothingToMeasure("the front of the crack"))?;
    let ahead = |p: &&FrontPoint| p.place.x > WIDE;
    let end: Vec<&FrontPoint> = r
        .front
        .iter()
        .flat_map(|l| &l.points)
        .filter(ahead)
        .collect();
    let mean = |of: &dyn Fn(&FrontPoint) -> f64| {
        end.iter().map(|p| of(p)).sum::<f64>() / end.len().max(1) as f64
    };
    let values = vec![
        mean(&|p| p.k[0]),
        mean(&|p| p.place.x - WIDE),
        mean(&|p| p.place.y - WIDE),
    ];
    Ok(run(&r, values))
}

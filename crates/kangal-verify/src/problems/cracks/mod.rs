// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cracks in a mesh (docs/design/cracks.md, "Checked against"): K along the
//! front against closed forms. The size of a problem is that of the elements
//! at the front; the part itself keeps its mesh. The accepted errors were set
//! before the program computed anything: 2 to 3 % where the formula is exact or
//! better than 1 %, 5 % where it says itself that it is within that.

mod compact_specimen;
mod plates;
mod round;
mod surface;
mod turning;

use crate::Problem;
use kangal_analysis::structure::crack::CrackResult;
use kangal_crack::front::FrontPoint;

/// MPa.
const TENSION: f64 = 100.0;
/// The unit of K.
const UNIT: &str = "MPa·√mm";

pub fn problems() -> Vec<Problem> {
    vec![
        plates::centre(),
        plates::edge(),
        plates::slanted(),
        turning::problem(),
        compact_specimen::problem(),
        round::flat(),
        round::pressed(),
        round::leaning(),
        round::growing(),
        surface::problem(),
    ]
}

/// The mean of `of` over the places of the front weighed by the length they
/// stand for.
fn mean(r: &CrackResult, of: impl Fn(&FrontPoint) -> f64) -> f64 {
    let (mut sum, mut long) = (0.0, 0.0);
    for line in &r.front {
        for pair in line.points.windows(2) {
            let way = pair[1].way - pair[0].way;
            sum += 0.5 * way * (of(&pair[0]) + of(&pair[1]));
            long += way;
        }
    }
    sum / long
}

fn largest(r: &CrackResult, of: impl Fn(&FrontPoint) -> f64) -> f64 {
    let all = r.front.iter().flat_map(|l| &l.points);
    all.map(of).fold(0.0, f64::max)
}

fn run(r: &CrackResult, values: Vec<f64>) -> crate::Run {
    crate::Run {
        elements: r.result.field.elements,
        nodes: r.result.field.nodes.len(),
        values,
    }
}

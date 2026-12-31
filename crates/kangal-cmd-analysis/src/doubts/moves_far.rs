// SPDX-License-Identifier: AGPL-3.0-or-later
//! Walls so wide for their thickness that they often move further than half of it:
//! then the way the part is computed has to follow that, and to say so only after
//! an hour of computing is late.

use super::{Doubt, Mend, Weight, Words};
use crate::analysis::{bends_far, Analysis, Study, Values, THIN};
use crate::analysis_bodies::{is_structure, taking};
use crate::analysis_source::Source;
use crate::build::Shape;
use crate::i18n::tr;
use crate::units::Quantity as Q;

/// So many times as wide as thick. A square plate of this width, clamped all round,
/// moves half its thickness under 0.25 bar in aluminium and 0.7 bar in steel
/// (0.0138 p b^4 / (E t^3)).
const WIDE: f64 = 100.0;

/// Of a sheet with a volume, mm: its volume over half its skin.
fn thickness(solid: &Shape) -> f64 {
    match solid.mesh.area() {
        a if a > 0.0 => 2.0 * solid.mesh.volume().abs() / a,
        _ => f64::INFINITY,
    }
}

/// The second longest side of the box around it, mm.
fn width(solid: &Shape) -> f64 {
    let Some((low, high)) = solid.mesh.bounds() else {
        return 0.0;
    };
    let mut sides = (high - low).to_array();
    sides.sort_by(f64::total_cmp);
    sides[1]
}

/// Did the last computation of `study` find that it moves less than half `thick`?
fn stayed(study: &Study, thick: f64) -> bool {
    let Some(Values::Form(v)) = study.solution.as_ref().map(|s| &s.values) else {
        return false;
    };
    let moved = v
        .numbers
        .get("max_displacement")
        .and_then(|all| all.first());
    moved.is_some_and(|m| *m <= 0.5 * thick)
}

/// Decision: only looked at, not likely wrong: whether it moves so far hangs on the
/// loads and the plies, which nobody works out by hand for a curved part.
pub(super) fn doubts(a: &Analysis, study: &Study, source: &Source, words: Words) -> Vec<Doubt> {
    let form = study.kind.form().filter(|f| f.of.id == THIN.id);
    let asks =
        form.is_some_and(|f| f.settings.chosen("seeks") == "stresses" && !bends_far(&f.settings));
    if !asks || study.acting_loads().next().is_none() {
        return Vec::new();
    }
    let solids: Vec<&Shape> = match is_structure(a) {
        true => taking(a, source).into_iter().map(|t| t.solid).collect(),
        false => source.solid(a.mesh_of(study).body).into_iter().collect(),
    };
    let widest = solids
        .into_iter()
        .map(|s| (s, thickness(s)))
        .filter(|(s, thick)| width(s) > WIDE * thick && !stayed(study, *thick))
        .max_by(|x, y| (width(x.0) / x.1).total_cmp(&(width(y.0) / y.1)));
    let told = widest.map(|(solid, thick)| Doubt {
        id: "moves_far",
        weight: Weight::Look,
        text: tr(words.lang, "doubt_far")
            .replacen("{}", &source.name(solid.feature), 1)
            .replacen("{}", &words.f.result(Q::Length, thick), 1)
            .replacen("{}", &words.f.result(Q::Length, 0.5 * thick), 1),
        mend: Some(Mend::Item(study.id)),
    });
    told.into_iter().collect()
}

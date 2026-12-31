// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the results of all studies of cracks say in the same way.

use crate::analysis::{Analysis, FormValues, Item, ItemId, Load, Weight, LOADED, SOLUTION};
use kangal_crack::Stress;

/// `most` of the entries of `all` at even distances, the last one always.
pub(super) fn spread<T>(all: &[T], most: usize) -> impl Iterator<Item = &T> {
    let count = all.len().min(most);
    let last = all.len().saturating_sub(1);
    (0..count).map(move |i| {
        &all[if count > 1 {
            i * last / (count - 1)
        } else {
            last
        }]
    })
}

/// Said of a crack at a place without any stress.
pub(super) const NOTHING_PULLS: &str =
    "Nothing is judged: the stress at the crack is 0, so nothing pulls at it and nothing presses \
     it shut.";

/// Is there no stress at all in the wall?
pub(super) fn is_nothing(stress: &Stress) -> bool {
    match stress {
        Stress::Split(s) => s.membrane == 0.0 && s.bending == 0.0,
        Stress::Course(all) => all.iter().all(|p| p[1] == 0.0),
    }
}

/// 1234 or 1.234e6.
pub(super) fn cycles(n: f64) -> String {
    match n < 1e5 {
        true => format!("{n:.0}"),
        false => format!("{n:.3e}"),
    }
}

/// Says in `text` how `life` stands to the cycles that are wanted (0: none
/// are), and how much that weighs.
pub(super) fn wanted(text: &mut String, life: f64, wanted: f64) -> Weight {
    if wanted <= 0.0 {
        return Weight::Note;
    }
    if life < wanted {
        *text += &format!(", less than the {} wanted", cycles(wanted));
        return Weight::Critical;
    }
    *text += &format!(", {:.1} times those wanted", life / wanted);
    Weight::Good
}

/// A sentence made of a phrase of the engine.
pub(super) fn sentence(phrase: &str) -> String {
    let (first, rest) = phrase.split_at(1);
    format!("{}{rest}.", first.to_uppercase())
}

/// The loads that press on faces of study `id` and of the cases it is added
/// up from, with the largest pressure of each, MPa, where it is one number.
fn presses(a: &Analysis, id: ItemId) -> Vec<(&str, Option<f64>)> {
    let mut out = Vec::new();
    let (mut open, mut seen) = (vec![id], Vec::new());
    while let Some(id) = open.pop() {
        let Some(study) = a.study(id).filter(|_| !seen.contains(&id)) else {
            continue;
        };
        seen.push(id);
        out.extend(study.loads.iter().filter_map(pressure));
        let adds = study.inputs.iter().filter(|i| i.what == SOLUTION);
        open.extend(adds.map(|i| i.from));
    }
    out
}

fn pressure(l: &Item<Load>) -> Option<(&str, Option<f64>)> {
    match l.what {
        Load::Pressure(_) if l.varies.is_some() => Some((l.name.as_str(), None)),
        Load::Pressure(p) if p > 0.0 => Some((l.name.as_str(), Some(p))),
        Load::Liquid { .. } => Some((l.name.as_str(), None)),
        _ => None,
    }
}

/// Says that a pressure may stand on the faces of the crack too, which is
/// not counted unless it is asked for, when the case that goes into `study` has one. One
/// that is `apart` from it is reached by none: inside the wall, or under a
/// stress that is typed.
pub(super) fn under_pressure(
    out: FormValues,
    a: &Analysis,
    study: &crate::analysis::Study,
    apart: bool,
) -> FormValues {
    let from = study.input(SOLUTION).or_else(|| study.input(LOADED));
    let all = from.map_or_else(Vec::new, |i| presses(a, i.from));
    if apart || all.is_empty() {
        return out;
    }
    let names: Vec<&str> = all.iter().map(|p| p.0).collect();
    let most = all
        .iter()
        .filter_map(|p| p.1)
        .fold(0.0, kangal_field::larger);
    let about = match most > 0.0 {
        true => format!(" as an even pull of {most:.3} MPa more across the wall would"),
        false => String::new(),
    };
    out.say(
        Weight::Warning,
        format!(
            "{} is not counted on the faces of the crack: where the gas or liquid reaches into \
             it, it presses them apart{about}, and the crack is worse than told here. Let it enter \
             in the settings of this case.",
            names.join(", ")
        ),
    )
}

/// Says what stands in the crack, MPa.
pub(super) fn opened(out: FormValues, pressure: f64, comes_and_goes: bool) -> FormValues {
    let with = match comes_and_goes {
        true => " It comes and goes with the loads.",
        false => "",
    };
    out.say(
        Weight::Note,
        format!("A pressure of {pressure:.3} MPa on both faces of the crack is counted.{with}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Filled, Input, StudyKind, CRACK_CASE};

    /// A static case with these loads, and a crack in what comes of it.
    fn said(loads: &[Load], inside: bool) -> Vec<String> {
        let mut a = Analysis::with_static_case();
        let (first, mesh) = (a.studies[0].id, a.studies[0].mesh);
        for what in loads {
            let (id, name) = a.name_new(what.base());
            a.study_mut(first).unwrap().loads.push(Item {
                id,
                name,
                supports: Vec::new(),
                groups: Vec::new(),
                what: *what,
                over_time: Vec::new(),
                rows: Vec::new(),
                varies: None,
            });
        }
        let kind = StudyKind::Form(Filled::usual(&CRACK_CASE));
        let crack = a.add_study(kind, mesh, None);
        a.study_mut(crack).unwrap().inputs = vec![Input::new(first, LOADED)];
        let study = a.study(crack).unwrap();
        let out = under_pressure(FormValues::of(&CRACK_CASE), &a, study, inside);
        out.said.iter().map(|s| s.text.clone()).collect()
    }

    #[test]
    fn a_pressure_that_can_reach_into_the_crack_is_said() {
        let force = Load::DistributedForce([0.0, 0.0, -10.0]);
        let pressed = said(&[force, Load::Pressure(8.0)], false);
        assert_eq!(pressed.len(), 1);
        assert!(pressed[0].contains("8.000 MPa"), "{pressed:?}");
        assert!(said(&[force], false).is_empty());
        assert!(said(&[Load::Pressure(8.0)], true).is_empty());
    }
}

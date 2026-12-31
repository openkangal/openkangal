// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is wrong or doubtful in a study before it is computed
//! (docs/design/told-before.md, "Doubts"): rules of one form, asked without a
//! mesh. The same list stands in Compute, in the report and in the state that
//! agents read.
//!
//! * `of_state.rs`: what the state of the document says of itself.
//! * `forms/told_first.rs`: what shells and beams refuse.
//! * `by_hand.rs`: loads and restraints against each other, by hand.
//! * `moves_far.rs`: wide thin walls that a linear study may not follow.
//! * `of_mesh.rs`: what the mesh cannot follow (`mesh_doubts.rs`).
//! * `as_thin.rs`: a Thin Part or Thin Part Blow study in the place of one of a sheet.
//! * `shape.rs`: element sizes against walls and short edges.

mod as_thin;
mod by_hand;
mod moves_far;
mod of_mesh;
mod of_state;
mod shape;

pub(crate) use shape::Shapes;

use crate::analysis::{item, Analysis, ItemId, Study};
use crate::analysis_source::Sources;
use crate::analysis_state::{missing, stamp};
use crate::command::{Cx, SelItem};
use crate::forms::told_first;
use crate::i18n::Lang;
use crate::units::NumberFormat;
use kangal_kernel::interrupt;

/// The language and the units a doubt is told in.
#[derive(Clone, Copy)]
pub(crate) struct Words<'a> {
    pub lang: Lang,
    pub f: &'a NumberFormat,
}

/// How much a doubt weighs; the heavier ones come first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Weight {
    /// It cannot be computed like this.
    Stops,
    /// It computes, but hardly what was meant.
    LikelyWrong,
    /// To be looked at.
    Look,
}

/// The dialog that mends it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Mend {
    /// The one of this item of the analysis.
    Item(ItemId),
    Command(&'static str),
    /// A Thin Part study is made with what holds and loads this one.
    AsThin(ItemId),
    /// A Thin Part Blow study is made of this drop or impact.
    AsThinBlow(ItemId),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Doubt {
    /// The rule it comes from.
    pub id: &'static str,
    pub weight: Weight,
    pub text: String,
    pub mend: Option<Mend>,
}

impl Mend {
    pub(crate) fn is_as_thin(&self) -> bool {
        matches!(self, Mend::AsThin(_) | Mend::AsThinBlow(_))
    }

    /// Has the dialog opened when the command at work is over.
    pub(crate) fn follow(self, cx: &mut Cx) -> Result<(), &'static str> {
        cx.follow_up = Some(match self {
            Mend::AsThin(study) => {
                as_thin::make(cx, study)?;
                "ana_compute"
            }
            Mend::AsThinBlow(study) => {
                as_thin::make_blow(cx, study)?;
                "ana_compute"
            }
            Mend::Command(id) => id,
            Mend::Item(id) => {
                cx.selection = vec![SelItem::Feature(item(id))];
                "ana_edit"
            }
        });
        Ok(())
    }
}

/// All doubts about `study`, the heaviest first. `waits`: what is missing is
/// computed before it in the same run.
pub(crate) fn of(
    a: &Analysis,
    study: &Study,
    sources: &Sources,
    words: Words,
    shapes: &mut Shapes,
    waits: bool,
) -> Vec<Doubt> {
    let mut out = Vec::new();
    if !waits {
        let lacks = missing(a, study, sources);
        out.extend(lacks.iter().map(|m| of_state::lacks(a, study, m, words)));
    }
    let complete = out.is_empty();
    if let Some(source) = &sources.source {
        out.extend(of_state::warned(a, study, Some(source), words));
        // Of a study that lacks something they would say what it lacks.
        if complete {
            let now = stamp(a, study, source);
            let known = shapes.asked.iter().find(|k| k.0 == now);
            let asked = match known.map(|k| k.1.clone()) {
                None if shapes.only_known => None,
                None => {
                    let mut new: Vec<Doubt> = (told_first::refused(a, study, source, words.lang))
                        .into_iter()
                        .map(|r| Doubt {
                            id: "refused",
                            weight: Weight::Stops,
                            text: r.why,
                            mend: r.item.map(Mend::Item),
                        })
                        .collect();
                    new.extend(by_hand::doubts(a, study, source, words));
                    new.extend(moves_far::doubts(a, study, source, words));
                    let (of_mesh, sheets) = of_mesh::doubts(a, study, source, words);
                    new.extend(of_mesh);
                    new.extend(shape::doubts(a, study, source, words, shapes, &sheets));
                    // One cut short says nothing.
                    let whole = !interrupt::stopped();
                    whole.then(|| {
                        shapes.asked.push((now, new.clone()));
                        new
                    })
                }
                known => known,
            };
            shapes.open |= asked.is_none();
            out.extend(asked.into_iter().flatten());
        }
    } else {
        out.extend(of_state::warned(a, study, None, words));
    }
    out.sort_by_key(|d| d.weight);
    out
}

pub const TEXTS: &[(&str, &str, &str)] = &[
    ("f_ana_mend", "Open Its Window", ""),
    ("f_ana_bond_all", "Bond What Only Touches", ""),
    (
        "doubt_cancel",
        "The forces add up to nothing: the part is pulled from both sides, and its restraints carry nothing",
        "",
    ),
    (
        "doubt_tiny",
        "{} is less than a millionth of the largest load of its kind: is its unit right?",
        "",
    ),
    (
        "doubt_yields",
        "By hand, the force over the smallest section between load and restraint gives at least {}, and the material yields at {}: this study knows no yielding",
        "",
    ),
    (
        "doubt_far",
        "{} is wide for walls of {}: if it moves further than about {}, switch on Bends Far in the study, which follows that",
        "",
    ),
    (
        "doubt_thin",
        "The thinnest wall of {} is {}, and the elements are {}: bending needs two parabolic or three linear ones across it",
        "",
    ),
    (
        "doubt_short",
        "{} has edges shorter than a fifth of the elements, the shortest {}: {}. They make many small elements, or are left out",
        "",
    ),
];

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a study stands, on its way from the worker: what it works on and the
//! steps inside it, in the one text a stage of a job has.

use crate::i18n::Lang;
use crate::progress::{Part, PartKind, Status};
use kangal_analysis::told_stages::MESH_STAGES;
use kangal_core::progress_words;

/// Between the words and the numbers after them.
const THEN: char = '\u{1f}';

pub(super) fn packed(status: &Status) -> String {
    let Some(p) = status.part else {
        return status.feature.clone();
    };
    let kind = match p.kind {
        PartKind::Steps => "steps".to_owned(),
        PartKind::Percent => "percent".to_owned(),
        PartKind::Stage { name, tried } => format!("{name} {tried}"),
        PartKind::Round { left, aim } => format!("round {left:e} {aim:e}"),
    };
    format!("{}{THEN}{} {} {kind}", status.feature, p.at, p.of)
}

/// What [`packed`] made; what is not understood is left out.
pub(super) fn unpacked(text: &str) -> (&str, Option<Part>) {
    match text.split_once(THEN) {
        Some((feature, part)) => (feature, part_of(part)),
        None => (text, None),
    }
}

fn part_of(text: &str) -> Option<Part> {
    let mut words = text.split(' ');
    let at = words.next()?.parse::<usize>().ok()?.max(1);
    let of = words.next()?.parse().ok()?;
    let kind = match words.next()? {
        "steps" => PartKind::Steps,
        "percent" => PartKind::Percent,
        "round" => PartKind::Round {
            left: words.next()?.parse().ok()?,
            aim: words.next()?.parse().ok()?,
        },
        name => PartKind::Stage {
            name: MESH_STAGES.into_iter().find(|s| *s == name)?,
            tried: words.next()?.parse().ok()?,
        },
    };
    Some(Part { kind, at, of })
}

/// The same in words, for the list of the studies that run.
pub(super) fn in_words(lang: Lang, text: &str) -> String {
    let (feature, part) = unpacked(text);
    format!("{feature}{}", progress_words::inside(lang, part))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_worker_tells_comes_over_whole() {
        let name = MESH_STAGES[2];
        for kind in [
            PartKind::Steps,
            PartKind::Percent,
            PartKind::Stage { name, tried: 3 },
            PartKind::Round {
                left: 0.0312,
                aim: 1e-4,
            },
        ] {
            let part = Some(Part { kind, at: 2, of: 5 });
            let status = Status {
                feature: "Static.1: Meshing".into(),
                part,
                ..Status::default()
            };
            assert_eq!(unpacked(&packed(&status)), (&*status.feature, part));
        }
        assert_eq!(unpacked("Solving"), ("Solving", None));
        assert_eq!(unpacked("Solving\u{1f}2 of"), ("Solving", None));
    }
}

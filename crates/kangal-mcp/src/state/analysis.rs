// SPDX-License-Identifier: AGPL-3.0-or-later
//! An analysis document: its tree as the window shows it, with the state of
//! each case in words and the ids a click takes.

use super::*;
use kangal_core::study_map::Step;
use kangal_core::RowMark;

/// The name of a step in replies.
pub fn step_key(step: Step) -> &'static str {
    step.key().trim_start_matches("map_")
}

/// The studies with open inputs, and which these are.
pub(super) fn open_inputs(s: &Session) -> Vec<(String, Vec<&'static str>)> {
    let studies = s.cx.doc.analysis().into_iter().flat_map(|a| &a.studies);
    let of = |study: &kangal_core::analysis::Study| {
        let open = s.open_inputs(study.id).into_iter().map(step_key);
        (study.name.clone(), open.collect::<Vec<_>>())
    };
    studies
        .map(of)
        .filter(|(_, open)| !open.is_empty())
        .collect()
}

fn mark_name(mark: RowMark) -> Option<&'static str> {
    match mark {
        RowMark::None => None,
        RowMark::Incomplete => Some("incomplete"),
        RowMark::OutOfDate => Some("out_of_date"),
        RowMark::Failed => Some("failed"),
        RowMark::Off => Some("off"),
    }
}

/// The items of the analysis tree for the change summary: the text of each
/// row that stands for one, and its mark and note.
pub(super) fn rows(s: &Session) -> Vec<(String, String)> {
    if !s.is_analysis() {
        return Vec::new();
    }
    let rows = s.analysis_tree().into_iter().filter(|r| r.item.is_some());
    rows.map(|r| {
        let mark = mark_name(r.mark).map(str::to_owned);
        let said: Vec<String> = mark
            .into_iter()
            .chain(r.note.map(|n| n.to_string()))
            .collect();
        let about = match said.is_empty() {
            true => "complete".to_owned(),
            false => said.join(": "),
        };
        (r.text, about)
    })
    .collect()
}

/// The rows of the analysis tree; `None` in another document.
pub(super) fn analysis_json(s: &Session) -> Option<Value> {
    if !s.is_analysis() {
        return None;
    }
    let row = |r: kangal_core::AnalysisRow| {
        let mut out = json!({"depth": r.depth, "text": r.text});
        if let Some(item) = r.item {
            out["id"] = json!(item.0);
        }
        let mark = mark_name(r.mark);
        if let Some(mark) = mark {
            out["mark"] = json!(mark);
        }
        if r.current {
            out["current"] = json!(true);
        }
        if let Some(note) = r.note {
            out["note"] = json!(note);
        }
        out
    };
    let rows: Vec<Value> = s.analysis_tree().into_iter().map(row).collect();
    Some(json!({"tree": rows}))
}

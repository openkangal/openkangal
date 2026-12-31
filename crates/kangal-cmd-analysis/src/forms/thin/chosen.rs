// SPDX-License-Identifier: AGPL-3.0-or-later
//! The walls of a body that the user has chosen (docs/design/thin-part-case.md,
//! "Walls by choice"), from the items Chosen Wall of the study.

use crate::analysis::{Item, Load, Settings, CHOSEN_WALL};
use crate::analysis_case::faces;
use crate::analysis_standing::refuse_edges;
use crate::engines::{BodyOf, Job};
use glam::DVec3;
use kangal_analysis::thin::{Chosen, Lies, Thickness};
use kangal_analysis::AnalysisError;

/// The items that stand on `body`, with its faces.
fn on_body<'a>(
    job: &'a Job,
    body: &BodyOf,
) -> Result<Vec<(&'a Item<Load>, Settings, Vec<usize>)>, AnalysisError> {
    let mut out = Vec::new();
    for item in &job.study.loads {
        let Load::Form(form) = &item.what else {
            continue;
        };
        if form.of.id != CHOSEN_WALL.id {
            continue;
        }
        let supports = job.a.with_groups(&item.supports, &item.groups);
        refuse_edges(item, &supports)?;
        let own: Vec<_> = (supports.into_iter())
            .filter(|s| s.shown() == body.solid.feature)
            .collect();
        let faces = faces(body.solid, &own);
        if !faces.is_empty() {
            out.push((item, form.settings, faces));
        }
    }
    Ok(out)
}

fn told(item: &Item<Load>, s: &Settings, faces: Vec<usize>) -> Result<Chosen, AnalysisError> {
    let thickness = match s.chosen("thickness") {
        "everywhere" => Thickness::Everywhere,
        "typed" => Thickness::Typed(s.get("thick")),
        "table" => {
            if item.rows.is_empty() {
                return Err(AnalysisError::Condition(format!(
                    "{} has no table of thicknesses yet",
                    item.name
                )));
            }
            let along = match s.chosen("along") {
                "y" => DVec3::Y,
                "z" => DVec3::Z,
                _ => DVec3::X,
            };
            Thickness::Along(along, item.rows.iter().map(|r| [r[0], r[1]]).collect())
        }
        _ => Thickness::Found,
    };
    let lies = match s.chosen("lies") {
        "under" => Lies::Under,
        "off" => Lies::Off(s.get("off")),
        _ => Lies::Middle,
    };
    Ok(Chosen {
        faces,
        thickness,
        lies,
    })
}

/// The walls chosen on `body`.
pub(super) fn chosen(job: &Job, body: &BodyOf) -> Result<Vec<Chosen>, AnalysisError> {
    let own = on_body(job, body)?;
    own.into_iter()
        .map(|(item, s, faces)| told(item, &s, faces))
        .collect()
}

/// Refuses a chosen wall on a body that has none of its own to choose; `why` ends
/// the sentence.
pub(super) fn refuse_chosen(job: &Job, body: &BodyOf, why: &str) -> Result<(), AnalysisError> {
    match on_body(job, body)?.first() {
        Some((item, ..)) => Err(AnalysisError::Condition(format!(
            "{} is on a body {why}: take it off or switch it off",
            item.name
        ))),
        None => Ok(()),
    }
}

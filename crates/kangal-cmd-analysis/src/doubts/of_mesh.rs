// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the mesh of a study cannot follow (`mesh_doubts.rs`), as doubts.

use super::{as_thin, Doubt, Mend, Weight, Words};
use crate::analysis::{Analysis, Study, StudyKind};
use crate::analysis_source::Source;
use crate::mesh_doubts::{self, Doubt as OfMesh};
use crate::picture;

/// The doubts, and the bodies that are sheets.
pub(super) fn doubts(
    a: &Analysis,
    study: &Study,
    source: &Source,
    words: Words,
) -> (Vec<Doubt>, Vec<Option<String>>) {
    let mut found = mesh_doubts::of_mesh(a, study, source);
    found.extend(mesh_doubts::too_many(a, study, source));
    let mesh = Some(Mend::Item(a.mesh_of(study).id));
    let words = picture::Words {
        lang: words.lang,
        format: words.f,
    };
    let mut sheets = Vec::new();
    let mut out = Vec::new();
    for d in found {
        let (id, weight, mend) = match &d {
            OfMesh::Sheet(name, ..) => {
                sheets.push(name.clone());
                // Thin Part takes the place of a static study alone.
                let mend = match study.kind == StudyKind::Static {
                    true => Some(Mend::AsThin(study.id)),
                    false => mesh,
                };
                ("sheet", Weight::LikelyWrong, mend)
            }
            OfMesh::Struck(name, _, flat) => {
                sheets.push(name.clone());
                let mend = match as_thin::fits(study) {
                    true => Some(Mend::AsThinBlow(study.id)),
                    false => mesh,
                };
                let weight = match flat {
                    true => Weight::LikelyWrong,
                    false => Weight::Look,
                };
                ("struck_sheet", weight, mend)
            }
            OfMesh::Stiff(..) => ("stiff", Weight::LikelyWrong, mesh),
            OfMesh::Locks(_) => ("locks", Weight::LikelyWrong, mesh),
            // The material is what is missing, not the mesh.
            OfMesh::NotJudged(..) => ("not_judged", Weight::Look, None),
            OfMesh::TooMany(_) => ("too_many", Weight::Stops, mesh),
        };
        out.push(Doubt {
            id,
            weight,
            text: d.text(&words),
            mend,
        });
    }
    (out, sheets)
}

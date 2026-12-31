// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tree of one study (docs/design/study-map.md, "Pages"): what it is
//! computed on, what holds and loads it, what came out, in the order of
//! work. The other studies stand on the study map.

use crate::analysis::{self, Analysis, Shared, Study};
use crate::analysis_bodies::is_structure;
use crate::analysis_state::{self as state, Missing};
use crate::analysis_tree::{row, AnalysisRow};
use crate::i18n::tr;
use crate::session::Session;

impl Session {
    /// The tree of the current study. Empty when the document is no
    /// analysis.
    pub fn study_tree(&self) -> Vec<AnalysisRow> {
        let Some(a) = self.cx.doc.analysis() else {
            return Vec::new();
        };
        let Some(study) = state::current(a, &self.cx.analysis) else {
            // The document with what studies can be computed on.
            return self.analysis_tree();
        };
        let missing = state::missing(a, study, &self.cx.analysis);
        let mut rows = vec![AnalysisRow {
            item: Some(analysis::item(study.id)),
            ..row(0, study.name.clone(), study.kind.command())
        }];
        self.geometry_row(a, &missing, &mut rows);
        if study.needs_bodies() {
            let by_body = is_structure(a) && !study.is_open(Shared::Material);
            if !by_body && study.kind.reads_material() {
                rows.push(self.material_row(a, study, 1));
            }
            self.structure_rows(a, &mut rows);
            if study.is_open(Shared::Mesh) {
                let words = ["map_mesh", "map_not_connected"].map(|k| tr(self.lang, k));
                let own = row(1, words.join(" : "), "ana_mesh");
                let is_mesh = |m: &Missing| *m == Missing::Open(Shared::Mesh);
                rows.push(self.about(own, &missing, is_mesh));
            } else if study.reads(Shared::Mesh) {
                self.mesh_rows(a, a.mesh_of(study), 1, &mut rows);
            }
        }
        self.own_rows(a, study, &missing, &mut rows);
        let checks = a.hand_checks.iter().filter(|h| h.study == study.id);
        rows.extend(checks.map(|h| AnalysisRow {
            item: Some(analysis::item(h.id)),
            ..row(1, h.name.clone(), "ana_hand")
        }));
        rows
    }

    fn geometry_row(&self, a: &Analysis, missing: &[Missing], rows: &mut Vec<AnalysisRow>) {
        let name = tr(self.lang, "map_geometry");
        let text = match &a.document {
            Some(link) => format!("{name} : {}", link.name),
            None => name.to_owned(),
        };
        rows.push(self.about(row(1, text, "ana_part"), missing, |m| {
            matches!(
                m,
                Missing::Open(Shared::Geometry)
                    | Missing::Part
                    | Missing::PartNotFound(_)
                    | Missing::PartNotUpdated(_)
                    | Missing::Solid
                    | Missing::SolidFailed(_)
                    | Missing::NoBody
            )
        }));
    }

    /// What only this study has.
    fn own_rows(
        &self,
        a: &Analysis,
        study: &Study,
        missing: &[Missing],
        rows: &mut Vec<AnalysisRow>,
    ) {
        self.condition_rows(study, missing, ["map_supports", "map_loads"], 1, rows);
        self.input_rows(a, study, 1, rows);
        self.solution_rows(a, study, "map_results", 1, rows);
        let mut watched = Vec::new();
        for s in &study.sensors {
            if !watched.contains(&s.what) {
                watched.push(s.what);
                self.sensor_rows(a, study, s, 2, rows);
            }
        }
    }
}

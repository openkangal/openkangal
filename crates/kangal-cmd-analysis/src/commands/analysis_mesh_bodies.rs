// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bodies in Make Mesh and Mesh Quality (docs/design/analysis-bodies.md,
//! "Meshes"): with several, their meshes are made and looked at together or
//! one at a time.

use super::analysis_cases::text_row;
use crate::analysis::{Analysis, ItemId, Study};
use crate::analysis_bodies::{is_structure, taking};
use crate::analysis_body_meshes::plan;
use crate::analysis_source::Sources;
use crate::analysis_state::mesh_stamp;
use crate::command::{Cx, Field, FieldValue, ListRow};
use crate::doc::FeatureId;
use crate::i18n::tr;
use kangal_analysis::Meshed;
use std::sync::Arc;

pub(crate) const KEY: &str = "f_ana_mesh_body";

/// A mesh to look at and the body it stands for.
pub(crate) type Seen = (FeatureId, Arc<Meshed>);

/// The bodies a dialog offers, all of them or one chosen.
#[derive(Default)]
pub(crate) struct MeshBodies {
    list: Vec<(ItemId, String)>,
    chosen: Option<ItemId>,
    /// The stamps of the meshes the bodies are to have.
    wanted: Wanted,
    /// The mesh shown last, with the stamps of those it is made of.
    seen: Option<(Vec<String>, Arc<Meshed>)>,
}

/// What a study wants for each body, worked out once for its settings.
#[derive(Default)]
struct Wanted {
    of: String,
    bodies: Vec<(ItemId, FeatureId, String)>,
}

impl MeshBodies {
    /// Takes over the bodies as they are now, and the one selected in the
    /// tree or the view when the dialog opens.
    pub(crate) fn begin(&mut self, cx: &Cx) {
        let Some(a) = cx.doc.analysis() else { return };
        let picked = cx.selected_features().find_map(|f| {
            let row = |b: &&crate::analysis::AnalysedBody| crate::analysis::item(b.id) == f;
            a.body_shown(f).or_else(|| a.bodies.iter().find(row))
        });
        self.chosen = picked.map(|b| b.id);
    }

    /// The body chosen; `None`: all.
    pub(crate) fn chosen(&self) -> Option<ItemId> {
        self.chosen
    }

    /// Are the meshes of several bodies shown?
    pub(crate) fn shows_all(&self) -> bool {
        self.chosen.is_none() && self.list.len() > 1
    }

    /// The mesh `study` would be computed on, or that of the body chosen;
    /// `None` when a part of it is not made.
    pub(crate) fn mesh(&mut self, a: &Analysis, study: &Study, from: &Sources) -> Option<Seen> {
        let source = from.source.as_ref()?;
        let stamp = mesh_stamp(a, study, source);
        if !is_structure(a) {
            self.list.clear();
            let body = source.solid(a.mesh_of(study).body)?.feature;
            let (of, mesh) = from.mesh.as_ref()?;
            return (*of == stamp).then(|| (body, mesh.clone()));
        }
        let on = taking(a, source);
        self.list = (on.iter().map(|t| (t.entry.id, t.entry.name.clone()))).collect();
        self.chosen = (self.chosen).filter(|id| self.list.iter().any(|b| b.0 == *id));
        if self.wanted.of != stamp {
            let plan = plan(a, study, source).ok()?;
            let bodies = plan.into_iter().map(|p| (p.body, p.shown, p.stamp));
            self.wanted = Wanted {
                of: stamp,
                bodies: bodies.collect(),
            };
        }
        self.joined(a, from)
    }

    fn joined(&mut self, a: &Analysis, from: &Sources) -> Option<Seen> {
        let wanted = self.wanted.bodies.iter();
        let wanted: Vec<_> = wanted
            .filter(|b| self.chosen.is_none_or(|id| id == b.0))
            .collect();
        let first = wanted.first()?.1;
        let stamps: Vec<String> = wanted.iter().map(|b| b.2.clone()).collect();
        if let Some((_, mesh)) = self.seen.as_ref().filter(|s| s.0 == stamps) {
            return Some((first, mesh.clone()));
        }
        let mut meshes = Vec::new();
        for (id, _, stamp) in wanted {
            let name = a.body(*id).map_or("", |b| b.name.as_str());
            meshes.push((name, &**from.body_meshes.get(stamp)?));
        }
        let mesh = Arc::new(Meshed::joined(&meshes));
        self.seen = Some((stamps, mesh.clone()));
        Some((first, mesh))
    }

    pub(crate) fn push_field(&self, out: &mut Vec<Field>) {
        if self.list.len() > 1 {
            let at = |id| self.list.iter().position(|b| b.0 == id);
            out.push(Field {
                key: KEY,
                value: FieldValue::List {
                    rows: self.list.len() + 1,
                    selected: Some(self.chosen.and_then(at).map_or(0, |i| i + 1)),
                },
            });
        }
    }

    pub(crate) fn rows(&self, lang: crate::i18n::Lang) -> Vec<ListRow> {
        let all = std::iter::once(tr(lang, "ana_all_bodies").to_owned());
        let names = self.list.iter().map(|b| b.1.clone());
        all.chain(names).map(text_row).collect()
    }

    pub(crate) fn select(&mut self, row: Option<usize>) {
        if let Some(row) = row {
            self.chosen = row.checked_sub(1).and_then(|i| Some(self.list.get(i)?.0));
        }
    }
}

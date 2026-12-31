// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shapes a generator gave (docs/design/generators.md): they become features
//! that keep all they are made of, so the part needs the generator no more.

use crate::doc::{FeatureId, FeatureKind};
use crate::i18n::tr;
use crate::import::{FileKind, ImportError};
use crate::journal::Step;
use crate::session::Session;
use crate::session_import::{datum_of, mesh_of, placed, read_brep};

impl Session {
    /// The solids, skins and curves of the STEP file `name`, as features.
    pub fn solids_of(&self, name: &str, bytes: &[u8]) -> Result<Vec<FeatureKind>, String> {
        let words = |e: ImportError| self.import_words(e);
        let read = read_brep(FileKind::Step, bytes, name, &self.cx.options);
        let (model, _) = read.map_err(words)?;
        let solids = placed(&model);
        let loose = crate::import_loose::of_model(name, &model).map_err(words)?;
        if solids.is_empty() && loose.is_empty() {
            return Err(format!("{name} holds no solid"));
        }
        let kinds = solids
            .iter()
            .map(|(_, s, _)| datum_of(name, s).map_err(words));
        let loose = loose
            .into_iter()
            .map(|l| Ok(FeatureKind::DatumShape(l.kind)));
        kinds.chain(loose).collect()
    }

    /// The mesh of the STL file `name`, in mm, as a feature.
    pub fn mesh_of(&self, name: &str, bytes: &[u8]) -> Result<FeatureKind, String> {
        let (mesh, _) = mesh_of(name, bytes).map_err(|e| self.import_words(e))?;
        Ok(FeatureKind::Mesh(mesh))
    }

    fn import_words(&self, e: ImportError) -> String {
        let (key, detail) = (e.key, e.detail);
        match detail.is_empty() {
            true => tr(self.lang, key).to_owned(),
            false => format!("{} ({detail})", tr(self.lang, key)),
        }
    }

    /// Adds a stored solid, a mesh or a field called `name` (empty: its usual
    /// name) as one undo step. The error says why it cannot be there; what
    /// was added is then taken back.
    pub fn add_shape(&mut self, name: &str, shape: &FeatureKind) -> Result<FeatureId, String> {
        if self.refuses_edit() {
            return Err("this document is read-only".into());
        }
        if !self.cx.doc.is_part() {
            return Err("only a part takes shapes".into());
        }
        let base = match shape {
            FeatureKind::DatumSolid(d) if d.link.is_none() => {
                if self.cx.doc.set_is_in_work() {
                    return Err(tr(self.lang, "err_in_work_set").to_owned());
                }
                "Solid"
            }
            FeatureKind::Mesh(_) => "Mesh",
            FeatureKind::DatumShape(x) => x.base_name(),
            FeatureKind::Implicit(x) => x.base_name(),
            _ => return Err("this is no stored shape".into()),
        };
        if self.active.is_some() {
            self.cancel();
        }
        let rec = self.rec(|_| {
            Some(Step::AddShape {
                name: name.to_owned(),
                shape: Box::new(shape.clone()),
            })
        });
        self.cx.exit_sketch();
        self.cx.doc.checkpoint();
        let id = self.cx.doc.add(base, shape.clone());
        let name = name.trim();
        if !name.is_empty() {
            let free = self.free_feature_name(name);
            if let Some(f) = self.cx.doc.feature_mut(id) {
                f.name = free;
            }
        }
        self.cx.select_only(id);
        self.refresh();
        let failure = self.cx.build.failure(id).filter(|f| !f.is_warning());
        if let Some(failure) = failure {
            let why = failure.text(self.lang);
            self.cx.doc.undo();
            self.cx.selection.clear();
            self.refresh();
            rec.discard();
            return Err(why);
        }
        Ok(id)
    }

    /// `name`, or with a number behind it when a feature has it already.
    pub fn free_feature_name(&self, name: &str) -> String {
        let features = &self.cx.doc.state.features;
        let taken = |n: &str| features.iter().any(|f| f.name == n);
        let names = (2..).map(|n| format!("{name} ({n})"));
        let mut names = std::iter::once(name.to_owned()).chain(names);
        names.find(|n| !taken(n)).unwrap_or_default()
    }
}

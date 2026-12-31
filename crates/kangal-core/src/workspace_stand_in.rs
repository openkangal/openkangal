// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part a stand-in goes into (docs/design/large-products.md,
//! "Stand-in"): a new document that says what it stands for, in which state,
//! and what that weighs. None of it is measured from the mesh.

use super::Workspace;
use crate::doc::FeatureKind;
use crate::i18n::tr;
use crate::import::{LengthUnit, MeshBody};

impl Workspace {
    /// Makes the parts asked for since the last event.
    pub(super) fn apply_stand_in(&mut self) {
        for i in 0..self.docs.len() {
            let live = &mut self.docs[i].session.cx.constraints;
            let Some(asked) = live.stand_in.take() else {
                continue;
            };
            let mass = self.weigh(i, 0);
            let s = &self.docs[i].session;
            let (doc, lang) = (&s.cx.doc, s.lang);
            let name = doc.state.name.clone();
            let mut custom = vec![
                ("stand_in_of", crate::part_number::of(doc).to_owned()),
                ("stand_in_id", doc.meta.id.clone()),
            ];
            if let Some(saved) = doc.meta.modified.clone().filter(|_| !doc.is_modified()) {
                custom.push(("stand_in_saved", saved));
            }
            custom.push((
                "stand_in_mass",
                match mass.whole() {
                    Some(kg) => format!("{kg:.6}"),
                    None => tr(lang, "stand_in_mass_unknown").to_owned(),
                },
            ));
            let mut part = self.fresh_part();
            part.begin_in_units(self.units_beside_active());
            part.cx.doc.state.name = tr(lang, "stand_in_name").replacen("{}", &name, 1);
            let of = &mut part.cx.doc.state.properties;
            let custom = custom.into_iter();
            of.custom
                .extend(custom.map(|(key, text)| (tr(lang, key).to_owned(), text)));
            let mesh = MeshBody {
                unit: LengthUnit::Mm,
                source: name,
                mesh: asked.mesh.into(),
            };
            part.cx.doc.add("Mesh", FeatureKind::Mesh(mesh));
            part.refresh();
            self.insert(part);
            // It is the active document now; what else waits comes next.
            return;
        }
    }
}

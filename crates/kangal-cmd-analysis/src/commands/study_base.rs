// SPDX-License-Identifier: AGPL-3.0-or-later
//! The row of a new study's dialog that says what it is computed on
//! (docs/design/study-map.md, "Open inputs"): nothing yet, what the analysis
//! has, or what another study has. Only what is chosen here is connected.

use super::analysis_cases::text_row;
use crate::analysis::{Analysis, Basis, ItemId, Shared, StudyKind};
use crate::command::{Cx, Field, FieldValue, ListRow};
use crate::i18n::{tr, Lang};

pub(super) const KEY: &str = "f_ana_base";

/// What geometry, material and mesh are taken from.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum From {
    /// They stay open.
    #[default]
    Nothing,
    /// What is analysed, its materials and the mesh when there is one only.
    Analysed,
    Study(ItemId),
}

#[derive(Default)]
pub(super) struct StudyBase {
    /// With its words; empty when the kind is computed from solutions.
    rows: Vec<(From, String)>,
    chosen: usize,
}

impl StudyBase {
    /// The choices for a study of `kind`; `like`: this study is chosen.
    pub fn of(a: &Analysis, kind: StudyKind, like: Option<ItemId>, lang: Lang) -> StudyBase {
        if kind.about().basis == Basis::Solutions {
            return StudyBase::default();
        }
        let part = a.document.as_ref().map(|l| l.name.clone());
        let part = part.unwrap_or_else(|| tr(lang, "ana_base_part").to_owned());
        let mut rows = vec![
            (From::Nothing, tr(lang, "ana_base_nothing").to_owned()),
            (From::Analysed, part),
        ];
        let has_some =
            |s: &&crate::analysis::Study| Shared::ALL.into_iter().any(|w| s.base(w).is_some());
        let studies = a.studies.iter().filter(has_some);
        rows.extend(studies.map(|s| (From::Study(s.id), s.name.clone())));
        let is_like = |r: &(From, String)| like.is_some_and(|id| r.0 == From::Study(id));
        let chosen = rows.iter().position(is_like).unwrap_or(0);
        StudyBase { rows, chosen }
    }

    pub fn push_row(&self, out: &mut Vec<Field>) {
        if !self.rows.is_empty() {
            out.push(Field {
                key: KEY,
                value: FieldValue::List {
                    rows: self.rows.len(),
                    selected: Some(self.chosen),
                },
            });
        }
    }

    pub fn list(&self) -> Vec<ListRow> {
        self.rows.iter().map(|r| text_row(r.1.clone())).collect()
    }

    pub fn select(&mut self, row: Option<usize>) {
        self.chosen = row.filter(|r| *r < self.rows.len()).unwrap_or(0);
    }

    fn from(&self) -> From {
        self.rows.get(self.chosen).map_or(From::Nothing, |r| r.0)
    }

    /// The mesh the study will be on, when that is said.
    pub fn mesh(&self, a: &Analysis) -> Option<ItemId> {
        let From::Study(id) = self.from() else {
            return None;
        };
        let study = a.study(id)?;
        (!study.is_open(Shared::Mesh)).then_some(study.mesh)
    }

    /// Connects study `to` as chosen.
    pub fn connect(&self, a: &mut Analysis, to: ItemId) -> Result<(), &'static str> {
        match self.from() {
            From::Nothing => Ok(()),
            From::Analysed => a.connect_all(to),
            From::Study(id) => {
                let all = Shared::ALL.into_iter();
                let bases = a.study(id).map(|s| all.filter_map(|w| s.base(w)));
                for base in bases.into_iter().flatten().collect::<Vec<_>>() {
                    if a.study(to).is_some_and(|s| s.reads(base.what())) {
                        a.connect(base, to)?;
                    }
                }
                Ok(())
            }
        }
    }
}

/// Says in the status bar which inputs of study `id` are open.
pub(super) fn note_open(cx: &mut Cx, id: ItemId) {
    let lang = cx.options.language;
    let study = cx.doc.analysis().and_then(|a| a.study(id));
    let name = |w: Shared| {
        let key = match w {
            Shared::Geometry => "map_geometry",
            Shared::Material => "map_material",
            Shared::Mesh => "map_mesh",
        };
        tr(lang, key).to_lowercase()
    };
    let open: Vec<String> = study.map_or_else(Vec::new, |s| s.open_inputs().map(name).collect());
    if !open.is_empty() {
        cx.note = Some(("ana_note_open", open.join(", ")));
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a mesh will leave out, told in the Mesh dialog before it is made, and marked
//! on the part (docs/design/mesh-joined-faces.md, "In the window").

use crate::analysis_mesh_picture as picture;
use crate::analysis_source::Source;
use crate::build::Shape;
use crate::command::{Cx, Field, FieldValue, ListRow, Overlay};
use crate::i18n::tr;
use crate::units::Quantity as Q;
use glam::DVec3;
use kangal_analysis::{Detail, MeshSpec};

pub(super) const LOOK: &str = "f_ana_details";
const SAID: &str = "f_ana_details_said";
pub(super) const LIST: &str = "f_ana_details_list";
/// So many are listed; all are marked.
const LISTED: usize = 30;

/// What was found; nothing until it is asked for.
#[derive(Default)]
pub(super) struct Details {
    said: Option<String>,
    rows: Vec<String>,
    places: Vec<DVec3>,
    faces: Vec<[DVec3; 3]>,
    marked: Option<usize>,
}

impl Details {
    /// The settings changed: what was said no longer holds.
    pub(super) fn forget(&mut self) {
        *self = Details::default();
    }

    pub(super) fn is_shown(&self) -> bool {
        self.said.is_some()
    }

    /// Looks at each solid with the settings of its mesh.
    pub(super) fn look(&mut self, cx: &Cx, source: &Source, on: &[(&Shape, MeshSpec)]) {
        self.forget();
        let (lang, f) = (cx.options.language, cx.options.reading_format());
        let mut shortest: Option<f64> = None;
        let mut why = None;
        for (solid, spec) in on {
            let found = match kangal_analysis::details(&solid.solid, spec) {
                Ok(found) => found,
                Err(e) => {
                    why.get_or_insert(crate::analysis_run::reason(lang, &e));
                    continue;
                }
            };
            for gone in &found.gone {
                let name = match gone.what {
                    Detail::Face(face) => {
                        self.faces.extend(picture::triangles(solid, &[face]));
                        source.label(lang, solid.feature, &solid.faces[face])
                    }
                    Detail::Edge(_) => tr(lang, "ana_details_edge").to_owned(),
                };
                let size = f.result(Q::Length, gone.size);
                self.rows.push(format!("{name}: {size}"));
                self.places.push(gone.at);
            }
            let own = found.shortest.map(|(length, _)| length);
            shortest = shortest.into_iter().chain(own).reduce(f64::min);
        }
        let count = match self.rows.len() {
            0 => tr(lang, "ana_details_none").to_owned(),
            n => tr(lang, "ana_details_gone").replace("{}", &n.to_string()),
        };
        let stays = shortest.map(|l| {
            let l = f.result(Q::Length, l);
            tr(lang, "ana_details_shortest").replace("{}", &l)
        });
        let all = [Some(count), stays, why];
        self.said = Some(all.into_iter().flatten().collect::<Vec<_>>().join(". "));
    }

    pub(super) fn push_fields(&self, enabled: bool, out: &mut Vec<Field>) {
        out.push(Field {
            key: LOOK,
            value: FieldValue::Button { enabled },
        });
        if self.said.is_none() {
            return;
        }
        out.push(Field {
            key: SAID,
            value: FieldValue::Text,
        });
        if !self.rows.is_empty() {
            out.push(Field {
                key: LIST,
                value: FieldValue::List {
                    rows: self.rows.len().min(LISTED),
                    selected: self.marked,
                },
            });
        }
    }

    pub(super) fn text(&self, key: &str) -> Option<String> {
        (key == SAID).then(|| self.said.clone().unwrap_or_default())
    }

    pub(super) fn rows(&self) -> Vec<ListRow> {
        let listed = self.rows.iter().take(LISTED);
        listed
            .cloned()
            .map(super::analysis_cases::text_row)
            .collect()
    }

    /// Marks one of them, or none when it is marked already; its place.
    pub(super) fn mark(&mut self, row: Option<usize>) -> Option<DVec3> {
        self.marked = row.filter(|r| Some(*r) != self.marked);
        self.places.get(self.marked?).copied()
    }

    /// Red on the part, with a point at each.
    pub(super) fn draw(&self, out: &mut Overlay) {
        let Some(first) = self.places.first() else {
            return;
        };
        picture::failed(&self.faces, *first, out);
        out.points.extend(self.places.iter().skip(1));
        let marked = self
            .marked
            .and_then(|i| self.places.get(i).zip(self.rows.get(i)));
        if let Some((at, text)) = marked {
            out.labels.push((*at, text.clone()));
        }
    }
}

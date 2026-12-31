// SPDX-License-Identifier: AGPL-3.0-or-later
//! Supports put on faces, or taken from them, by hand: the rows of the window
//! Supports for it (docs/design/additive.md, "Where supports go").

use super::face_box::{face_of, index};
use super::words::filled;
use crate::build::ShapeData;
use crate::command::{Cx, Field, FieldValue, ListRow, SelItem};
use crate::doc::FeatureId;
use crate::i18n::{tr, Lang};
use crate::implicit::{SupportMark, SupportSpot};
use crate::units::{NumberFormat, Quantity as Q};
use kangal_additive::support::{Cover, Mark};

pub(super) const FACE: &str = "f_make_sup_mark";
const KIND: &str = "f_make_sup_mark_kind";
const WHERE: &str = "f_make_sup_mark_where";
const RADIUS: &str = "f_make_sup_mark_radius";
pub(super) const LIST: &str = "f_make_sup_marks";
pub(super) const REMOVE: &str = "f_make_sup_mark_remove";
const KINDS: &[&str] = &["make_mark_add", "make_mark_away"];
const PLACES: &[&str] = &["make_mark_face", "make_mark_round"];

pub(super) struct Marks {
    pub list: Vec<SupportMark>,
    /// The feature each face is of, for the list.
    names: Vec<String>,
    kind: usize,
    place: usize,
    radius: f64,
    chosen: Option<usize>,
}

impl Default for Marks {
    fn default() -> Marks {
        Marks {
            list: Vec::new(),
            names: Vec::new(),
            kind: 1,
            place: 0,
            radius: 5.0,
            chosen: None,
        }
    }
}

fn name_of(cx: &Cx, mark: &SupportMark) -> String {
    let own = cx.doc.feature(mark.face.feature);
    own.map_or_else(|| "?".to_owned(), |f| f.name.clone())
}

impl Marks {
    pub fn of(list: Vec<SupportMark>) -> Marks {
        Marks {
            list,
            ..Marks::default()
        }
    }

    pub fn read(&mut self, cx: &Cx) {
        self.names = self.list.iter().map(|m| name_of(cx, m)).collect();
    }

    /// Puts a mark on the face clicked. `Err`: why not.
    pub fn take(
        &mut self,
        cx: &Cx,
        body: Option<FeatureId>,
        item: &SelItem,
    ) -> Result<(), &'static str> {
        let face = face_of(cx, body, item).ok_or("err_make_other_body")?;
        let spot = match self.place {
            0 => None,
            _ => {
                let at = cx.pick_at.ok_or("err_make_mark_place")?;
                let shape = body.and_then(|b| cx.build.shape(b));
                let shape = shape.ok_or("err_make_no_solid")?;
                let f = index(shape, &face).ok_or("err_make_other_body")?;
                let uv = shape.solid.faces[f].surface.project(at);
                Some(SupportSpot {
                    at: uv.to_array(),
                    radius: self.radius,
                })
            }
        };
        let mark = SupportMark {
            add: self.kind == 0,
            face,
            spot,
        };
        self.names.push(name_of(cx, &mark));
        self.list.push(mark);
        self.chosen = Some(self.list.len() - 1);
        Ok(())
    }

    /// The marks on `shape`, and how many faces are gone.
    pub fn on(&self, shape: &ShapeData) -> (Vec<Mark>, usize) {
        let mut out = Vec::new();
        for m in &self.list {
            let Some(f) = index(shape, &m.face) else {
                continue;
            };
            let face = f as u32;
            let on = match m.spot {
                None => Cover::Face(face),
                Some(s) => Cover::Round {
                    face,
                    at: shape.solid.faces[f].surface.eval(s.at.into()),
                    radius: s.radius,
                },
            };
            out.push(Mark { add: m.add, on });
        }
        let gone = self.list.len() - out.len();
        (out, gone)
    }

    pub fn fields(&self, active: bool) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let choice = |options, selected| FieldValue::Choice { options, selected };
        let slot = FieldValue::Slot {
            filled: None,
            active,
        };
        let mut out = vec![
            row(KIND, choice(KINDS, self.kind)),
            row(WHERE, choice(PLACES, self.place)),
        ];
        if self.place == 1 {
            out.push(row(RADIUS, FieldValue::Length(self.radius)));
        }
        out.push(row(FACE, slot));
        if !self.list.is_empty() {
            let selected = self.chosen;
            let rows = self.list.len();
            out.push(row(LIST, FieldValue::List { rows, selected }));
            let enabled = selected.is_some();
            out.push(row(REMOVE, FieldValue::Button { enabled }));
        }
        out
    }

    pub fn set(&mut self, key: &str, value: &FieldValue) -> bool {
        match (key, value) {
            (KIND, FieldValue::Choice { selected, .. }) if *selected < 2 => self.kind = *selected,
            (WHERE, FieldValue::Choice { selected, .. }) if *selected < 2 => {
                self.place = *selected;
            }
            (RADIUS, FieldValue::Length(v)) if v.is_finite() && *v > 0.0 => self.radius = *v,
            _ => return false,
        }
        true
    }

    pub fn choose(&mut self, row: Option<usize>) {
        self.chosen = row.filter(|r| *r < self.list.len());
    }

    pub fn remove(&mut self) {
        if let Some(at) = self.chosen.take().filter(|r| *r < self.list.len()) {
            self.list.remove(at);
            self.names.remove(at);
        }
    }

    pub fn rows(&self, f: &NumberFormat, lang: Lang) -> Vec<ListRow> {
        let one = |(m, name): (&SupportMark, &String)| {
            let kind = tr(lang, KINDS[usize::from(!m.add)]);
            let place = match m.spot {
                None => tr(lang, PLACES[0]).to_owned(),
                Some(s) => {
                    let radius = f.result(Q::Length, s.radius);
                    filled(tr(lang, "make_mark_round_of"), &[radius])
                }
            };
            ListRow::plain(format!("{kind}: {name}, {place}"))
        };
        self.list.iter().zip(&self.names).map(one).collect()
    }
}

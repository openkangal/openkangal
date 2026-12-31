// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a view that say how a product stands in it (docs/design/
//! drawing-parts.md): the named view whose places it shows, a second one drawn
//! thin besides, how each part is drawn, and what is cut away in a picture.

use super::dim_rows::choice;
use crate::command::{Cx, Field, FieldValue, ListRow};
use crate::drawing_view_look::ViewLook;
use crate::view_pictures::{CornerCut, CutAway};
use crate::view_rules::{show_of, PartRule, PartShow};

const SCENE: &str = "f_drw_scene";
const SECOND: &str = "f_drw_second";
const PARTS: &str = "f_drw_parts";
const AWAY: &str = "f_drw_cut_away";
const AT: [&str; 3] = ["f_drw_away_x", "f_drw_away_y", "f_drw_away_z"];
const AWAY_KEYS: &[&str] = &[
    "drw_away_none",
    "drw_away_quarter",
    "drw_away_half_x",
    "drw_away_half_y",
];
const AWAYS: [CutAway; 3] = [CutAway::Quarter, CutAway::HalfX, CutAway::HalfY];

/// What the rows know of the document shown.
#[derive(Clone, Debug, Default)]
pub(super) struct PartRows {
    /// The named views that keep where the components are.
    pub scenes: Vec<String>,
    pub parts: Vec<String>,
    /// The middle of the document: where a quarter is cut to begin with.
    pub middle: [f64; 3],
    /// Is the view a picture, that something can be cut out of?
    pub picture: bool,
    /// A second place can be shown: not in a section.
    pub plain: bool,
}

fn list(key: &'static str, rows: usize, selected: Option<usize>) -> Field {
    Field {
        key,
        value: FieldValue::List { rows, selected },
    }
}

impl PartRows {
    pub fn show(&mut self, cx: &Cx, source: Option<&str>, look: &ViewLook) {
        let shown = source.and_then(|s| cx.drawing.get(s));
        self.scenes = shown.map_or_else(Vec::new, |r| {
            r.scenes.iter().map(|s| s.name.clone()).collect()
        });
        self.parts = shown.map_or_else(Vec::new, |r| {
            r.bom.iter().map(|b| b.part_number.clone()).collect()
        });
        if let Some((lo, hi)) = shown.and_then(|r| r.bounds) {
            self.middle = ((lo + hi) / 2.0).to_array();
        }
        // What is asked for and gone can still be taken off.
        let named = look.scene.iter().chain(&look.second);
        for n in named {
            if !self.scenes.contains(n) {
                self.scenes.push(n.clone());
            }
        }
        for r in &look.parts {
            if !self.parts.contains(&r.part) {
                self.parts.push(r.part.clone());
            }
        }
    }

    fn row_of(&self, name: &Option<String>) -> usize {
        let at = |n: &String| self.scenes.iter().position(|s| s == n);
        name.as_ref().and_then(at).map_or(0, |i| i + 1)
    }

    pub fn fields(&self, look: &ViewLook, out: &mut Vec<Field>) {
        if !self.scenes.is_empty() {
            let rows = self.scenes.len() + 1;
            out.push(list(SCENE, rows, Some(self.row_of(&look.scene))));
            if self.plain {
                out.push(list(SECOND, rows, Some(self.row_of(&look.second))));
            }
        }
        if !self.parts.is_empty() {
            out.push(list(PARTS, self.parts.len(), None));
        }
        if !self.picture {
            return;
        }
        let away = look.corner.map(|c| c.away);
        let at = AWAYS.iter().position(|a| Some(*a) == away);
        out.push(choice(AWAY, AWAY_KEYS, at.map_or(0, |i| i + 1)));
        if let Some(cut) = look.corner {
            out.extend(AT.into_iter().zip(cut.at).map(|(key, v)| Field {
                key,
                value: FieldValue::Length(v),
            }));
        }
    }

    /// Takes a row that is one of these; false: it is not.
    pub fn set(&self, look: &mut ViewLook, key: &str, value: &FieldValue) -> bool {
        match (key, value) {
            (SCENE | SECOND | PARTS, FieldValue::List { selected, .. }) => {
                self.select(look, key, *selected)
            }
            (AWAY, FieldValue::Choice { selected, .. }) => {
                let away = selected.checked_sub(1).and_then(|i| AWAYS.get(i));
                look.corner = away.map(|away| CornerCut {
                    at: look.corner.map_or(self.middle, |c| c.at),
                    away: *away,
                });
                true
            }
            (_, FieldValue::Length(v)) => {
                let Some(i) = AT.iter().position(|k| *k == key) else {
                    return false;
                };
                if let Some(cut) = &mut look.corner {
                    cut.at[i] = *v;
                }
                true
            }
            _ => false,
        }
    }

    /// A click on a named view, or on a part: drawn in the next way.
    pub fn select(&self, look: &mut ViewLook, key: &str, row: Option<usize>) -> bool {
        let scene = || {
            let i = row.and_then(|r| r.checked_sub(1));
            i.and_then(|i| self.scenes.get(i).cloned())
        };
        match key {
            SCENE => look.scene = scene(),
            SECOND => look.second = scene(),
            PARTS => {
                if let Some(part) = row.and_then(|r| self.parts.get(r)) {
                    let show = show_of(&look.parts, part).next();
                    look.parts.retain(|r| r.part != *part);
                    if show != PartShow::Whole {
                        look.parts.push(PartRule {
                            part: part.clone(),
                            show,
                        });
                    }
                }
            }
            _ => return false,
        }
        true
    }

    pub fn rows(&self, look: &ViewLook, key: &str) -> Vec<ListRow> {
        let named = |key: &'static str, text: Option<String>| ListRow {
            key,
            items: Vec::new(),
            text,
        };
        let scenes = |none| {
            let all = self.scenes.iter().map(|s| ListRow::plain(s.clone()));
            std::iter::once(named(none, None)).chain(all).collect()
        };
        match key {
            SCENE => scenes("drw_scene_now"),
            SECOND => scenes("drw_scene_none"),
            PARTS => (self.parts.iter())
                .map(|n| named(show_of(&look.parts, n).key(), Some(n.clone())))
                .collect(),
            _ => Vec::new(),
        }
    }
}

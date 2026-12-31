// SPDX-License-Identifier: AGPL-3.0-or-later
//! Insert > Geometrical Set (the Insert Geometrical Set dialog,
//! docs/design/open-bodies.md §3).
//!
//! Three rows: the Name of the new set, its Father (the geometrical set it
//! goes in; an empty box is the part) and Features (what moves into the
//! new set). The Father starts as the set in work; Features start with
//! what was selected before the tool started, as far as a set may hold it.
//! An empty box is never an error. OK makes the set, moves the features
//! into it and makes it the In Work Object, in one undo step.

use crate::body::Failure;
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::doc::FeatureId;
use crate::i18n::Lang;

/// The note row: why the last pick or OK was refused.
const NOTE: &str = "f_gs_state";
const NAME: &str = "f_gs_name";
const FATHER: &str = "f_gs_father";
const FEATURES: &str = "f_gs_features";

pub struct InsertGeometricalSet {
    /// The new set's name; empty until the dialog starts (then the name
    /// the set would get).
    name: String,
    /// The set it goes in; `None`: the part.
    father: Option<FeatureId>,
    /// What moves into it, in pick order.
    features: Vec<FeatureId>,
    /// The box the next pick fills: 0 Father, 1 Features.
    active: usize,
    /// Why the last pick or the values were refused, until the next change.
    refused: Option<Failure>,
}

impl Default for InsertGeometricalSet {
    fn default() -> Self {
        InsertGeometricalSet {
            name: String::new(),
            father: None,
            features: Vec::new(),
            active: 1,
            refused: None,
        }
    }
}

impl InsertGeometricalSet {
    /// What OK would do, tried on a copy of the document: the reason it is
    /// refused, if it is.
    fn check(&self, cx: &Cx) -> Result<(), &'static str> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err("err_name_empty");
        }
        if cx.doc.state.features.iter().any(|f| f.name == name) {
            return Err("err_name_duplicate");
        }
        let mut trial = cx.doc.without_history();
        let set = trial.add_set_in(self.father);
        trial.move_into_set(&self.features, set)
    }

    /// Can `id` go into the new set (in `father`)? A set may move in unless
    /// it holds the father (or is it).
    fn movable(cx: &Cx, id: FeatureId, father: Option<FeatureId>) -> Result<(), &'static str> {
        let mut trial = cx.doc.without_history();
        let set = trial.add_set_in(father);
        trial.movable_into(id, set)
    }

    fn feature_of(item: &SelItem) -> Option<FeatureId> {
        match item {
            SelItem::Feature(id) => Some(*id),
            _ => None,
        }
    }
}

impl Command for InsertGeometricalSet {
    fn id(&self) -> &'static str {
        "insert_geometrical_set"
    }

    fn prompt(&self) -> &'static str {
        match self.active {
            0 => "prompt_gs_father",
            _ => "prompt_gs_features",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::TreeNode),
            point: false,
            dialog: true,
        }
    }

    fn held(&self) -> Vec<SelItem> {
        self.father
            .iter()
            .chain(&self.features)
            .map(|&id| SelItem::Feature(id))
            .collect()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.name = cx.doc.name_to_come("Geometrical Set");
        // The set in work is the father.
        self.father = cx.doc.in_work_container().filter(|&c| cx.doc.is_set(c));
        // What was selected before goes in, as far as a set holds it; not
        // the feature the last dialog made, which stays selected after its
        // OK (that selection counts as cleared).
        let picked: Vec<FeatureId> = cx.selection.iter().filter_map(Self::feature_of).collect();
        let picked = match (picked.as_slice(), cx.committed) {
            ([one], Some(made)) if *one == made => Vec::new(),
            _ => picked,
        };
        for id in picked {
            if !self.features.contains(&id) && Self::movable(cx, id, self.father).is_ok() {
                self.features.push(id);
            }
        }
        cx.selection.clear();
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = vec![
            Field {
                key: NAME,
                value: FieldValue::Edit,
            },
            Field {
                key: FATHER,
                value: FieldValue::Slot {
                    filled: self.father.map(Pick::Feature),
                    active: self.active == 0,
                },
            },
            Field {
                key: FEATURES,
                value: FieldValue::Slot {
                    filled: match self.features.as_slice() {
                        [] => None,
                        [one] => Some(Pick::Feature(*one)),
                        many => Some(Pick::Several(many.len())),
                    },
                    active: self.active == 1,
                },
            },
        ];
        if self.refused.is_some() {
            rows.push(Field {
                key: NOTE,
                value: FieldValue::Text,
            });
        }
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            NAME => self.name.clone(),
            NOTE => self
                .refused
                .as_ref()
                .map(|r| r.text(lang))
                .unwrap_or_default(),
            _ => String::new(),
        }
    }

    fn set_text(&mut self, cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key != NAME {
            return Ok(());
        }
        let name = text.trim();
        if name.is_empty() {
            return Err("err_name_empty");
        }
        if cx.doc.state.features.iter().any(|f| f.name == name) {
            return Err("err_name_duplicate");
        }
        self.name = name.to_owned();
        Ok(())
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.refused = None;
        let FieldValue::Slot { filled, active } = value else {
            return;
        };
        let i = match key {
            FATHER => 0,
            FEATURES => 1,
            _ => return,
        };
        if filled.is_none() {
            // An empty Father is the part.
            if i == 0 {
                self.father = None;
            } else {
                self.features.clear();
            }
        }
        if active || filled.is_none() {
            self.active = i;
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let Some(id) = Self::feature_of(item) else {
            return Flow::Continue;
        };
        self.refused = None;
        if self.active == 0 {
            if !cx.doc.is_set(id) {
                self.refused = Some(Failure::from("err_set_father"));
                return Flow::Continue;
            }
            // A father that would hold one of the features it takes in.
            if self.features.contains(&id) {
                self.features.retain(|&f| f != id);
            }
            self.father = Some(id);
            let father = self.father;
            self.features
                .retain(|&f| Self::movable(cx, f, father).is_ok());
            // On to Features (the dialog moves on as the boxes fill).
            self.active = 1;
            return Flow::Continue;
        }
        // A pick of one it holds takes that one out; others add.
        if self.features.contains(&id) {
            self.features.retain(|&f| f != id);
            return Flow::Continue;
        }
        if Some(id) == self.father {
            self.refused = Some(Failure::from("err_set_into_itself"));
            return Flow::Continue;
        }
        match Self::movable(cx, id, self.father) {
            Ok(()) => self.features.push(id),
            Err(why) => self.refused = Some(Failure::from(why)),
        }
        Flow::Continue
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.check(cx)?;
        cx.doc.checkpoint();
        let set = cx.doc.add_set_in(self.father);
        if let Some(f) = cx.doc.feature_mut(set) {
            f.name = self.name.trim().to_owned();
        }
        cx.doc.move_into_set(&self.features, set)?;
        cx.doc.set_in_work(set);
        cx.select_only(set);
        Ok(Flow::Finish)
    }
}

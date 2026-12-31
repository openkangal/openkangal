// SPDX-License-Identifier: AGPL-3.0-or-later
//! Face Group (docs/design/analysis-bodies.md, "Groups"): faces with a name
//! for several restraints, loads, local sizes and connections. A few faces
//! are picked and a rule adds those like them, or conditions find them all
//! (group_rule.rs). A click on a face that was found leaves it out.

use super::analysis_setup::{write, NO_ANALYSIS};
use super::group_rule::Conditions;
use crate::analysis::selection::EntityKind;
use crate::analysis::{FaceGroup, FillRule, ItemId, Support};
use crate::analysis_rules::{entity_of, members, Found};
use crate::analysis_session::{item_of_support, pick_of_support, support_of, supports_now};
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, ListRow, Pick, Request, SelFilter, SelItem,
};
use crate::i18n::{tr, Lang};

const NAME: &str = "f_ana_group_name";
const FACES: &str = "f_ana_faces";
const RULE: &str = "f_ana_fill";
const COUNT: &str = "f_ana_group_count";
const DROPPED: &str = "f_ana_group_dropped";
const BY_ITSELF: &str = "f_ana_group_by_itself";
/// What is to be said of the rule.
const SAID: &str = "f_ana_group_said";

#[derive(Default)]
pub struct GroupSetup {
    editing: Option<ItemId>,
    name: String,
    picked: Vec<Support>,
    rule: FillRule,
    conditions: Conditions,
    found: Vec<Support>,
    dropped: Vec<Support>,
    by_itself: bool,
    said: String,
    /// Why the rule cannot be asked.
    refused: bool,
}

impl GroupSetup {
    fn refill(&mut self, cx: &Cx) {
        let lang = cx.options.language;
        let (Some(a), Some(source)) = (cx.doc.analysis(), cx.analysis.source.as_ref()) else {
            return;
        };
        let with_faces = |g: &&FaceGroup| g.rule != FillRule::Asked && Some(g.id) != self.editing;
        let groups = a.groups.iter().filter(with_faces);
        let groups = groups.map(|g| (g.id, g.name.clone())).collect();
        self.conditions.set_groups(groups);
        let found = members(a, source, lang, &self.group(self.editing.unwrap_or(0)));
        self.refused = found.is_err();
        let (found, said) = match found {
            Ok(found) if found.partly > 0 => {
                let text = tr(lang, "ana_group_partly");
                let text = text.replacen("{}", &found.partly.to_string(), 1);
                (found, text)
            }
            Ok(found) => (found, String::new()),
            Err(why) => (Found::default(), why),
        };
        (self.found, self.said) = (found.faces, said);
    }

    /// The group as it stands, as item `id`.
    fn group(&self, id: ItemId) -> FaceGroup {
        let asked = self.rule == FillRule::Asked;
        let picked: Vec<_> = self.picked.iter().map(entity_of).collect();
        FaceGroup {
            id,
            name: self.name.clone(),
            picked: self.picked.clone(),
            rule: self.rule,
            found: self.found.clone(),
            asks: asked.then(|| self.conditions.rule(&picked)).flatten(),
            dropped: self.dropped.clone(),
            by_itself: self.by_itself && self.rule != FillRule::Picked,
        }
    }
}

impl Command for GroupSetup {
    fn id(&self) -> &'static str {
        "ana_face_group"
    }

    fn prompt(&self) -> &'static str {
        match self.picked.is_empty() && self.rule != FillRule::Asked {
            true => "prompt_ana_faces",
            false => "prompt_ana_ok",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Face),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let a = cx.doc.analysis().ok_or(NO_ANALYSIS)?;
        self.name = a.next_name("Face Group");
        if let Some(g) = cx.analysis.edit.take().and_then(|id| a.group(id)) {
            self.editing = Some(g.id);
            self.name.clone_from(&g.name);
            self.picked = supports_now(cx, &g.picked);
            self.rule = g.rule;
            if let Some(rule) = &g.asks {
                self.conditions = Conditions::of(rule);
            }
            self.dropped = supports_now(cx, &g.dropped);
            self.by_itself = g.by_itself;
            // As the part is now.
            self.refill(cx);
        }
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let filled = match self.picked.as_slice() {
            [] => None,
            [one] => Some(pick_of_support(one)),
            more => Some(Pick::Several(more.len())),
        };
        let selected = FillRule::ALL.iter().position(|r| *r == self.rule);
        let mut out = vec![
            Field {
                key: NAME,
                value: FieldValue::Edit,
            },
            Field {
                key: FACES,
                value: FieldValue::Slot {
                    filled,
                    active: true,
                },
            },
            Field {
                key: RULE,
                value: FieldValue::Choice {
                    options: FillRule::KEYS,
                    selected: selected.unwrap_or(0),
                },
            },
        ];
        if self.rule == FillRule::Asked {
            self.conditions.push_rows(&mut out);
        }
        let mut push = |key, value| out.push(Field { key, value });
        let count = self.picked.len() + self.found.len();
        push(COUNT, FieldValue::Count(count));
        if !self.dropped.is_empty() {
            push(DROPPED, FieldValue::Count(self.dropped.len()));
        }
        if !self.said.is_empty() {
            push(SAID, FieldValue::Text);
        }
        if self.rule != FillRule::Picked {
            push(BY_ITSELF, FieldValue::Bool(self.by_itself));
        }
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        self.conditions.rows(key).unwrap_or_default()
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        if self.conditions.select_row(key, row) {
            self.refill(cx);
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if self.conditions.press(key) {
            self.refill(cx);
        }
        Ok(Flow::Continue)
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match key {
            NAME => self.name.clone(),
            SAID => self.said.clone(),
            _ => self.conditions.text(key).unwrap_or_default(),
        }
    }

    fn set_text(&mut self, cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        let text = text.trim();
        let groups = cx.doc.analysis().map_or(&[][..], |a| a.groups.as_slice());
        let taken = |g: &FaceGroup| g.name == text && Some(g.id) != self.editing;
        if key == NAME {
            if text.is_empty() || groups.iter().any(taken) {
                return Err("err_ana_group_name");
            }
            self.name = text.to_owned();
        } else if self.conditions.set_text(key, text) {
            self.refill(cx);
        }
        Ok(())
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        match (key, value) {
            (FACES, FieldValue::Slot { filled: None, .. }) => self.picked.clear(),
            (RULE, FieldValue::Choice { selected, .. }) => {
                self.rule = FillRule::ALL.get(selected).copied().unwrap_or_default();
            }
            (BY_ITSELF, FieldValue::Bool(on)) => self.by_itself = on,
            _ if self.rule == FillRule::Asked => {
                self.conditions.set(key, value);
            }
            _ => return,
        }
        self.refill(cx);
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let Some(support) = support_of(cx, item) else {
            return Flow::Continue;
        };
        let at = |list: &[Support]| list.iter().position(|s| s.is_same(&support));
        if let Some(i) = at(&self.picked) {
            self.picked.remove(i);
        } else if let Some(i) = at(&self.dropped) {
            self.dropped.remove(i);
        } else if at(&self.found).is_some() {
            self.dropped.push(support);
        } else {
            self.picked.push(support);
        }
        self.refill(cx);
        Flow::Continue
    }

    fn held(&self) -> Vec<SelItem> {
        let all = self.picked.iter().chain(&self.found);
        all.map(item_of_support).collect()
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        if self.rule == FillRule::Asked {
            let group = self.group(0);
            let bad = |r: &crate::analysis::selection::Rule| r.problem(EntityKind::Face).is_some();
            if self.refused || group.asks.as_ref().is_none_or(bad) {
                return Some(Err("err_ana_rule"));
            }
        }
        let empty = match self.rule {
            FillRule::Asked => self.picked.is_empty() && self.found.is_empty(),
            _ => self.picked.is_empty(),
        };
        Some(match (empty, self.rule) {
            (true, FillRule::Asked) => Err("err_ana_rule_none"),
            (true, _) => Err("prompt_ana_faces"),
            (false, _) => Ok(()),
        })
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.ok_ready().unwrap_or(Ok(()))?;
        let mut next = cx.doc.analysis().ok_or(NO_ANALYSIS)?.clone();
        let id = match self.editing {
            Some(id) => id,
            None => next.name_new("Face Group").0,
        };
        let group = self.group(id);
        match next.groups.iter_mut().find(|g| g.id == id) {
            Some(old) => *old = group,
            None => next.groups.push(group),
        }
        write(cx, next);
        Ok(Flow::Finish)
    }
}

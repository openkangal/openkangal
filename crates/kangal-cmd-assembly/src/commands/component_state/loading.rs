// SPDX-License-Identifier: AGPL-3.0-or-later
//! Loaded Components (`asm_loading`, docs/design/large-products.md): which
//! components of a large product are loaded and which are only a box, a row
//! and a mass. The dialog leaves what is asked with the session
//! (`Live::loading`); the workspace opens and closes the documents.

use super::{chosen, held, picked, slot, toggle};
use crate::command::{Command, Cx, Field, FieldValue, Flow, Request, SelFilter, SelItem};
use crate::i18n::Lang;
use crate::product::ComponentId;
use crate::unloaded::{LoadRule, Loading, Near};

const HOW: &str = "f_asm_loading_how";
const COMPONENTS: &str = "f_asm_loading_components";
const NAME: &str = "f_asm_loading_name";
const BY_SIZE: &str = "f_asm_loading_by_size";
const SIZE: &str = "f_asm_loading_size";
const BY_NEAR: &str = "f_asm_loading_by_near";
const NEAR: &str = "f_asm_loading_near";
const DISTANCE: &str = "f_asm_loading_distance";
const BY_MOST: &str = "f_asm_loading_by_most";
const MOST: &str = "f_asm_loading_most";
const COUNT: &str = "f_asm_loading_count";

const HOWS: &[&str] = &[
    "asm_loading_unload",
    "asm_loading_load",
    "asm_loading_all",
    "asm_loading_rule",
];
const UNLOAD: usize = 0;
const LOAD: usize = 1;
const ALL: usize = 2;
const RULE: usize = 3;

/// The most the count may be set to.
const MANY: i64 = 1_000_000;

pub struct LoadedComponents {
    how: usize,
    components: Vec<ComponentId>,
    name: String,
    size: (bool, f64),
    near: (bool, f64),
    /// What the rule given last was near to.
    near_of: Vec<ComponentId>,
    most: (bool, i64),
    /// Not loaded now.
    count: usize,
}

impl Default for LoadedComponents {
    fn default() -> Self {
        LoadedComponents {
            how: UNLOAD,
            components: Vec::new(),
            name: String::new(),
            size: (false, 20.0),
            near: (false, 100.0),
            near_of: Vec::new(),
            most: (false, 300),
            count: 0,
        }
    }
}

impl LoadedComponents {
    pub fn new() -> Self {
        Self::default()
    }

    /// The rule given last is offered again.
    fn take(&mut self, rule: &LoadRule) {
        self.name.clone_from(&rule.name);
        if let Some(size) = rule.size {
            self.size = (true, size);
        }
        if let Some(near) = &rule.near {
            self.near = (true, near.distance);
            self.near_of.clone_from(&near.of);
        }
        if let Some(most) = rule.most {
            self.most = (true, i64::try_from(most).unwrap_or(MANY));
        }
    }

    fn rule(&self) -> LoadRule {
        LoadRule {
            name: self.name.trim().to_owned(),
            size: self.size.0.then_some(self.size.1),
            near: self.near.0.then(|| Near {
                of: self.components.clone(),
                distance: self.near.1,
            }),
            most: (self.most.0).then(|| usize::try_from(self.most.1).unwrap_or(0)),
        }
    }

    fn picks(&self) -> bool {
        self.how < ALL || self.how == RULE && self.near.0
    }
}

impl Command for LoadedComponents {
    fn id(&self) -> &'static str {
        "asm_loading"
    }

    fn prompt(&self) -> &'static str {
        match self.picks() {
            true => "prompt_asm_loading",
            false => "prompt_asm_loading_ok",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: self.picks().then_some(SelFilter::Component),
            point: false,
            dialog: true,
        }
    }

    fn reads_selection(&self) -> bool {
        true
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let p = cx.doc.product().ok_or("err_asm_not_product")?;
        self.components = chosen(cx);
        self.count = p.all().iter().filter(|c| c.unloaded).count();
        // Chosen ones that are only boxes are wanted back.
        let boxes = |c: &ComponentId| p.component(*c).is_some_and(|c| c.unloaded);
        if !self.components.is_empty() && self.components.iter().all(boxes) {
            self.how = LOAD;
        }
        if let Some(rule) = &p.load_rule {
            self.take(rule);
        }
        Ok(Flow::Continue)
    }

    fn held(&self) -> Vec<SelItem> {
        match self.picks() {
            true => held(&self.components),
            false => Vec::new(),
        }
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let mut out = vec![row(
            HOW,
            FieldValue::Choice {
                options: HOWS,
                selected: self.how,
            },
        )];
        if self.how < ALL {
            out.push(slot(COMPONENTS, &self.components, true));
        }
        if self.how == RULE {
            out.push(row(NAME, FieldValue::Edit));
            out.push(row(BY_SIZE, FieldValue::Bool(self.size.0)));
            if self.size.0 {
                out.push(row(SIZE, FieldValue::Length(self.size.1)));
            }
            out.push(row(BY_NEAR, FieldValue::Bool(self.near.0)));
            if self.near.0 {
                out.push(slot(NEAR, &self.components, true));
                out.push(row(DISTANCE, FieldValue::Length(self.near.1)));
            }
            out.push(row(BY_MOST, FieldValue::Bool(self.most.0)));
            if self.most.0 {
                out.push(row(
                    MOST,
                    FieldValue::Integer {
                        value: self.most.1,
                        min: 1,
                        max: MANY,
                    },
                ));
            }
        }
        out.push(row(COUNT, FieldValue::Count(self.count)));
        out
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match key {
            NAME => self.name.clone(),
            _ => String::new(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == NAME {
            self.name = text.trim().to_owned();
        }
        Ok(())
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (HOW, FieldValue::Choice { selected, .. }) if selected < HOWS.len() => {
                self.how = selected;
                if selected == RULE && self.components.is_empty() {
                    self.components.clone_from(&self.near_of);
                }
            }
            (COMPONENTS | NEAR, FieldValue::Slot { filled: None, .. }) => self.components.clear(),
            (BY_SIZE, FieldValue::Bool(on)) => self.size.0 = on,
            (SIZE, FieldValue::Length(v)) => self.size.1 = v,
            (BY_NEAR, FieldValue::Bool(on)) => self.near.0 = on,
            (DISTANCE, FieldValue::Length(v)) => self.near.1 = v,
            (BY_MOST, FieldValue::Bool(on)) => self.most.0 = on,
            (MOST, FieldValue::Integer { value, .. }) => self.most.1 = value.clamp(1, MANY),
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let Some(c) = picked(cx, item) {
            toggle(&mut self.components, c);
        }
        Flow::Continue
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.how < ALL && self.components.is_empty() {
            return Err("err_asm_loading_none");
        }
        if self.how == RULE && self.near.0 && self.components.is_empty() {
            return Err("err_asm_loading_near_none");
        }
        let list = self.components.clone();
        cx.constraints.loading = Some(match self.how {
            UNLOAD => Loading::Unload(list),
            LOAD => Loading::Load(list),
            ALL => Loading::All,
            _ => Loading::Rule(self.rule()),
        });
        Ok(Flow::Finish)
    }
}

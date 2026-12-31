// SPDX-License-Identifier: AGPL-3.0-or-later
//! Group: features of one body or geometrical set under one row of the tree.
//! With exactly the members of a group selected it edits that group.

use super::{dialog, row, shown, toggle};
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::doc::FeatureId;
use crate::i18n::{tr, Lang};

#[derive(Default)]
pub struct Group {
    /// The group being edited; `None` for a new one.
    id: Option<u32>,
    name: String,
    items: Vec<SelItem>,
    shown: Option<Pick>,
    /// Whether OK can make it, as of the last update.
    state: Option<&'static str>,
}

impl Group {
    pub fn new() -> Self {
        Self::default()
    }

    fn features(&self, cx: &Cx) -> Vec<FeatureId> {
        let ids: Vec<FeatureId> = self
            .items
            .iter()
            .filter_map(|i| match i {
                SelItem::Feature(f) => Some(*f),
                _ => None,
            })
            .collect();
        cx.doc.groupable(&ids)
    }
}

impl Command for Group {
    fn id(&self) -> &'static str {
        "group"
    }

    fn prompt(&self) -> &'static str {
        if self.items.is_empty() {
            "prompt_group"
        } else {
            "prompt_group_ok"
        }
    }

    fn request(&self) -> Request {
        dialog(Some(SelFilter::TreeNode))
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let selected: Vec<FeatureId> = cx.selected_features().collect();
        let organisation = &cx.doc.state.organisation;
        let edited = organisation.groups.iter().find(|g| {
            let members = cx.doc.group_members(g.id);
            !members.is_empty()
                && members.len() == selected.len()
                && members.iter().all(|m| selected.contains(m))
        });
        self.id = edited.map(|g| g.id);
        self.name = edited.map_or_else(|| organisation.next_group_name(), |g| g.name.clone());
        Ok(Flow::Continue)
    }

    fn held(&self) -> Vec<SelItem> {
        self.items.clone()
    }

    fn holds_pick(&self) -> bool {
        true
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = vec![
            row("f_group_name", FieldValue::Edit),
            row(
                "f_group_members",
                FieldValue::Slot {
                    filled: self.shown,
                    active: true,
                },
            ),
        ];
        if self.state.is_some() && !self.items.is_empty() {
            rows.push(row("f_group_state", FieldValue::Text));
        }
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            "f_group_name" => self.name.clone(),
            "f_group_state" => self.state.map_or_else(String::new, |k| tr(lang, k).into()),
            _ => String::new(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == "f_group_name" {
            if text.trim().is_empty() {
                return Err("err_organise_name");
            }
            self.name = text.trim().to_owned();
        }
        Ok(())
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let ("f_group_members", FieldValue::Slot { filled: None, .. }) = (key, value) {
            self.items.clear();
        }
    }

    fn pick(&mut self, _cx: &mut Cx, item: &SelItem) -> Flow {
        // A face stands for the feature that made it.
        let item = match item {
            SelItem::Sub { feature, .. } => SelItem::Feature(*feature),
            other => other.clone(),
        };
        toggle(&mut self.items, &item);
        Flow::Continue
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.items
            .retain(|i| matches!(i, SelItem::Feature(f) if cx.doc.feature(*f).is_some()));
        self.shown = shown(cx, &self.items);
        self.state = cx.doc.can_group(&self.features(cx)).err();
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.state.map_or(Ok(()), Err))
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let members = self.features(cx);
        cx.doc.can_group(&members)?;
        cx.doc.checkpoint();
        let organisation = &mut cx.doc.state.organisation;
        match self.id {
            Some(id) => organisation.change_group(id, &self.name, members.clone()),
            None => {
                organisation.add_group(&self.name, members.clone());
            }
        }
        cx.selection = members.into_iter().map(SelItem::Feature).collect();
        Ok(Flow::Finish)
    }
}

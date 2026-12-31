// SPDX-License-Identifier: AGPL-3.0-or-later
//! Selection Sets: selections kept by name with the document. Opened with
//! objects selected it offers a new set of them, so that OK alone keeps the
//! selection; the list selects, changes and deletes the sets there are.

use super::{dialog, row, shown, toggle};
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, ListRow, Pick, Request, SelFilter, SelItem,
};
use crate::i18n::{tr, Lang};
use crate::organisation::{SelectionSet, SetItem};

#[derive(Default)]
pub struct SelectionSets {
    /// The sets as OK writes them.
    sets: Vec<SelectionSet>,
    chosen: Option<usize>,
    shown: Option<Pick>,
}

impl SelectionSets {
    pub fn new() -> Self {
        Self::default()
    }

    fn set(&self) -> Option<&SelectionSet> {
        self.sets.get(self.chosen?)
    }

    fn items(&self) -> Vec<SelItem> {
        self.set()
            .map_or_else(Vec::new, |s| s.items.iter().map(SetItem::item).collect())
    }

    fn write(&mut self, items: &[SelItem]) {
        if let Some(set) = self.chosen.and_then(|i| self.sets.get_mut(i)) {
            set.items = items.iter().filter_map(SetItem::of).collect();
        }
    }

    /// Adds an empty set with a free name and chooses it.
    fn add(&mut self) {
        let organisation = crate::organisation::Organisation {
            sets: self.sets.clone(),
            ..Default::default()
        };
        self.sets.push(SelectionSet {
            name: organisation.next_set_name(),
            items: Vec::new(),
        });
        self.chosen = Some(self.sets.len() - 1);
    }

    fn store(&self, cx: &mut Cx) {
        if cx.doc.state.organisation.sets != self.sets {
            cx.doc.checkpoint();
            cx.doc.state.organisation.sets = self.sets.clone();
        }
    }
}

impl Command for SelectionSets {
    fn id(&self) -> &'static str {
        "selection_sets"
    }

    fn prompt(&self) -> &'static str {
        "prompt_selection_sets"
    }

    fn request(&self) -> Request {
        dialog(Some(SelFilter::Selectable))
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.sets = cx.doc.state.organisation.sets.clone();
        if cx.selection.iter().any(|i| SetItem::of(i).is_some()) {
            // The selection is offered to the box next.
            self.add();
        } else {
            self.chosen = (!self.sets.is_empty()).then_some(0);
        }
        Ok(Flow::Continue)
    }

    fn held(&self) -> Vec<SelItem> {
        self.items()
    }

    fn holds_pick(&self) -> bool {
        true
    }

    fn fields(&self) -> Vec<Field> {
        let any = self.chosen.is_some();
        let mut rows = vec![
            row(
                "f_sets_list",
                FieldValue::List {
                    rows: self.sets.len(),
                    selected: self.chosen,
                },
            ),
            row("f_sets_new", FieldValue::Button { enabled: true }),
        ];
        if any {
            rows.extend([
                row("f_sets_name", FieldValue::Edit),
                row(
                    "f_sets_objects",
                    FieldValue::Slot {
                        filled: self.shown,
                        active: true,
                    },
                ),
                row(
                    "f_sets_select",
                    FieldValue::Button {
                        enabled: self.set().is_some_and(|s| !s.items.is_empty()),
                    },
                ),
                row("f_sets_delete", FieldValue::Button { enabled: true }),
            ]);
        }
        rows
    }

    fn rows(&self, _key: &str) -> Vec<ListRow> {
        self.sets
            .iter()
            .map(|s| ListRow {
                key: "",
                items: Vec::new(),
                text: Some(format!("{} ({})", s.name, s.items.len())),
            })
            .collect()
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, at: Option<usize>) {
        if key == "f_sets_list" {
            self.chosen = at.filter(|&i| i < self.sets.len());
        }
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            "f_sets_name" => self.set().map_or_else(String::new, |s| s.name.clone()),
            _ => tr(lang, key).to_owned(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        let (Some(at), "f_sets_name") = (self.chosen, key) else {
            return Ok(());
        };
        let name = text.trim();
        if name.is_empty() {
            return Err("err_organise_name");
        }
        let taken = |(i, s): (usize, &SelectionSet)| {
            i != at && s.name.to_lowercase() == name.to_lowercase()
        };
        if self.sets.iter().enumerate().any(taken) {
            return Err("err_organise_taken");
        }
        self.sets[at].name = name.to_owned();
        Ok(())
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let ("f_sets_objects", FieldValue::Slot { filled: None, .. }) = (key, value) {
            self.write(&[]);
        }
    }

    fn pick(&mut self, _cx: &mut Cx, item: &SelItem) -> Flow {
        if self.chosen.is_none() {
            self.add();
        }
        let mut items = self.items();
        toggle(&mut items, item);
        self.write(&items);
        Flow::Continue
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            "f_sets_new" => self.add(),
            "f_sets_delete" => {
                if let Some(at) = self.chosen {
                    self.sets.remove(at);
                    self.chosen = (!self.sets.is_empty()).then(|| at.min(self.sets.len() - 1));
                }
            }
            "f_sets_select" => {
                let items = self.items();
                self.store(cx);
                cx.selection = items;
                return Ok(Flow::Finish);
            }
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.shown = shown(cx, &self.items());
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.store(cx);
        Ok(Flow::Finish)
    }
}

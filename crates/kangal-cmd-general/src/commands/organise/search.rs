// SPDX-License-Identifier: AGPL-3.0-or-later
//! Search: finds objects by name and by conditions joined with and / or, and
//! selects, hides, shows or keeps them. The box takes a bare word as well as
//! a whole condition (`selecting::query`); the rows under More conditions
//! add the common ones without writing them.

use super::{dialog, row};
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, ListRow, Pick, Request, SelItem,
};
use crate::i18n::{tr, Lang};
use crate::organisation::{SavedSearch, SetItem};
use crate::selecting::query::{self, quoted, KINDS};

const KIND_OPTIONS: &[&str] = &[
    KINDS[0].0, KINDS[1].0, KINDS[2].0, KINDS[3].0, KINDS[4].0, KINDS[5].0, KINDS[6].0, KINDS[7].0,
    KINDS[8].0,
];
const COLOUR_OPTIONS: &[&str] = &[
    "search_any_colour",
    "gp_black",
    "gp_white",
    "gp_grey",
    "gp_red",
    "gp_orange",
    "gp_yellow",
    "gp_green",
    "gp_cyan",
    "gp_blue",
    "gp_purple",
];
const SEEN_OPTIONS: &[&str] = &["search_any_seen", "search_shown", "search_hidden"];
const JOIN_OPTIONS: &[&str] = &["search_all", "search_one"];
const DO_OPTIONS: &[&str] = &[
    "search_do_select",
    "search_do_add",
    "search_do_show",
    "search_do_hide",
    "search_do_set",
];

pub struct Search {
    text: String,
    kind: usize,
    colour: usize,
    seen: usize,
    /// A condition on a parameter: `Radius < 5`.
    value: String,
    join: usize,
    action: usize,
    found: Vec<SelItem>,
    names: Vec<Option<Pick>>,
    /// Why the condition cannot be read.
    error: Option<&'static str>,
    saved: Vec<SavedSearch>,
    chosen: Option<usize>,
    name: String,
}

impl Search {
    pub fn new(cx: &Cx) -> Self {
        Search {
            text: cx.selecting.last_search.clone(),
            kind: 0,
            colour: 0,
            seen: 0,
            value: String::new(),
            join: 0,
            action: 0,
            found: Vec::new(),
            names: Vec::new(),
            error: None,
            saved: cx.doc.state.organisation.searches.clone(),
            chosen: None,
            name: cx.doc.state.organisation.next_search_name(),
        }
    }

    /// The whole condition as text: what is written and the rows.
    fn condition(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if !self.text.trim().is_empty() {
            parts.push(self.text.trim().to_owned());
        }
        if self.kind > 0 {
            parts.push(format!("kind={}", KINDS[self.kind].1));
        }
        if self.colour > 0 {
            let word = COLOUR_OPTIONS[self.colour].trim_start_matches("gp_");
            parts.push(format!("colour={}", quoted(word)));
        }
        match self.seen {
            1 => parts.push("visible=yes".into()),
            2 => parts.push("visible=no".into()),
            _ => {}
        }
        if !self.value.trim().is_empty() {
            parts.push(self.value.trim().to_owned());
        }
        if parts.len() == 1 {
            return parts.remove(0);
        }
        parts
            .iter()
            .map(|p| format!("({p})"))
            .collect::<Vec<_>>()
            .join(if self.join == 0 { " and " } else { " or " })
    }

    /// The condition as one text; the rows are empty again.
    fn take_rows(&mut self, text: String) {
        self.text = text;
        (self.kind, self.colour, self.seen) = (0, 0, 0);
        self.value.clear();
    }
}

impl Command for Search {
    fn id(&self) -> &'static str {
        "search"
    }

    fn prompt(&self) -> &'static str {
        "prompt_search"
    }

    fn request(&self) -> Request {
        dialog(None)
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.field_focus = Some("f_search_text");
        Ok(Flow::Continue)
    }

    /// Enter in the search box shows what it finds; it does not close.
    fn enter_closes(&self) -> bool {
        false
    }

    /// What was found is lit in the view and the tree.
    fn held(&self) -> Vec<SelItem> {
        if self.condition().is_empty() {
            Vec::new()
        } else {
            self.found.clone()
        }
    }

    fn fields(&self) -> Vec<Field> {
        let choice = |options, selected| FieldValue::Choice { options, selected };
        vec![
            row("f_search_text", FieldValue::Edit),
            row("f_search_note", FieldValue::Text),
            row(
                "f_search_found",
                FieldValue::List {
                    rows: self.found.len(),
                    selected: None,
                },
            ),
            row("f_search_do", choice(DO_OPTIONS, self.action)),
            more_heading(),
            row("f_search_kind", choice(KIND_OPTIONS, self.kind)),
            row("f_search_colour", choice(COLOUR_OPTIONS, self.colour)),
            row("f_search_seen", choice(SEEN_OPTIONS, self.seen)),
            row("f_search_value", FieldValue::Edit),
            row("f_search_join", choice(JOIN_OPTIONS, self.join)),
            row(
                "f_search_saved",
                FieldValue::List {
                    rows: self.saved.len(),
                    selected: self.chosen,
                },
            ),
            row("f_search_name", FieldValue::Edit),
            row(
                "f_search_save",
                FieldValue::Button {
                    enabled: self.error.is_none() && !self.condition().is_empty(),
                },
            ),
            row(
                "f_search_forget",
                FieldValue::Button {
                    enabled: self.chosen.is_some(),
                },
            ),
        ]
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            "f_search_text" => self.text.clone(),
            "f_search_value" => self.value.clone(),
            "f_search_name" => self.name.clone(),
            "f_search_note" => match self.error {
                Some(why) => tr(lang, why).to_owned(),
                None => {
                    let count = match self.found.len() {
                        1 => "search_count_one",
                        _ => "search_count",
                    };
                    tr(lang, count).replacen("{}", &self.found.len().to_string(), 1)
                }
            },
            _ => String::new(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        match key {
            "f_search_text" => self.text = text.to_owned(),
            "f_search_value" => self.value = text.to_owned(),
            "f_search_name" if text.trim().is_empty() => return Err("err_organise_name"),
            "f_search_name" => self.name = text.trim().to_owned(),
            _ => {}
        }
        Ok(())
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (_, FieldValue::Choice { selected, .. }) => {
                let (at, options) = match key {
                    "f_search_kind" => (&mut self.kind, KIND_OPTIONS),
                    "f_search_colour" => (&mut self.colour, COLOUR_OPTIONS),
                    "f_search_seen" => (&mut self.seen, SEEN_OPTIONS),
                    "f_search_join" => (&mut self.join, JOIN_OPTIONS),
                    "f_search_do" => (&mut self.action, DO_OPTIONS),
                    _ => return,
                };
                *at = selected.min(options.len() - 1);
            }
            _ => {}
        }
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key == "f_search_saved" {
            return self
                .saved
                .iter()
                .map(|s| ListRow {
                    key: "",
                    items: Vec::new(),
                    text: Some(format!("{}: {}", s.name, s.text)),
                })
                .collect();
        }
        self.names
            .iter()
            .map(|n| ListRow {
                key: "search_row",
                items: n.iter().copied().collect(),
                text: None,
            })
            .collect()
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, at: Option<usize>) {
        match key {
            // A row of what was found: the tree goes to it.
            "f_search_found" => {
                if let Some(SelItem::Feature(f)) = at.and_then(|i| self.found.get(i)) {
                    cx.tree_focus = Some(*f);
                }
            }
            "f_search_saved" => {
                self.chosen = at.filter(|&i| i < self.saved.len());
                if let Some(s) = self.chosen.and_then(|i| self.saved.get(i)).cloned() {
                    self.take_rows(s.text);
                    self.name = s.name;
                }
            }
            _ => {}
        }
    }

    /// Save and Forget change the document at once: the dialog is a search,
    /// not a form, and Cancel must not lose a search that was kept.
    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            "f_search_save" => {
                let text = self.condition();
                query::parse(&text).map_err(|e| e.key)?;
                cx.doc.checkpoint();
                cx.doc.state.organisation.put_search(&self.name, &text);
            }
            "f_search_forget" => {
                if let Some(s) = self.chosen.take().and_then(|i| self.saved.get(i)) {
                    cx.doc.checkpoint();
                    let name = s.name.clone();
                    cx.doc
                        .state
                        .organisation
                        .searches
                        .retain(|s| s.name != name);
                }
            }
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.saved = cx.doc.state.organisation.searches.clone();
        self.chosen = self.chosen.filter(|&i| i < self.saved.len());
        let (found, error) = match query::parse(&self.condition()) {
            Ok(cond) => (query::find(cx, &cond), None),
            Err(e) => (Vec::new(), Some(e.key)),
        };
        self.found = found;
        self.error = error;
        self.names = self
            .found
            .iter()
            .map(|i| match i {
                // `pick_name` knows a component by its id as well.
                SelItem::Feature(f) => Some(Pick::Feature(*f)),
                _ => None,
            })
            .collect();
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(match self.error {
            Some(why) => Err(why),
            None if self.found.is_empty() => Err("err_search_nothing"),
            None => Ok(()),
        })
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.sync(cx);
        self.ok_ready().unwrap_or(Ok(()))?;
        cx.selecting.last_search = self.condition();
        let found = std::mem::take(&mut self.found);
        match self.action {
            0 => cx.selection = found,
            1 => {
                for item in found {
                    if !cx.selection.contains(&item) {
                        cx.selection.push(item);
                    }
                }
            }
            4 => {
                if cx.doc.is_product() {
                    return Err("err_search_product_set");
                }
                let name = cx.doc.state.organisation.next_set_name();
                cx.doc.checkpoint();
                let items = found.iter().filter_map(SetItem::of).collect();
                cx.doc.state.organisation.put_set(&name, items);
                cx.note = Some(("note_search_set", name));
            }
            show_or_hide => set_hidden(cx, &found, show_or_hide == 3),
        }
        Ok(Flow::Finish)
    }
}

/// Hides or shows what was found, one undo step.
fn set_hidden(cx: &mut Cx, found: &[SelItem], hidden: bool) {
    let ids: Vec<_> = found
        .iter()
        .filter_map(|i| match i {
            SelItem::Feature(f) => Some(*f),
            _ => None,
        })
        .collect();
    cx.doc.checkpoint();
    if cx.doc.is_product() {
        if let Some(p) = cx.doc.product_mut() {
            for id in ids {
                if let Some(c) = p.component_mut(crate::product::component_of(id)) {
                    c.hidden = hidden;
                }
            }
        }
        return;
    }
    for id in ids {
        // A pad is shown through its body.
        let solid = cx
            .doc
            .feature(id)
            .is_some_and(|f| f.kind.is_solid_feature());
        let id = match cx.doc.body_of(id).filter(|_| solid) {
            Some(body) => cx.build.home(body),
            None => id,
        };
        if let Some(f) = cx.doc.feature_mut(id) {
            f.hidden = hidden;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graphics::STANDARD_COLOURS;

    #[test]
    fn the_colours_offered_are_the_standard_ones() {
        let standard: Vec<&str> = STANDARD_COLOURS.iter().map(|c| c.0).collect();
        assert_eq!(COLOUR_OPTIONS[1..], standard[..]);
    }
}

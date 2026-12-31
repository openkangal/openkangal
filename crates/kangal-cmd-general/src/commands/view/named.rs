// SPDX-License-Identifier: AGPL-3.0-or-later
//! Named Views: the views kept with the document (docs/design/
//! view-display.md, "Named views"). A click on a row takes that view. Every
//! change is a step of its own in Undo.

use super::row;
use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request, ViewRequest};
use crate::i18n::Lang;
use crate::named_views::{free_name, Arrangement, Brings, NamedView};

const LIST: &str = "nv_list";
const NAME: &str = "nv_name";
const ADD: &str = "nv_add";
const UPDATE: &str = "nv_update";
const DELETE: &str = "nv_delete";
const NOTE: &str = "nv_note";
const BRINGS: &str = "nv_brings";
const PLACES: &str = "nv_places";

/// What a view brings back; the places only in a product.
pub const BRING: &[&str] = &["nv_all", "nv_view", "nv_cut", "nv_places_only"];
const BRING_PART: &[&str] = &["nv_all", "nv_view", "nv_cut"];
const BRINGS_BACK: [Option<Brings>; 4] = [
    None,
    Some(Brings::View),
    Some(Brings::Cut),
    Some(Brings::Places),
];

#[derive(Default)]
pub struct NamedViews {
    /// What the selected view, or the next one, brings back.
    brings: Option<Brings>,
    /// The names of the document's views, as of the last update.
    names: Vec<String>,
    selected: Option<usize>,
    /// The name the next view gets, when the user typed one.
    proposed: Option<String>,
    free: String,
    read_only: bool,
    /// The document's file has no place for views (an analysis): they last
    /// until it is closed.
    unstored: bool,
    /// In a product: the views added from now on keep the places of the
    /// components.
    places: Option<bool>,
}

impl NamedViews {
    pub fn new(cx: &Cx) -> Self {
        let mut c = NamedViews::default();
        c.read(cx);
        c
    }

    fn read(&mut self, cx: &Cx) {
        let views = &cx.doc.state.views;
        self.names = views.iter().map(|v| v.name.clone()).collect();
        self.free = free_name(views);
        self.selected = self.selected.filter(|i| *i < self.names.len());
        self.read_only = cx.read_only.is_some();
        self.unstored = cx.doc.is_analysis();
        self.places = (cx.doc.product()).map(|_| self.places.unwrap_or(false));
    }

    /// The view as it is now, under `name`.
    fn now(&self, cx: &Cx, name: String) -> Result<NamedView, &'static str> {
        let camera = cx.camera.ok_or("err_view_no_camera")?;
        let mut view = NamedView::new(name, &camera, &cx.view.section);
        view.brings = self.brings;
        if self.places == Some(true) {
            view.arrangement = cx.doc.product().map(Arrangement::of);
        }
        Ok(view)
    }

    /// Puts the components where view `i` has them, one undo step.
    fn arrange(cx: &mut Cx, arrangement: &Arrangement) {
        let Some(mut p) = cx.doc.product().cloned() else {
            return;
        };
        if cx.read_only.is_some() || !arrangement.apply(&mut p) {
            return;
        }
        cx.doc.checkpoint();
        if let Some(now) = cx.doc.product_mut() {
            *now = p;
        }
        crate::asm_constraint::refresh(cx);
    }

    fn change(&mut self, cx: &mut Cx, f: impl FnOnce(&mut Vec<NamedView>)) {
        cx.doc.checkpoint();
        f(&mut cx.doc.state.views);
        self.read(cx);
    }
}

impl Command for NamedViews {
    fn id(&self) -> &'static str {
        "view_named"
    }

    fn prompt(&self) -> &'static str {
        "prompt_view_named"
    }

    /// The changes are made already: Enter takes a typed name.
    fn enter_closes(&self) -> bool {
        false
    }

    fn request(&self) -> Request {
        Request {
            dialog: true,
            ..Default::default()
        }
    }

    fn fields(&self) -> Vec<Field> {
        let edits = !self.read_only;
        let one = edits && self.selected.is_some();
        let mut out = vec![
            row(
                LIST,
                FieldValue::List {
                    rows: self.names.len(),
                    selected: self.selected,
                },
            ),
            row(NAME, FieldValue::Edit),
            row(ADD, FieldValue::Button { enabled: edits }),
            row(UPDATE, FieldValue::Button { enabled: one }),
            row(DELETE, FieldValue::Button { enabled: one }),
        ];
        if let Some(places) = self.places {
            out.insert(2, row(PLACES, FieldValue::Bool(places)));
        }
        let options = if self.places.is_some() {
            BRING
        } else {
            BRING_PART
        };
        let selected = BRINGS_BACK.iter().position(|b| *b == self.brings);
        let selected = selected.filter(|s| *s < options.len()).unwrap_or(0);
        out.push(row(BRINGS, FieldValue::Choice { options, selected }));
        if self.unstored {
            out.push(row(NOTE, FieldValue::Info("nv_not_stored")));
        }
        out
    }

    fn rows(&self, _key: &str) -> Vec<ListRow> {
        (self.names.iter())
            .map(|name| ListRow {
                key: "",
                items: Vec::new(),
                text: Some(name.clone()),
            })
            .collect()
    }

    /// What it brings back is a setting of the selected view, changed at once.
    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        match (key, value) {
            (PLACES, FieldValue::Bool(on)) => self.places = Some(on),
            (BRINGS, FieldValue::Choice { selected, .. }) => {
                let brings = BRINGS_BACK.get(selected).copied().flatten();
                self.brings = brings;
                if let Some(i) = self.selected.filter(|_| !self.read_only) {
                    self.change(cx, |views| views[i].brings = brings);
                }
            }
            _ => {}
        }
    }

    fn select_row(&mut self, cx: &mut Cx, _key: &str, row: Option<usize>) {
        self.selected = row.filter(|i| *i < self.names.len());
        self.proposed = None;
        let view = self.selected.and_then(|i| cx.doc.state.views.get(i));
        let Some(view) = view.cloned() else {
            return;
        };
        self.brings = view.brings;
        let only = |one: Brings| view.brings.is_none_or(|b| b == one);
        if let Some(arrangement) = view.arrangement.as_ref().filter(|_| only(Brings::Places)) {
            Self::arrange(cx, arrangement);
        }
        if self.places.is_some() {
            self.places = Some(view.arrangement.is_some());
        }
        if only(Brings::Cut) {
            match view.section(cx.view.section) {
                Some(section) => cx.view.section = section,
                // Kept without one, for its section alone: none.
                None if view.brings.is_some() => cx.view.section.on = false,
                None => {}
            }
        }
        if let Some(camera) = view.camera().filter(|_| only(Brings::View)) {
            cx.display.perspective = camera.perspective;
            cx.request_view(ViewRequest::Camera(camera));
        }
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        if key != NAME {
            return String::new();
        }
        (self.proposed.clone())
            .or_else(|| self.selected.and_then(|i| self.names.get(i).cloned()))
            .unwrap_or_else(|| self.free.clone())
    }

    /// With a view selected the name is its new one, else that of the next
    /// view.
    fn set_text(&mut self, cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        let name = text.trim();
        if key != NAME || self.read_only {
            return Ok(());
        }
        if name.is_empty() {
            return Err("err_view_name_empty");
        }
        let own = self.selected.and_then(|i| self.names.get(i));
        if own.is_some_and(|n| n == name) {
            return Ok(());
        }
        if self.names.iter().any(|n| n == name) {
            return Err("err_view_name_taken");
        }
        match self.selected {
            Some(i) => self.change(cx, |views| views[i].name = name.to_owned()),
            None => self.proposed = Some(name.to_owned()),
        }
        Ok(())
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if self.read_only {
            return Ok(Flow::Continue);
        }
        match (key, self.selected) {
            (ADD, _) => {
                let name = self.proposed.clone().unwrap_or_else(|| self.free.clone());
                let view = self.now(cx, name)?;
                self.proposed = None;
                // None selected: the next name typed is for the next view.
                self.selected = None;
                self.change(cx, |views| views.push(view));
            }
            (UPDATE, Some(i)) => {
                let view = self.now(cx, self.names[i].clone())?;
                self.change(cx, |views| views[i] = view);
            }
            (DELETE, Some(i)) => {
                self.selected = None;
                self.change(cx, |views| {
                    views.remove(i);
                });
            }
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.read(cx);
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! Offered Elements (docs/design/in-context.md): faces, edges, vertices and
//! reference elements of the part with a name for others. A link that took one
//! finds it by that name, also in another part put in the place of this one.

use crate::command::{
    Command, Cx, Field, FieldValue, Flow, ListRow, Pick, Request, SelFilter, SelItem,
};
use crate::doc::FeatureId;
use crate::i18n::{tr, Lang};
use crate::in_context::Offers;
use crate::naming::SubName;

const ELEMENT: &str = "f_offers_element";
const NAME: &str = "f_offers_name";
const ADD: &str = "f_offers_add";
const LIST: &str = "f_offers_list";
const NOTE: &str = "f_offers_note";
const REMOVE: &str = "f_offers_remove";
const ONLY: &str = "f_offers_only";

/// The dialog.
pub struct OfferedElementsCommand {
    offers: Offers,
    /// What is offered next.
    element: Option<(FeatureId, Option<SubName>)>,
    shown: Option<Pick>,
    name: String,
    selected: Option<usize>,
    /// Which offers no longer name anything, in the order of the list.
    lost: Vec<bool>,
    lang: Lang,
}

impl OfferedElementsCommand {
    pub fn new(cx: &Cx) -> Self {
        OfferedElementsCommand {
            offers: cx.doc.state.offers.clone(),
            element: None,
            shown: None,
            name: String::new(),
            selected: None,
            lost: Vec::new(),
            lang: cx.options.language,
        }
    }

    /// Does the part still have what `offer` names?
    fn is_there(cx: &Cx, feature: FeatureId, element: Option<&SubName>) -> bool {
        match element {
            None => cx.doc.feature(feature).is_some(),
            Some(name) => {
                let shape = cx.build.shape(feature);
                shape.is_some_and(|s| s.resolve(name).is_ok())
            }
        }
    }

    fn follow(&mut self, cx: &mut Cx) {
        let there =
            |o: &crate::in_context::Offer| !Self::is_there(cx, o.feature, o.element.as_ref());
        self.lost = self.offers.list.iter().map(there).collect();
        let row = self.selected.and_then(|i| self.offers.list.get(i));
        let row = row.map(|o| (o.feature, o.element.clone()));
        let item = self
            .element
            .clone()
            .or(row)
            .map(|(feature, element)| match element {
                Some(name) => SelItem::Sub { feature, name },
                None => SelItem::Feature(feature),
            });
        cx.selection = item.into_iter().collect();
    }

    fn add(&mut self) -> Result<(), &'static str> {
        let (feature, element) = self.element.clone().ok_or("err_offers_no_element")?;
        if self.name.trim().is_empty() {
            return Err("err_offers_no_name");
        }
        if self.offers.of(feature, element.as_ref()).is_some() {
            return Err("err_offers_twice");
        }
        if !self.offers.add(&self.name, feature, element) {
            return Err("err_offers_name_taken");
        }
        (self.element, self.shown) = (None, None);
        self.name.clear();
        self.selected = Some(self.offers.list.len() - 1);
        Ok(())
    }
}

impl Command for OfferedElementsCommand {
    fn id(&self) -> &'static str {
        "offered_elements"
    }

    fn prompt(&self) -> &'static str {
        "prompt_offered_elements"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Selectable),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.follow(cx);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = Vec::new();
        let mut push = |key, value| out.push(Field { key, value });
        let slot = FieldValue::Slot {
            filled: self.shown,
            active: true,
        };
        push(ELEMENT, slot);
        push(NAME, FieldValue::Edit);
        let enabled = self.element.is_some();
        push(ADD, FieldValue::Button { enabled });
        let (rows, selected) = (self.offers.list.len(), self.selected);
        push(LIST, FieldValue::List { rows, selected });
        if selected.is_some() {
            push(NOTE, FieldValue::Edit);
            push(REMOVE, FieldValue::Button { enabled: true });
        }
        push(ONLY, FieldValue::Bool(self.offers.only));
        out
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        let row = self.selected.and_then(|i| self.offers.list.get(i));
        match key {
            NAME => self.name.clone(),
            NOTE => row.map(|o| o.note.clone()).unwrap_or_default(),
            _ => String::new(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        match key {
            NAME => self.name = text.to_owned(),
            NOTE => {
                let row = self.selected.and_then(|i| self.offers.list.get_mut(i));
                if let Some(offer) = row {
                    offer.note = text.trim().to_owned();
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key != LIST {
            return Vec::new();
        }
        let row = |(i, o): (usize, &crate::in_context::Offer)| {
            let mut text = o.name.clone();
            if !o.note.is_empty() {
                text.push_str(": ");
                text.push_str(&o.note);
            }
            if self.lost.get(i).copied().unwrap_or(false) {
                text.push_str(" (");
                text.push_str(tr(self.lang, "offers_lost"));
                text.push(')');
            }
            ListRow::plain(text)
        };
        self.offers.list.iter().enumerate().map(row).collect()
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == LIST {
            self.selected = row.filter(|r| *r < self.offers.list.len());
            self.follow(cx);
        }
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        match value {
            FieldValue::Bool(on) if key == ONLY => self.offers.only = on,
            FieldValue::Slot { filled: None, .. } if key == ELEMENT => {
                (self.element, self.shown) = (None, None);
            }
            _ => {}
        }
        self.follow(cx);
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        let done = match key {
            ADD => self.add(),
            REMOVE => {
                if let Some(i) = self.selected.take() {
                    self.offers.list.remove(i);
                }
                Ok(())
            }
            _ => Ok(()),
        };
        self.follow(cx);
        done.map(|()| Flow::Continue)
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let (element, shown) = match item {
            SelItem::Feature(id) => ((*id, None), Some(Pick::Feature(*id))),
            SelItem::Sub { feature, name } => {
                // Named in the result that holds it, as links name it.
                let home = cx.build.home(*feature);
                let sub = cx.build.shape(home).and_then(|s| s.resolve(name).ok());
                let shown = sub.map(|sub| Pick::Sub(home, sub));
                ((home, Some(name.clone())), shown)
            }
            _ => return Flow::Continue,
        };
        if self.name.trim().is_empty() {
            // A reference element has a name to propose.
            let own = cx.doc.feature(element.0).filter(|_| element.1.is_none());
            self.name = own.map(|f| f.name.clone()).unwrap_or_default();
        }
        (self.element, self.shown) = (Some(element), shown);
        self.selected = None;
        self.follow(cx);
        Flow::Continue
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.element.is_some() && !self.name.trim().is_empty() {
            self.add()?;
        }
        if cx.doc.state.offers != self.offers {
            cx.doc.checkpoint();
            cx.doc.state.offers = self.offers.clone();
        }
        Ok(Flow::Finish)
    }
}

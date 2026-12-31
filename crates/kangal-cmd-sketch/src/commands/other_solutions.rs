// SPDX-License-Identifier: AGPL-3.0-or-later
//! Other Solutions: the other places an element can take with the same
//! constraints, shown one after the other (docs/design/sketch-clashes.md,
//! "Other solutions").

use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::constrain::others;
use crate::doc::FeatureId;
use crate::i18n::Lang;
use crate::sketch::{ElementId, Ref, Sketch, SketchEntity};

const ELEMENT: &str = "os_element";
const PLACE: &str = "os_place";
const NEXT: &str = "os_next";
const BACK: &str = "os_back";

#[derive(Default)]
pub struct OtherSolutions {
    sketch: Option<FeatureId>,
    element: Option<ElementId>,
    found: Vec<Sketch>,
    at: usize,
}

impl OtherSolutions {
    fn take(&mut self, cx: &Cx, element: ElementId) {
        self.at = 0;
        self.element = Some(element);
        let sketch = self.sketch.and_then(|id| cx.doc.sketch(id));
        self.found = sketch.map_or(Vec::new(), |s| others(s, element));
    }
}

fn element_of(item: &SelItem, sketch: FeatureId) -> Option<ElementId> {
    match item {
        SelItem::Element { sketch: s, id } if *s == sketch => Some(*id),
        SelItem::Point { sketch: s, at } if *s == sketch => at.element(),
        _ => None,
    }
}

impl Command for OtherSolutions {
    fn id(&self) -> &'static str {
        "sketch_other_solutions"
    }

    fn prompt(&self) -> &'static str {
        match self.element {
            None => "prompt_other_solutions",
            Some(_) => "prompt_other_solutions_page",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::SketchGeometry),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let id = cx.active_sketch.ok_or("err_no_sketch")?;
        self.sketch = Some(id);
        let first = cx.selection.iter().find_map(|i| element_of(i, id));
        if let Some(element) = first {
            self.take(cx, element);
        }
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let several = self.found.len() > 1;
        vec![
            row(
                ELEMENT,
                FieldValue::Slot {
                    filled: self.element.map(|e| Pick::Sketch(Ref::curve(e))),
                    active: true,
                },
            ),
            row(PLACE, FieldValue::Text),
            row(NEXT, FieldValue::Button { enabled: several }),
            row(BACK, FieldValue::Button { enabled: several }),
        ]
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match (key, self.element, self.found.len()) {
            (PLACE, Some(_), 0) => crate::i18n::tr(lang, "err_other_none").to_owned(),
            (PLACE, Some(_), n) => format!("{} / {n}", self.at + 1),
            _ => String::new(),
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let (ELEMENT, FieldValue::Slot { filled: None, .. }) = (key, value) {
            self.element = None;
            self.found.clear();
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let Some(e) = self.sketch.and_then(|id| element_of(item, id)) {
            self.take(cx, e);
        }
        Flow::Continue
    }

    fn press(&mut self, _cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        let n = self.found.len().max(1);
        match key {
            NEXT => self.at = (self.at + 1) % n,
            BACK => self.at = (self.at + n - 1) % n,
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn rubber(&self) -> Vec<SketchEntity> {
        let shown = self.found.get(self.at);
        shown.map_or(Vec::new(), |s| {
            s.elements.iter().map(|e| e.curve.clone()).collect()
        })
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let id = self.sketch.ok_or("err_no_sketch")?;
        if self.element.is_none() {
            return Err("err_other_choose");
        }
        let chosen = self.found.get(self.at).ok_or("err_other_none")?.clone();
        cx.doc.checkpoint();
        if let Some(s) = cx.doc.sketch_mut(id) {
            *s = chosen;
        }
        cx.selection.clear();
        Ok(Flow::Finish)
    }
}

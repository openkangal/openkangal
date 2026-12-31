// SPDX-License-Identifier: AGPL-3.0-or-later
//! Small Detail (docs/design/small-detail.md): holes, rounds, chamfers,
//! letters, bosses and slivers of the body in work below a size, in a list from
//! which they are taken away together. What it makes are Remove Face features,
//! one for each step: they are looked at and changed as any other.

use super::own_body::{body, not_in_consumed_body, on_own_body};
use super::small_detail::SmallDetail;
use crate::body::Body;
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, ListRow, Request, RowSign, SelFilter, SelItem,
};
use crate::doc::{FeatureId, FeatureKind, RemoveFace};
use crate::i18n::Lang;
use crate::naming::SubName;
use kangal_kernel::geom::Mesh;
use std::sync::Arc;

const NOTE: &str = "f_detail_note";

/// The dialog.
pub struct SmallDetailCommand {
    list: SmallDetail,
    /// The body the list is of.
    input: Option<Arc<Body>>,
    /// The faces that go, for the view.
    held: Vec<SelItem>,
    /// Why the last click was refused.
    refused: Option<&'static str>,
}

impl SmallDetailCommand {
    pub fn new(cx: &Cx) -> Self {
        SmallDetailCommand {
            list: SmallDetail::new(cx.options.reading_format(), cx.options.language),
            input: None,
            held: Vec::new(),
            refused: None,
        }
    }

    /// Looks at the body in work, when it is another than before.
    fn look(&mut self, cx: &Cx) {
        let input = cx.build.input(&cx.doc, None);
        let is_same = match (&self.input, &input) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if is_same {
            return;
        }
        if let Some(body) = &input {
            self.list.look_at((**body).clone(), Vec::new(), None);
        }
        self.input = input;
    }

    fn follow(&mut self, cx: &Cx) {
        let shape = body(cx, None).and_then(|b| cx.build.shape(b));
        self.held = shape.map_or_else(Vec::new, |shape| {
            let names = self.list.faces().into_iter().map(SubName::Face);
            let there = names.filter(|n| shape.resolve(n).is_ok());
            let item = |name| SelItem::Sub {
                feature: shape.owner(&name),
                name,
            };
            there.map(item).collect()
        });
    }
}

impl Command for SmallDetailCommand {
    fn id(&self) -> &'static str {
        "small_detail"
    }

    fn prompt(&self) -> &'static str {
        "prompt_small_detail"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Face),
            point: false,
            dialog: true,
        }
    }

    fn needs_body(&self) -> bool {
        true
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.sync(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.look(cx);
        self.follow(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = Vec::new();
        if self.list.has_body() {
            self.list.push_fields(&mut out);
        }
        if self.refused.is_some() {
            out.push(Field {
                key: NOTE,
                value: FieldValue::Text,
            });
        }
        out
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match self.refused.filter(|_| key == NOTE) {
            Some(why) => crate::i18n::tr(lang, why).to_owned(),
            None => self.list.text(key).unwrap_or_default(),
        }
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        self.list.rows(key).unwrap_or_default()
    }

    fn list_sign(&self, key: &str, row: usize) -> Option<RowSign> {
        self.list.sign(key, row)
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        self.refused = self.list.select_row(key, row).err();
        self.follow(cx);
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        self.refused = None;
        self.list.set_field(key, value);
        self.follow(cx);
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        self.refused = None;
        if let Some(Some(view)) = self.list.press(key) {
            cx.request_view(view);
        }
        self.follow(cx);
        Ok(Flow::Continue)
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let SelItem::Sub { name, feature } = item else {
            return Flow::Continue;
        };
        let SubName::Face(face) = name else {
            return Flow::Continue;
        };
        self.refused = if !on_own_body(cx, None, *feature) {
            Some("err_other_body")
        } else if let Some(failure) = not_in_consumed_body(cx, None, name) {
            Some(failure.key)
        } else {
            match self.list.pick(face) {
                Ok(true) => None,
                Ok(false) => Some("err_detail_no_such"),
                Err(why) => Some(why),
            }
        };
        self.follow(cx);
        Flow::Continue
    }

    fn held(&self) -> Vec<SelItem> {
        self.held.clone()
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.list.preview().cloned()
    }

    fn preview_replaces(&self, cx: &Cx) -> Option<FeatureId> {
        self.list.preview()?;
        body(cx, None)
    }

    fn preview_solid(&self) -> Option<&kangal_kernel::brep::Solid> {
        self.list.preview_solid()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.look(cx);
        if !self.list.has_body() {
            return Err("err_remove_face_no_body");
        }
        if self.list.is_empty() {
            return Err("err_detail_none");
        }
        if self.list.compute() {
            // Said before the dialog closes, with what it is.
            self.follow(cx);
            return Err("err_detail_some_stay");
        }
        let steps = self.list.steps().to_vec();
        if steps.is_empty() {
            return Err("err_detail_stopped");
        }
        cx.doc.checkpoint();
        let mut last = None;
        for faces in steps {
            let kind = FeatureKind::RemoveFace(RemoveFace {
                faces,
                ..RemoveFace::new()
            });
            last = Some(cx.doc.add("RemoveFace", kind));
        }
        if let Some(id) = last {
            cx.select_only(id);
            cx.committed = Some(id);
        }
        Ok(Flow::Finish)
    }
}

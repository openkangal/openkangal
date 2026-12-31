// SPDX-License-Identifier: AGPL-3.0-or-later
//! Insert Body and Define In Work Object (docs/design/features.md §12): two
//! commands without a dialog that finish when they start.

use crate::command::{Command, Cx, Flow, Request, SelItem};

/// Insert -> Body: an empty body after the others, made the In Work Object.
pub struct InsertBody;

impl Command for InsertBody {
    fn id(&self) -> &'static str {
        "insert_body"
    }

    fn prompt(&self) -> &'static str {
        ""
    }

    fn request(&self) -> Request {
        Request::default()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.checkpoint();
        let body = cx.doc.add_body();
        cx.doc.set_in_work(body);
        cx.select_only(body);
        Ok(Flow::Finish)
    }
}

/// Define In Work Object on the selected body, or on a feature of a body
/// (features.md §15): on a feature in the middle of a body, the features
/// after it are not applied and new features go right after it; on the
/// last feature of a body, that body is the In Work Object.
pub struct DefineInWork;

impl Command for DefineInWork {
    fn id(&self) -> &'static str {
        "define_in_work_object"
    }

    fn prompt(&self) -> &'static str {
        ""
    }

    fn request(&self) -> Request {
        Request::default()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let id = cx
            .selection
            .iter()
            .find_map(|s| match s {
                SelItem::Feature(id) => Some(*id),
                _ => None,
            })
            .ok_or("err_in_work_none")?;
        // A body, a feature of one, or a geometrical set (a member of a set
        // stands for the set, features.md §16).
        if cx.doc.container_of(id).is_none() {
            return Err("err_in_work_none");
        }
        let before = cx.doc.state.in_work;
        let mut trial = cx.doc.without_history();
        trial.set_in_work(id);
        if trial.state.in_work != before {
            cx.doc.checkpoint();
            cx.doc.set_in_work(id);
        }
        Ok(Flow::Finish)
    }
}

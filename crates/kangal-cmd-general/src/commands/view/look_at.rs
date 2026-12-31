// SPDX-License-Identifier: AGPL-3.0-or-later
//! Look At: a picked point becomes the middle of the view and of its
//! turning, the direction kept (docs/design/view-display.md, "Camera").

use super::point_of;
use crate::command::{Command, Cx, Flow, Request, SelFilter, SelItem, ViewRequest};

pub struct LookAt;

impl Command for LookAt {
    fn id(&self) -> &'static str {
        "view_look_at"
    }

    fn prompt(&self) -> &'static str {
        "prompt_view_look_at"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Measurable),
            ..Default::default()
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        match point_of(cx, item) {
            Some(p) => {
                cx.request_view(ViewRequest::LookAt(p));
                Flow::Finish
            }
            None => Flow::Continue,
        }
    }
}

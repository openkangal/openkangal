// SPDX-License-Identifier: AGPL-3.0-or-later
//! Other Computers in a browser, which reaches none: it says so.

use crate::command::{Command, Cx, Flow, Request};

#[derive(Default)]
pub struct Computers;

impl Command for Computers {
    fn id(&self) -> &'static str {
        "ana_computers"
    }

    fn prompt(&self) -> &'static str {
        "prompt_computers"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Err("err_computers_none")
    }
}

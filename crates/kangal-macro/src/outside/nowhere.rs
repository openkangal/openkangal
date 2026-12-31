// SPDX-License-Identifier: AGPL-3.0-or-later
//! In a browser there are no other programs.

use super::Answer;
use kangal_core::plugin_script::ScriptCall;
use kangal_core::workspace::Workspace;

pub(crate) enum Poll {
    Waiting,
    Done(Answer),
    Failed(String),
}

pub(crate) struct Outside;

impl Outside {
    pub fn start(_: &Workspace, _: &ScriptCall) -> Result<Outside, String> {
        Err("generators need the program on a computer, not in a browser".into())
    }

    pub fn poll(&mut self) -> Poll {
        Poll::Waiting
    }

    pub fn tell(&self, _: &str) {}

    pub fn says(&self) -> String {
        String::new()
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! A click in a drawing that asks for something which cannot be made: the
//! command goes on, and what is in the way is that click's error
//! (`Command::take_refusal`). A click that hits nothing asks for nothing and
//! stays silent.

use crate::command::Flow;

/// How the command goes on after `made`; why it was refused goes to `refused`.
pub(super) fn after_click(
    refused: &mut Option<&'static str>,
    made: Result<Flow, &'static str>,
) -> Flow {
    made.unwrap_or_else(|why| {
        *refused = Some(why);
        Flow::Continue
    })
}

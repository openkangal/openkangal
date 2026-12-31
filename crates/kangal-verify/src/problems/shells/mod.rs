// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shells and beams (docs/design/shells-and-beams.md).

mod known;
mod plate;
mod portal;

use crate::{Problem, VerifyError};
use kangal_shell::ShellError;

pub(super) fn problems() -> Vec<Problem> {
    vec![
        known::roof(),
        known::pinched_cylinder(),
        known::holed_hemisphere(),
        known::twisted_strip(),
        plate::problem(),
        portal::problem(),
    ]
}

fn failed(e: ShellError) -> VerifyError {
    VerifyError::Engine(e.to_string())
}

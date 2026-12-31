// SPDX-License-Identifier: AGPL-3.0-or-later
//! The kinds of study, one file each. A new kind is a new file and one
//! line in [`BUILTIN`].

mod frequency;
mod static_study;

pub use frequency::{Frequency, DEFAULT_MODES};
pub use static_study::StaticStudy;

use crate::kind::{ConditionRule, Role, StudyKind};

pub const BUILTIN: &[&'static dyn StudyKind] = &[&StaticStudy, &Frequency];

/// A condition that reads no material value.
pub(crate) const fn plain(
    key: &'static str,
    role: Role,
    values: &'static [&'static str],
) -> ConditionRule {
    ConditionRule {
        key,
        role,
        on_support: true,
        values,
        properties: &[],
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a kind of study can give others at all: some of it only once a
//! setting is made (docs/patterns/study-kinds.md).

use super::{StudyKind, Thrown};

impl StudyKind {
    /// The same kind, set so that it gives others all it can: heat of a flow
    /// to its walls, that of leaking insulators, the unbalance a turning body has left. A feed whose
    /// `from` looks at a setting has that setting made here.
    pub fn giving_all(self) -> StudyKind {
        let mut out = self.with_warm_walls();
        if let StudyKind::Impact(hit) = &mut out {
            hit.thrown = hit.thrown.or(Some(Thrown::USUAL));
        }
        if let StudyKind::Form(form) = &mut out {
            *form = form.giving_heat();
        }
        out
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! A copy of a part with its sizes at the middle of their limits, opened
//! beside it (docs/design/middle-sizes.md).

use super::Workspace;
use crate::i18n::tr;
use crate::middle_sizes::{at_middle, toleranced};
use crate::part_number;

impl Workspace {
    /// Opens the copy a dialog asked for. A copy and not another state of the
    /// part: drawings, products and analyses of the part go on with the sizes
    /// that were typed.
    pub(super) fn apply_middle_copy(&mut self) {
        let mut each = self.docs.iter_mut();
        let asked =
            each.find_map(|e| std::mem::take(&mut e.session.cx.chain.copy_at_middle).then_some(e));
        let Some(from) = asked else {
            return;
        };
        let (doc, lang) = (&from.session.cx.doc, from.session.lang);
        let made = at_middle(doc);
        let changed = toleranced(doc).len() - made.left.len();
        let named = |name: &str| tr(lang, "middle_name").replacen("{}", name, 1);
        let mut copy = made.document;
        copy.meta = copy.meta.as_copy();
        copy.state.name = named(&doc.state.name);
        // Two parts of one number would count as one in a list of parts.
        copy.state.properties.part_number = Some(named(&part_number::of(doc)));

        let mut s = self.fresh_session();
        s.load_with_snapshot(copy, None);
        s.cx.doc.mark_unsaved();
        s.cx.note = Some(("note_middle_made", changed.to_string()));
        s.take_note();
        self.insert(s);
    }
}

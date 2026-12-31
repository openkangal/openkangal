// SPDX-License-Identifier: AGPL-3.0-or-later
//! Curves from tables that follow a file (docs/design/table-curve.md, "The
//! file"): what a file says now is compared, and taken when Update asked
//! for it (linked_files.rs).

use crate::doc::{FeatureId, FeatureKind};
use crate::linked_files::text_of;
use crate::session::Session;
use crate::table_curve::{TableCurve, COMMANDS, FILE_ROW};

impl Session {
    fn curves_of_files(&self) -> impl Iterator<Item = (FeatureId, &str, &TableCurve)> {
        let features = self.cx.doc.state.features.iter();
        features.filter_map(|f| match &f.kind {
            FeatureKind::TableCurve(x) => Some((f.id, x.file.as_deref()?, &**x)),
            _ => None,
        })
    }

    /// The front end read `file` (`None`: it cannot be read; its curves keep
    /// their points). One that now differs is told to the user, or taken
    /// over when Update asked.
    pub(crate) fn curve_file(&mut self, file: &str, bytes: Option<&[u8]>) {
        if !self.curves_of_files().any(|c| c.1 == file) {
            return;
        }
        let text = bytes.and_then(text_of);
        let known = &mut self.cx.knowledge.curve_files;
        let same = known.insert(file.to_owned(), text.clone()) == Some(text);
        if self.asked_for(file) {
            self.take_curve_file(file);
        } else if !same && !self.changed_curves(file).is_empty() {
            self.tell_of_file("note_tc_changed", file);
        }
        self.generation += 1;
    }

    /// The curves of `file` whose points are not what it says now.
    fn changed_curves(&self, file: &str) -> Vec<FeatureId> {
        let Some(Some(text)) = self.cx.knowledge.curve_files.get(file) else {
            return Vec::new();
        };
        self.curves_of_files()
            .filter(|(_, of, x)| *of == file && x.text != *text)
            .map(|c| c.0)
            .collect()
    }

    fn take_curve_file(&mut self, file: &str) {
        let Some(Some(text)) = self.cx.knowledge.curve_files.get(file).cloned() else {
            return self.tell_of_file("note_tc_unreadable", file);
        };
        let changed = self.changed_curves(file);
        if changed.is_empty() {
            return;
        }
        self.cx.doc.checkpoint();
        for id in changed {
            if let Some(FeatureKind::TableCurve(x)) =
                self.cx.doc.feature_mut(id).map(|f| &mut f.kind)
            {
                // Its columns stay: a file that no longer has them is said.
                x.text.clone_from(&text);
            }
        }
        self.update.force = true;
        self.refresh();
    }

    /// Is the dialog open that takes the text of a table of points?
    pub(crate) fn reads_curve_table(&self) -> bool {
        self.active_id().is_some_and(|id| COMMANDS.contains(&id))
    }

    /// The file the user opened in that dialog.
    pub(crate) fn import_curve_table(&mut self, name: &str, bytes: &[u8]) -> bool {
        let Some(text) = text_of(bytes) else {
            self.give_notice("err_tc_not_text", None);
            return false;
        };
        self.set_field_text(FILE_ROW, &format!("{name}\n{text}"));
        let known = &mut self.cx.knowledge;
        let before = known.curve_files.insert(name.to_owned(), Some(text));
        known.note_who_asks(name, before.is_some());
        self.error.is_none()
    }
}

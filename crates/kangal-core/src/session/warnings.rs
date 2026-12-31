// SPDX-License-Identifier: AGPL-3.0-or-later
//! The status line says when an action leaves a feature with a warning: the
//! part was made, and the person or the script is to know what is odd about
//! it (docs/design/features.md, "A feature that changes nothing").

use super::Session;
use crate::doc::FeatureId;

impl Session {
    /// After an update: says the first warning that was not there before.
    /// Those of a document just opened are only taken note of.
    pub(crate) fn tell_new_warnings(&mut self) {
        let now = self.warned_features();
        // One that no longer holds leaves the status line.
        if let Some((_, text)) = self.update.told.take_if(|t| !now.contains(&t.0)) {
            self.status_text.take_if(|t| *t == text);
        }
        let before = self.update.warned.replace(now.clone());
        let Some(before) = before else { return };
        if let Some(&new) = now.iter().find(|id| !before.contains(id)) {
            self.tell_warning(new);
        }
    }

    /// After a command: says the warning of the feature it made or changed,
    /// also when it was there before, unless the command said something.
    pub(crate) fn tell_warning_of_committed(&mut self) {
        if let (None, Some(id)) = (&self.status_text, self.cx.committed) {
            self.tell_warning(id);
        }
    }

    /// Says in the status bar why something was not done.
    pub(crate) fn tell_refusal(&mut self, why: String) {
        self.refused = Some(why.clone());
        self.status_text = Some(why);
    }

    /// Does the status bar say why something was not done?
    pub(crate) fn tells_a_refusal(&self) -> bool {
        self.status_text.is_some() && self.status_text == self.refused
    }

    /// Does it say the warning of a feature?
    pub(crate) fn tells_a_warning(&self) -> bool {
        let told = self.update.told.as_ref().map(|(_, text)| text);
        told.is_some() && self.status_text.as_ref() == told
    }

    fn tell_warning(&mut self, id: FeatureId) {
        let name = self.cx.doc.feature(id).map(|f| f.name.clone());
        if let (Some(name), Some(why)) = (name, self.tree_warning(id)) {
            let text = format!("{name}: {why}");
            self.status_text = Some(text.clone());
            self.update.told = Some((id, text));
        }
    }
}

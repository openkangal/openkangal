// SPDX-License-Identifier: AGPL-3.0-or-later
//! Settings a kind asks for once for each of several things, such as the
//! joints of a mechanism (docs/patterns/study-kinds.md, "Lists"). Which
//! things there are the document of the study does not know; it keeps the
//! settings by the name each has, and only those that are not as usual.

use super::{Setting, Settings, STUDIES};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// A list whose lines have settings.
pub struct ListForm {
    /// The text key of the list.
    pub key: &'static str,
    /// What each line can be asked; a line may leave some out.
    pub settings: &'static [Setting],
}

/// What a study keeps of one line.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EntrySettings {
    /// Its name in the list; it never changes.
    pub of: String,
    /// What is not as usual.
    pub set: Map<String, Value>,
}

impl ListForm {
    /// The settings of line `of` as `all` have them.
    pub fn settings_of(&self, all: &[EntrySettings], of: &str) -> Settings {
        let own = all.iter().find(|e| e.of == of);
        let read = own.and_then(|e| Settings::read(self.settings, &e.set).ok());
        read.unwrap_or_else(|| Settings::usual(self.settings))
    }

    /// As a study keeps them; `None` when everything is as usual.
    pub fn kept(&self, of: &str, settings: &Settings) -> Option<EntrySettings> {
        let usual = Settings::usual(self.settings).written();
        let mut set = settings.written();
        set.retain(|id, v| usual.get(id) != Some(v));
        let of = of.to_owned();
        (!set.is_empty()).then_some(EntrySettings { of, set })
    }

    /// Is every setting of `all` one it knows?
    pub(in crate::analysis) fn takes(&self, all: &[EntrySettings]) -> bool {
        all.iter()
            .all(|e| Settings::read(self.settings, &e.set).is_ok())
    }

    /// As a stamp writes them: only what is asked for and not as usual.
    pub fn stamp(&self, all: &[EntrySettings]) -> String {
        let of = |e: &EntrySettings| {
            let own = self.settings_of(all, &e.of);
            let asked = own.asked().filter(|(s, _)| e.set.contains_key(s.id));
            let text: String = asked.map(|(s, v)| format!("{} {v} ", s.id)).collect();
            format!("{}: {text}", e.of)
        };
        all.iter().map(of).collect()
    }
}

/// The settings of the lists of all forms.
pub(super) fn settings_of_lists() -> impl Iterator<Item = &'static Setting> {
    let lists = STUDIES.iter().filter_map(|f| f.list.as_ref());
    lists.flat_map(|l| l.settings)
}

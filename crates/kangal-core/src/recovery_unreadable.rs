// SPDX-License-Identifier: AGPL-3.0-or-later
//! Recovery records that cannot be opened (docs/design/recovery.md): a
//! damaged head, or one a newer program wrote. They are listed with their
//! reason, so that nobody waits for a document that will not come, and can be
//! deleted; nothing deletes them unasked. Who answered the question has seen
//! them: they alone do not open it again.

use crate::i18n::{tr, Lang};
use crate::recovery::{Keeper, Record, RecordError, RecoveryStore, RUN_PREFIX};
use crate::recovery_question::since;
use crate::recovery_view::is_view;
use std::collections::BTreeMap;

/// Under this key the store keeps which of them the person has seen: the key
/// and the size of each. One written again since is another one.
const SEEN: &str = "seen-unreadable";

/// A record that cannot be opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unreadable {
    pub key: String,
    pub why: RecordError,
    /// The name of the document, where its head still tells it.
    pub name: Option<String>,
    /// When it was written (seconds since 1970), when the store can tell.
    pub at: Option<u64>,
    /// How large it is, bytes.
    pub bytes: usize,
}

impl Unreadable {
    /// Why it cannot be opened, for the question at start.
    pub fn reason(&self, lang: Lang) -> String {
        match self.why {
            RecordError::Unreadable => tr(lang, "recovery_no_head").to_owned(),
            RecordError::Newer(_) => tr(lang, "recovery_newer").to_owned(),
        }
    }

    /// The name of the document, or that it is not known.
    pub fn name_text(&self, lang: Lang) -> String {
        let unknown = || tr(lang, "recovery_no_name").to_owned();
        self.name.clone().unwrap_or_else(unknown)
    }

    /// How long ago it was written.
    pub fn written_text(&self, lang: Lang) -> String {
        since(self.at, lang)
    }

    pub fn size_text(&self) -> String {
        format!("{} KB", self.bytes.div_ceil(1024))
    }
}

/// The name in the head of a record, as far as it can be read. That of a
/// document within the head stands in a text of its own, its quotes escaped.
fn name_in(text: &str) -> Option<String> {
    const FIELD: &str = "\"name\":";
    let rest = &text[text.find(FIELD)? + FIELD.len()..];
    let mut read = serde_json::Deserializer::from_str(rest).into_iter::<String>();
    read.next()?.ok().filter(|name| !name.is_empty())
}

/// The records of `store` that cannot be opened, by key.
pub fn unreadable(store: &dyn RecoveryStore) -> Vec<Unreadable> {
    let mut all: Vec<Unreadable> = store
        .list()
        .into_iter()
        .filter(|key| !key.starts_with(RUN_PREFIX) && key != SEEN)
        .filter_map(|key| {
            let text = store.read(&key)?;
            let why = Record::parse(&text).err()?;
            if is_view(&key, &text) {
                return None;
            }
            Some(Unreadable {
                name: name_in(&text),
                at: store.written_at(&key),
                key,
                why,
                bytes: text.len(),
            })
        })
        .collect();
    all.sort_by(|a, b| a.key.cmp(&b.key));
    all
}

impl Keeper {
    /// The records no document can be made of, those of other running
    /// programs left out.
    pub fn unreadable(&mut self) -> Vec<Unreadable> {
        let others = self.kept_by_others(crate::platform::now_secs());
        let mut all = unreadable(self.store());
        all.retain(|u| !others.contains(&u.key));
        all
    }

    /// Those the question at start names (looked up when it was opened).
    pub fn asked_unreadable(&self) -> &[Unreadable] {
        &self.damaged
    }

    /// Those the person has seen, with their size.
    fn seen(&self) -> BTreeMap<String, usize> {
        let text = self.store().read(SEEN);
        text.and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// Is there one the person has not seen in an answered question?
    pub(crate) fn any_unseen(&self) -> bool {
        let seen = self.seen();
        let is_new = |u: &Unreadable| seen.get(&u.key) != Some(&u.bytes);
        self.damaged.iter().any(is_new)
    }

    /// The question is answered: those it named were seen.
    pub(crate) fn note_seen(&mut self) {
        let seen: BTreeMap<&str, usize> = self
            .damaged
            .iter()
            .map(|u| (u.key.as_str(), u.bytes))
            .collect();
        if seen.is_empty() {
            self.remove_record(SEEN);
        } else if let Ok(text) = serde_json::to_string(&seen) {
            // Not written, the question comes once more.
            let _ = self.store_mut().write(SEEN, &text);
        }
    }

    /// The record `key` is gone: nothing says any more that it was seen.
    fn forget_seen(&mut self, key: &str) {
        let mut seen = self.seen();
        if seen.remove(key).is_none() {
            return;
        }
        if seen.is_empty() {
            self.remove_record(SEEN);
        } else if let Ok(text) = serde_json::to_string(&seen) {
            let _ = self.store_mut().write(SEEN, &text);
        }
    }

    /// Deletes all of those the question at start names.
    pub fn discard_all_unreadable(&mut self) {
        for record in self.damaged.clone() {
            self.discard_unreadable(&record.key);
        }
    }

    /// Deletes a record that cannot be opened; false when `key` is none.
    pub fn discard_unreadable(&mut self, key: &str) -> bool {
        let there = self.unreadable().iter().any(|u| u.key == key);
        if there {
            self.remove_record(key);
            self.forget_seen(key);
            self.damaged.retain(|u| u.key != key);
            self.close_when_empty();
        }
        there
    }
}

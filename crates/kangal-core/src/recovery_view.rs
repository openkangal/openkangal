// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a document was looked at from, beside its recovery record
//! (docs/design/recovery.md, "The view"): a small text of its own, as the
//! view changes far more often than the document and means nothing to a
//! replay.

use crate::named_views::NamedView;
use crate::recovery::{Record, RecoveryStore};
use crate::session::Session;
use crate::view_settings::Section;

/// A changed view is written again after this many seconds.
const EVERY: u64 = 5;

const PREFIX: &str = "view-";

fn key_of(record: &str) -> String {
    format!("{PREFIX}{record}")
}

/// The record that `key`, `text` is the view of; `None`: it is none.
fn record_of<'a>(key: &'a str, text: &str) -> Option<&'a str> {
    let record = key.strip_prefix(PREFIX)?;
    Record::parse(text).is_err().then_some(record)
}

/// Is `text`, stored under `key`, a view beside a record?
pub(crate) fn is_view(key: &str, text: &str) -> bool {
    record_of(key, text).is_some()
}

/// Removes the views whose record is gone: a run that was stopped between the
/// two leaves one, and nothing can come of it.
pub(crate) fn sweep(store: &mut dyn RecoveryStore) {
    let keys = store.list();
    for key in keys.iter().filter(|k| k.starts_with(PREFIX)) {
        let Some(text) = store.read(key) else {
            continue;
        };
        // Asked of the store again: another run may just have written it.
        let alone = record_of(key, &text)
            .is_some_and(|r| !keys.iter().any(|k| k == r) && store.read(r).is_none());
        if alone {
            store.remove(key);
        }
    }
}

/// What was written of a document's view: the text and when.
pub(crate) type Seen = Option<(String, Option<u64>)>;

/// Writes the view of `s` beside record `record` when it changed.
pub(crate) fn write(
    store: &mut dyn RecoveryStore,
    record: &str,
    s: &Session,
    seen: &mut Seen,
    now: Option<u64>,
) {
    let Some(camera) = &s.cx.camera else { return };
    let soon = |at: Option<u64>| at.zip(now).is_some_and(|(at, now)| now < at + EVERY);
    if seen.as_ref().is_some_and(|(_, at)| soon(*at)) {
        return;
    }
    let view = NamedView::new(String::new(), camera, &Section::default());
    let Ok(text) = serde_json::to_string(&view) else {
        return;
    };
    if seen.as_ref().is_some_and(|(old, _)| *old == text) {
        return;
    }
    // Lost, it costs a Fit All: a failure is not worth a word.
    let _ = store.write(&key_of(record), &text);
    *seen = Some((text, now));
}

/// Looks at the active document of `s` from where it was looked at.
pub(crate) fn restore(store: &dyn RecoveryStore, record: &str, s: &mut Session) {
    let view = (store.read(&key_of(record)))
        .and_then(|t| serde_json::from_str::<NamedView>(&t).ok())
        .and_then(|v| v.camera());
    if let Some(camera) = view {
        s.cx.request_view(crate::command::ViewRequest::Camera(camera));
    }
}

/// Removes record `record` with the view beside it.
pub(crate) fn remove(store: &mut dyn RecoveryStore, record: &str) {
    store.remove(record);
    store.remove(&key_of(record));
}

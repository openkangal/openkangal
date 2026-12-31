// SPDX-License-Identifier: AGPL-3.0-or-later
//! Recovery after a crash in the window (docs/design/recovery.md): where the
//! records are stored on this platform, writing them as the session goes, and
//! the dialog "The last session ended unexpectedly" at start. What a record
//! holds and how a document is rebuilt from it is `kangal_core::recovery`; this
//! file only stores blobs and asks. What the dialog shows is
//! recovery_table.rs.

use super::long_ops::Kind;
use super::App;
use eframe::egui;
use kangal_core::recovery::{Keeper, Problem, RecoveryStore, SharedKeeper};
use kangal_core::recovery_question::Asked;

/// The recovery state of the window.
#[derive(Default)]
pub struct RecoveryUi {
    /// The records of this platform; `None`: recovery is off (no store).
    keeper: Option<SharedKeeper>,
}

/// The store of the platform the application was built for: files in a
/// `recovery` folder of the per-user directory on a desktop, local storage in
/// a browser; `None` when the platform has no place for it.
pub fn platform_store() -> Option<Box<dyn RecoveryStore>> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        kangal_mcp::disk::FileRecoveryStore::user().map(|s| Box::new(s) as Box<dyn RecoveryStore>)
    }
    #[cfg(target_arch = "wasm32")]
    {
        web::WebRecoveryStore::new().map(|s| Box::new(s) as Box<dyn RecoveryStore>)
    }
}

impl App {
    /// Keeps recovery records in `store` and, if an earlier run left some,
    /// opens the dialog that asks what to do with them.
    pub fn with_recovery(mut self, store: Option<Box<dyn RecoveryStore>>) -> Self {
        self.recovery.keeper = store.map(Keeper::shared);
        if let Some(keeper) = &self.recovery.keeper {
            keeper.borrow_mut().ask();
        }
        if let Some(remote) = &mut self.remote {
            remote.set_keeper(self.recovery.keeper.clone());
        }
        self
    }

    /// The recovery store the agents' tools list, recover and discard.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(super) fn recovery_keeper(&self) -> Option<SharedKeeper> {
        self.recovery.keeper.clone()
    }

    /// After each frame: writes the records of the unsaved work (the new
    /// steps, or the document again when it was saved), or removes them when
    /// the program is ending normally.
    pub(super) fn recovery_sync(&mut self, ctx: &egui::Context) {
        let Some(keeper) = self.recovery.keeper.clone() else {
            return;
        };
        // An idle window still beats, so that another run sees it alive.
        let beat = kangal_core::recovery::HEARTBEAT;
        ctx.request_repaint_after(std::time::Duration::from_secs(beat));
        if self.session.quit {
            // A normal end: the records are not needed.
            keeper.borrow_mut().exit();
            return;
        }
        let report = keeper.borrow_mut().sync(&self.session);
        for problem in report.problems {
            self.session.status_note = Some(match problem {
                Problem::TooLarge { .. } => "recovery_too_large",
                Problem::Failed { .. } => "recovery_write_failed",
            });
        }
    }

    /// No window can go on with this application: its unsaved work goes to
    /// the records, for the program started next.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn leave_for_next(&mut self) -> super::next_window::Left {
        // While the workspace is away with a long operation, the records
        // stay as they were written before it began.
        let here = !self.jobs.away();
        let documents = match here {
            true => self.session.documents(),
            false => Vec::new(),
        };
        let lost = match &self.recovery.keeper {
            Some(keeper) => {
                let problems = keeper
                    .borrow_mut()
                    .leave_for_next(here.then_some(&self.session));
                let name = |p| match p {
                    Problem::TooLarge { name } | Problem::Failed { name, .. } => name,
                };
                problems.into_iter().map(name).collect()
            }
            None => {
                let modified = documents.iter().filter(|d| d.modified);
                modified.map(|d| d.name.clone()).collect()
            }
        };
        let saved = documents.into_iter().filter(|d| !d.modified);
        super::next_window::Left {
            files: saved.filter_map(|d| d.location).collect(),
            lost,
        }
    }

    /// The start-up question: the documents of the last session with a check
    /// box each, and Recover / Discard / Later. An agent answers the same
    /// question (`answer_recovery`); it closes here then.
    pub(super) fn recovery_window(&mut self, ctx: &egui::Context) {
        let Some(keeper) = self.recovery.keeper.clone() else {
            return;
        };
        let Some(asked) = keeper.borrow().question().map(<[Asked]>::to_vec) else {
            return;
        };
        let lang = self.session.lang;
        let mut answer = None;
        egui::Modal::new(egui::Id::unique("recovery_dialog")).show(ctx, |ui| {
            answer = super::recovery_table::show(ui, lang, &keeper, &asked);
        });
        let Some(answer) = answer else { return };
        self.long(Kind::Open, move |ws| {
            let done = keeper.borrow_mut().answer(ws, answer, None);
            if let Some((text, ok)) = done.ok().and_then(|d| d.message(lang)) {
                ws.set_status_message(text, ok);
            }
        });
    }
}

/// Recovery records in the browser's local storage, next to the preferences
/// (`openkangal.recovery.<key>`). A record is kept up to
/// `kangal_core::recovery::WEB_LIMIT` bytes: a document whose snapshot is larger
/// keeps none (the store says `TooLarge` and the window says so once).
#[cfg(target_arch = "wasm32")]
mod web {
    use eframe::web_sys;
    use kangal_core::recovery::{RecoveryStore, StoreError, WEB_LIMIT};

    const PREFIX: &str = concat!(kangal_core::name::word!(), ".recovery.");

    /// Without the storage itself, which stays on the page's thread.
    pub struct WebRecoveryStore;

    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok()?
    }

    impl WebRecoveryStore {
        pub fn new() -> Option<Self> {
            storage().map(|_| WebRecoveryStore)
        }

        fn item(&self, key: &str) -> Option<String> {
            storage()?
                .get_item(&format!("{PREFIX}{key}"))
                .ok()
                .flatten()
        }

        fn put(&self, key: &str, text: &str) -> Result<(), StoreError> {
            if text.len() > WEB_LIMIT {
                return Err(StoreError::TooLarge);
            }
            // The browser refuses when its quota is used up.
            storage()
                .ok_or(StoreError::TooLarge)?
                .set_item(&format!("{PREFIX}{key}"), text)
                .map_err(|_| StoreError::TooLarge)
        }
    }

    impl RecoveryStore for WebRecoveryStore {
        fn list(&self) -> Vec<String> {
            let Some(storage) = storage() else {
                return Vec::new();
            };
            let count = storage.length().unwrap_or(0);
            let mut keys: Vec<String> = (0..count)
                .filter_map(|i| storage.key(i).ok().flatten())
                .filter_map(|k| k.strip_prefix(PREFIX).map(str::to_owned))
                .collect();
            keys.sort();
            keys
        }

        fn read(&self, key: &str) -> Option<String> {
            self.item(key)
        }

        fn write(&mut self, key: &str, text: &str) -> Result<(), StoreError> {
            self.put(key, text)
        }

        fn append(&mut self, key: &str, text: &str) -> Result<(), StoreError> {
            let mut all = self
                .item(key)
                .ok_or_else(|| StoreError::Failed("no record".into()))?;
            all.push_str(text);
            self.put(key, &all)
        }

        fn remove(&mut self, key: &str) {
            if let Some(storage) = storage() {
                let _ = storage.remove_item(&format!("{PREFIX}{key}"));
            }
        }
    }
}

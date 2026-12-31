// SPDX-License-Identifier: AGPL-3.0-or-later
//! The other runs of the program that use the same store
//! (docs/design/recovery.md): which are alive, and the records they keep.

use super::{Keeper, RunMark, RUN_PREFIX, RUN_TIMEOUT};

impl Keeper {
    /// The marks of the other runs, each with whether it is alive at `now`; a
    /// mark that cannot be read is none.
    fn others(&self, now: Option<u64>) -> Vec<(String, Option<RunMark>, bool)> {
        let Some(own) = self.run.as_ref().map(|r| &r.key) else {
            return Vec::new();
        };
        let keys = self.store.list().into_iter();
        let keys = keys.filter(|key| key.starts_with(RUN_PREFIX) && key != own);
        keys.map(|key| {
            let mark = self
                .store
                .read(&key)
                .and_then(|t| serde_json::from_str::<RunMark>(&t).ok());
            // Without a clock a mark counts as alive: another run's records
            // are never taken without a sign that it ended.
            let alive = self.store.run_held(&key).unwrap_or_else(|| {
                match (mark.as_ref().and_then(|m| m.beat), now) {
                    (Some(beat), Some(now)) => now <= beat + RUN_TIMEOUT,
                    (_, None) => true,
                    // A damaged mark, or one without a heartbeat.
                    (None, Some(_)) => false,
                }
            });
            (key, mark, alive)
        })
        .collect()
    }

    /// Does another run of the program use this store at `now`: a second window,
    /// or the program for agents?
    pub fn has_others(&self, now: Option<u64>) -> bool {
        self.others(now).iter().any(|(_, _, alive)| *alive)
    }

    /// The record keys other runs that are still alive keep, at `now`.
    /// The marks of runs that ended are removed.
    pub(crate) fn kept_by_others(&mut self, now: Option<u64>) -> Vec<String> {
        let mut kept = Vec::new();
        for (key, mark, alive) in self.others(now) {
            match mark {
                Some(mark) if alive => kept.extend(mark.records),
                _ if alive => {}
                // Ended without removing its mark: its records are offered.
                _ => self.store.remove(&key),
            }
        }
        kept
    }
}

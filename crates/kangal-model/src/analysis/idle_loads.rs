// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which loads of a study do nothing, their tables over time included
//! (docs/design/nothing-acts.md).

use super::{Item, Load, Study};

impl Study {
    /// Does `l` load nothing here? One whose value another study gives does not count.
    ///
    /// A table over time counts by its largest value: in a study over time it stands in
    /// the place of the value typed, which is then often left at 0; in a blow it holds
    /// factors on it.
    pub fn is_idle_load(&self, l: &Item<Load>) -> bool {
        if self.given_to(l.id).is_some() {
            return false;
        }
        let mut table = l.over_time.iter().map(|p| p[1]);
        let has_table = !l.over_time.is_empty();
        if has_table && self.kind.about().over_time && l.what.changes_over_time() {
            return table.all(|v| l.what.with_value(v).is_zero());
        }
        let scaled = has_table && self.kind.blow().is_some() && l.what.scales_over_time();
        l.what.is_zero() || (scaled && table.all(|v| v == 0.0))
    }
}

#[cfg(test)]
#[path = "idle_loads_tests.rs"]
mod tests;

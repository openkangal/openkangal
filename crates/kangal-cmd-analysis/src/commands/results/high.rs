// SPDX-License-Identifier: AGPL-3.0-or-later
//! The highest stresses in Results: the list with what is known of each, the
//! largest one away from false peaks, and the safety factor by that
//! (docs/design/solution-quality.md, "False peaks").

use super::numbers::push_table;
use super::Results;
use crate::command::{Field, FieldValue};
use crate::units::Quantity as Q;

pub(super) const HIGH_PLACES: &str = "f_ana_high_places";
pub(super) const AWAY: &str = "f_ana_von_mises_away";
pub(super) const SAFETY_AWAY: &str = "f_ana_safety_away";

impl Results {
    /// Beside the largest stress.
    pub(super) fn away_rows(&self, out: &mut Vec<Field>) {
        let rows = [
            (AWAY, !self.tables.away.is_empty()),
            (SAFETY_AWAY, self.tables.safety_away.is_some()),
        ];
        out.extend(rows.iter().filter(|r| r.1).map(|r| Field {
            key: r.0,
            value: FieldValue::Text,
        }));
    }

    pub(super) fn away_text(&self, key: &str) -> String {
        if key == AWAY {
            return self.tables.away.clone();
        }
        let own = self.tables.safety_away;
        own.map_or_else(String::new, |v| self.format.result_number(Q::Real, v))
    }

    pub(super) fn high_table(&self, out: &mut Vec<Field>) {
        push_table(out, HIGH_PLACES, &self.tables.high, None);
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tables the user types for a described load: a value over time, the curve
//! of a pump, the map of a machine. The load keeps them in
//! [`Item::rows`](crate::analysis::Item); a new table is a [`RowsForm`] and
//! a line in the list of its kind. How a running schedule looks is agreed in
//! docs/patterns/study-kinds.md.

use super::{
    battery, blade_stream, bladed_disc, chosen_wall, crack_blocks, dies, fatigue_loads,
    forming_tools, heat_walls, light, made_of, mechanism, mixture, moved_part, network,
    running_gap, shaft_line, Line, Settings,
};
use crate::analysis::Load;

/// A table of numbers a load asks for.
pub struct RowsForm {
    /// The load it belongs to, by its name in files.
    pub of: &'static str,
    /// The text key of its row, which names the columns and their units.
    pub key: &'static str,
    pub columns: usize,
    /// Is it asked for with these settings? At most one table of a load is.
    pub when: fn(&Settings) -> bool,
    /// Can this be one of its rows?
    pub holds: fn(&[f64]) -> bool,
    /// Its first column must not fall, as that of times.
    pub rising: bool,
    /// So many rows at least.
    pub least: usize,
    /// The text keys of the axes of its picture, and its lines.
    pub axes: [&'static str; 2],
    pub lines: fn(&[Vec<f64>]) -> Vec<Line>,
}

impl RowsForm {
    pub fn takes(&self, rows: &[Vec<f64>]) -> bool {
        let sound = |r: &Vec<f64>| {
            r.len() == self.columns && r.iter().all(|v| v.is_finite()) && (self.holds)(r)
        };
        rows.len() >= self.least
            && rows.iter().all(sound)
            && (!self.rising || rows.windows(2).all(|w| w[0][0] <= w[1][0]))
    }
}

impl Load {
    /// The table it asks for with its settings as they are.
    pub fn rows_form(&self) -> Option<&'static RowsForm> {
        let Load::Form(f) = self else { return None };
        let all = network::ROWS.iter();
        let all = all.chain(heat_walls::ROWS).chain(running_gap::ROWS);
        let all = all.chain(battery::ROWS);
        let all = all.chain(moved_part::ROWS);
        let all = all.chain(bladed_disc::ROWS);
        let all = all.chain(shaft_line::ROWS);
        let all = all.chain(mechanism::table_force::ROWS);
        let all = all.chain(mechanism::passed_on::ROWS);
        let all = all.chain(crack_blocks::ROWS);
        let all = all.chain(chosen_wall::ROWS);
        let all = all.chain(fatigue_loads::ROWS);
        let all = all.chain(mixture::ROWS);
        let all = all.chain(forming_tools::ROWS);
        let all = all.chain(made_of::ROWS);
        let all = all.chain(dies::ROWS);
        let all = all.chain(light::ROWS).chain(light::LAYER_ROWS);
        let all = all.chain(blade_stream::ROWS);
        let mut own = all.filter(|r| r.of == f.of.id);
        own.find(|r| (r.when)(&f.settings))
    }

    /// Can these be the rows of its table? It may still be without them.
    pub fn takes_rows(&self, rows: &[Vec<f64>]) -> bool {
        rows.is_empty() || self.rows_form().is_some_and(|f| f.takes(rows))
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! Load Blocks: unlike cycles that repeat as a whole, a load of the study
//! Crack Growth (docs/design/cracks.md, "Unlike loads").

use super::rows::RowsForm;
use super::{always, Line, LoadForm, Symbol};
use crate::analysis::FacesNeeded;

const ID: &str = "crack_blocks";

pub static CRACK_BLOCKS: LoadForm = LoadForm {
    id: ID,
    base: "Load Blocks",
    command: "ana_crack_blocks",
    faces: FacesNeeded::None,
    settings: &[],
    idle_without: &[],
    symbol: Symbol::None,
    no_study: "err_ana_no_growth_case",
};

/// Over the cycles: the largest and the smallest load of each block.
fn drawn(rows: &[Vec<f64>]) -> Vec<Line> {
    let line = |column: usize| {
        let mut done = 0.0;
        let ends = rows.iter().flat_map(|r| {
            let start = done;
            done += r[0];
            [[start, r[column]], [done, r[column]]]
        });
        ends.collect()
    };
    vec![
        ("Largest".to_owned(), line(1)),
        ("Smallest".to_owned(), line(2)),
    ]
}

/// Cycles, and the largest and the smallest load of each, times that of the
/// case.
pub(super) static ROWS: &[RowsForm] = &[RowsForm {
    of: ID,
    key: "f_ana_crack_blocks_rows",
    columns: 3,
    when: always,
    holds: |r| r[0] > 0.0 && r[1] > 0.0 && r[2] < r[1],
    rising: false,
    least: 1,
    axes: ["ana_axis_block_cycles", "ana_axis_times"],
    lines: drawn,
}];

#[cfg(test)]
mod tests {
    use super::super::{Filled, CRACK_GROWTH};
    use super::*;
    use crate::analysis::{Load, StudyKind};

    #[test]
    fn a_block_has_a_top_above_its_bottom() {
        let load = Load::Form(Filled::usual(&CRACK_BLOCKS));
        assert!(load.takes_rows(&[vec![1.0, 1.5, 0.0], vec![1000.0, 0.6, -0.2]]));
        for wrong in [[0.0, 1.0, 0.0], [5.0, 1.0, 1.0], [5.0, -1.0, -2.0]] {
            assert!(!load.takes_rows(&[wrong.to_vec()]), "{wrong:?}");
        }
        let lines = drawn(&[vec![1.0, 1.5, 0.0], vec![9.0, 0.6, 0.1]]);
        assert_eq!(
            lines[0].1,
            [[0.0, 1.5], [1.0, 1.5], [1.0, 0.6], [10.0, 0.6]]
        );
    }

    /// What even cycles were computed with is still up to date.
    #[test]
    fn what_came_later_is_silent_until_it_is_used() {
        let usual = Filled::usual(&CRACK_GROWTH);
        let of = |f| (CRACK_GROWTH.kind.settings)(StudyKind::Form(f));
        assert!(of(usual).contains("ratio 0 ") && !of(usual).contains("loads"));
        let blocks = of(usual.with("loads", 1.0).unwrap());
        assert!(blocks.contains("loads 1 slowing 0 ") && !blocks.contains("ratio"));
    }
}

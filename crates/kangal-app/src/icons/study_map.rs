// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icon of Study Map (`kangal_cmd_analysis::modules::study_map`).

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("ana_map", map);
}

/// Two cards, one leading into the other.
fn map(pen: &Pen) {
    let card = |(x, y): Pt| {
        pen.closed(
            &[(x, y), (x + 0.32, y), (x + 0.32, y + 0.42), (x, y + 0.42)],
            pen.fg,
        );
        pen.line(&[(x, y + 0.13), (x + 0.32, y + 0.13)], pen.fg);
    };
    card((0.06, 0.1));
    card((0.62, 0.48));
    pen.line(
        &[(0.38, 0.36), (0.5, 0.36), (0.5, 0.76), (0.62, 0.76)],
        pen.accent,
    );
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of core module `artisan` (`kangal_commands::modules::artisan`): simple
//! original drawings for the Artisan Graph command and its tree feature.

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("artisan_create", graph);
    r.tree_icon("artisan", graph);
    r.workbench_icon(kangal_core::artisan_workbench::TAB, graph);
    artisan_blocks::register(r);
}

/// Three nodes joined by wires: two inputs feeding one node.
fn graph(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.1, 0.16), (0.36, 0.16), (0.36, 0.38), (0.1, 0.38)], fg);
    pen.closed(&[(0.1, 0.62), (0.36, 0.62), (0.36, 0.84), (0.1, 0.84)], fg);
    pen.closed(
        &[(0.62, 0.39), (0.9, 0.39), (0.9, 0.61), (0.62, 0.61)],
        accent,
    );
    pen.line(
        &[(0.36, 0.27), (0.5, 0.27), (0.5, 0.46), (0.62, 0.46)],
        accent,
    );
    pen.line(
        &[(0.36, 0.73), (0.5, 0.73), (0.5, 0.54), (0.62, 0.54)],
        accent,
    );
}

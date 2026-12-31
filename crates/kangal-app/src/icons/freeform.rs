// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the commands of core module `freeform`
//! (`kangal_commands::modules::freeform`): simple original drawings for Rebuild,
//! Control Points, Match Curve and Match Surface.

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    // The Start menu row of the tab (kangal_core::start_rows).
    r.workbench_icon("tab_freeform", ff_control_points);
    r.icon("ff_rebuild", ff_rebuild);
    r.icon("ff_control_points", ff_control_points);
    r.icon("ff_match_curve", ff_match_curve);
    r.icon("ff_match_surface", ff_match_surface);
}

/// A wavy curve with a few even control points over it.
fn ff_rebuild(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(
        &[
            (0.1, 0.7),
            (0.3, 0.45),
            (0.5, 0.55),
            (0.7, 0.35),
            (0.9, 0.4),
        ],
        fg,
    );
    pen.line(
        &[(0.1, 0.25), (0.37, 0.2), (0.63, 0.2), (0.9, 0.25)],
        accent,
    );
}

/// A control net with one point raised.
fn ff_control_points(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.1, 0.75), (0.5, 0.75), (0.9, 0.75)], fg);
    pen.line(&[(0.1, 0.75), (0.5, 0.25), (0.9, 0.75)], accent);
    pen.line(&[(0.5, 0.75), (0.5, 0.25)], fg);
}

/// Two curves meeting end to end.
fn ff_match_curve(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.1, 0.75), (0.3, 0.5), (0.5, 0.45)], fg);
    pen.line(&[(0.5, 0.45), (0.7, 0.4), (0.9, 0.2)], accent);
}

/// Two patches sharing an edge.
fn ff_match_surface(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.1, 0.7), (0.5, 0.7), (0.5, 0.3), (0.1, 0.3)], fg);
    pen.closed(&[(0.5, 0.7), (0.9, 0.62), (0.9, 0.22), (0.5, 0.3)], accent);
}

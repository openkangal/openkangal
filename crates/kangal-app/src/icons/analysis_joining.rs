// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of Bolt, Weld, Joint and Spring and Damper
//! (`kangal_cmd_analysis::modules::analysis_structure`).

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("ana_bolt", bolt);
    r.icon("ana_weld", weld);
    r.icon("ana_joint", joint);
    r.icon("ana_strut", strut);
}

/// Two plates with a bolt through them.
fn bolt(pen: &Pen) {
    pen.line(&[(0.1, 0.4), (0.9, 0.4)], pen.fg);
    pen.line(&[(0.1, 0.56), (0.9, 0.56)], pen.fg);
    pen.line(&[(0.1, 0.72), (0.9, 0.72)], pen.fg);
    pen.closed(
        &[(0.32, 0.22), (0.68, 0.22), (0.68, 0.4), (0.32, 0.4)],
        pen.accent,
    );
    pen.line(
        &[(0.42, 0.4), (0.42, 0.9), (0.58, 0.9), (0.58, 0.4)],
        pen.accent,
    );
}

/// An upright plate on another one, with a fillet in both corners.
fn weld(pen: &Pen) {
    pen.closed(
        &[(0.1, 0.66), (0.9, 0.66), (0.9, 0.86), (0.1, 0.86)],
        pen.fg,
    );
    pen.line(
        &[(0.42, 0.66), (0.42, 0.12), (0.58, 0.12), (0.58, 0.66)],
        pen.fg,
    );
    pen.closed(&[(0.42, 0.44), (0.42, 0.66), (0.2, 0.66)], pen.accent);
    pen.closed(&[(0.58, 0.44), (0.58, 0.66), (0.8, 0.66)], pen.accent);
}

/// Two arms that turn about a pin.
fn joint(pen: &Pen) {
    pen.line(&[(0.1, 0.84), (0.42, 0.56)], pen.fg);
    pen.line(&[(0.58, 0.44), (0.9, 0.16)], pen.fg);
    pen.circle((0.5, 0.5), 0.12, pen.accent);
    pen.circle((0.5, 0.5), 0.03, pen.accent);
}

/// A spring beside a damper between two bars.
fn strut(pen: &Pen) {
    pen.line(&[(0.16, 0.12), (0.84, 0.12)], pen.fg);
    pen.line(&[(0.16, 0.88), (0.84, 0.88)], pen.fg);
    pen.line(
        &[
            (0.32, 0.12),
            (0.32, 0.26),
            (0.2, 0.34),
            (0.44, 0.46),
            (0.2, 0.58),
            (0.44, 0.7),
            (0.32, 0.76),
            (0.32, 0.88),
        ],
        pen.accent,
    );
    pen.line(
        &[(0.58, 0.4), (0.58, 0.7), (0.8, 0.7), (0.8, 0.4)],
        pen.accent,
    );
    pen.line(&[(0.69, 0.7), (0.69, 0.88)], pen.accent);
    pen.line(&[(0.61, 0.52), (0.77, 0.52)], pen.accent);
    pen.line(&[(0.69, 0.52), (0.69, 0.12)], pen.accent);
}

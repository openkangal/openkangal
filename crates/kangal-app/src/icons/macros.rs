// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the commands of core module `macros` and of recording.

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("macro_record", record);
    r.icon("macro_window", text);
    r.icon("plugin_window", plug);
    r.icon("result_alone", alone);
    r.icon("result_release", release);
}

/// Lines of text and the dot of a recorder.
fn record(pen: &Pen) {
    lines(pen);
    pen.dot((0.72, 0.7), 0.14, DANGER);
}

/// Lines of text and the arrow that runs them.
fn text(pen: &Pen) {
    lines(pen);
    pen.closed(&[(0.6, 0.52), (0.86, 0.7), (0.6, 0.88)], pen.accent);
}

/// A frame and the piece that goes into it.
fn plug(pen: &Pen) {
    pen.closed(
        &[(0.14, 0.3), (0.7, 0.3), (0.7, 0.86), (0.14, 0.86)],
        pen.fg,
    );
    pen.closed(
        &[(0.54, 0.14), (0.86, 0.14), (0.86, 0.46), (0.54, 0.46)],
        pen.accent,
    );
}

/// The piece by itself.
fn alone(pen: &Pen) {
    pen.closed(
        &[(0.26, 0.26), (0.74, 0.26), (0.74, 0.74), (0.26, 0.74)],
        pen.accent,
    );
}

/// The frame and the piece away from it.
fn release(pen: &Pen) {
    pen.closed(
        &[(0.12, 0.42), (0.58, 0.42), (0.58, 0.88), (0.12, 0.88)],
        pen.fg,
    );
    pen.closed(
        &[(0.66, 0.12), (0.88, 0.12), (0.88, 0.34), (0.66, 0.34)],
        pen.accent,
    );
}

fn lines(pen: &Pen) {
    for (y, to) in [(0.18, 0.8), (0.36, 0.62), (0.54, 0.46), (0.72, 0.4)] {
        pen.line(&[(0.14, y), (to, y)], pen.fg);
    }
}

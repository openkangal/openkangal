// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the commands of core module `tree_ops` (`kangal_commands::modules::tree_ops`).

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("reorder", reorder);
    r.icon("replace", replace);
    r.icon("deactivate", deactivate);
    r.icon("activate", activate);
    r.icon("parents_children", parents_children);
    r.icon("cut", cut);
    r.icon("copy", copy);
    r.icon("paste", paste);
    r.icon("paste_special", paste_special);
    r.icon("rename", rename);
    r.icon("tree_filter", tree_filter);
}

/// Rows of the tree through a funnel.
fn tree_filter(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.08, 0.15), (0.42, 0.15)], fg);
    pen.line(&[(0.08, 0.4), (0.3, 0.4)], fg);
    pen.line(&[(0.08, 0.65), (0.3, 0.65)], fg);
    let funnel = [
        (0.4, 0.35),
        (0.95, 0.35),
        (0.74, 0.62),
        (0.74, 0.9),
        (0.61, 0.8),
        (0.61, 0.62),
    ];
    pen.closed(&funnel, accent);
}

/// Tree operations: tree rows as short lines.
fn reorder(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // Three rows; the accent row moves down past another.
    pen.line(&[(0.1, 0.2), (0.6, 0.2)], fg);
    pen.line(&[(0.1, 0.5), (0.6, 0.5)], accent);
    pen.line(&[(0.1, 0.8), (0.6, 0.8)], fg);
    pen.arrow((0.8, 0.45), (0.8, 0.9), accent);
}

fn deactivate(pen: &Pen) {
    let fg = pen.fg;
    // A row in brackets, struck through.
    pen.line(&[(0.2, 0.2), (0.1, 0.5), (0.2, 0.8)], fg);
    pen.line(&[(0.8, 0.2), (0.9, 0.5), (0.8, 0.8)], fg);
    pen.line(&[(0.28, 0.5), (0.72, 0.5)], fg.gamma_multiply(0.5));
    pen.line(&[(0.25, 0.75), (0.75, 0.25)], DANGER);
}

fn activate(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A row in brackets with a tick.
    pen.line(&[(0.2, 0.2), (0.1, 0.5), (0.2, 0.8)], fg);
    pen.line(&[(0.8, 0.2), (0.9, 0.5), (0.8, 0.8)], fg);
    pen.line(&[(0.3, 0.5), (0.45, 0.68), (0.72, 0.3)], accent);
}

fn parents_children(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A box in the middle joined to a parent on the left and a
    // child on the right.
    let boxed = |x: f32, color| {
        pen.closed(
            &[(x, 0.38), (x + 0.24, 0.38), (x + 0.24, 0.62), (x, 0.62)],
            color,
        )
    };
    boxed(0.04, fg);
    boxed(0.38, accent);
    boxed(0.72, fg);
    pen.line(&[(0.28, 0.5), (0.38, 0.5)], fg);
    pen.line(&[(0.62, 0.5), (0.72, 0.5)], fg);
}

fn cut(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // Scissors: two crossed blades and two rings.
    pen.line(&[(0.3, 0.1), (0.62, 0.62)], fg);
    pen.line(&[(0.7, 0.1), (0.38, 0.62)], fg);
    pen.circle((0.3, 0.76), 0.14, accent);
    pen.circle((0.7, 0.76), 0.14, accent);
}

fn copy(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // Two sheets, one over the other.
    pen.closed(&[(0.1, 0.1), (0.6, 0.1), (0.6, 0.66), (0.1, 0.66)], fg);
    pen.fill(
        &[(0.36, 0.34), (0.9, 0.34), (0.9, 0.9), (0.36, 0.9)],
        accent.gamma_multiply(0.3),
    );
    pen.closed(
        &[(0.36, 0.34), (0.9, 0.34), (0.9, 0.9), (0.36, 0.9)],
        accent,
    );
}

fn paste(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A clipboard with a sheet on it.
    pen.closed(
        &[(0.14, 0.16), (0.74, 0.16), (0.74, 0.92), (0.14, 0.92)],
        fg,
    );
    pen.line(&[(0.32, 0.1), (0.56, 0.1)], fg);
    pen.fill(
        &[(0.42, 0.42), (0.9, 0.42), (0.9, 0.84), (0.42, 0.84)],
        accent.gamma_multiply(0.3),
    );
    pen.closed(
        &[(0.42, 0.42), (0.9, 0.42), (0.9, 0.84), (0.42, 0.84)],
        accent,
    );
}

fn paste_special(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A clipboard with a solid block on it (a result) and a link mark.
    pen.closed(&[(0.1, 0.16), (0.66, 0.16), (0.66, 0.92), (0.1, 0.92)], fg);
    pen.line(&[(0.26, 0.1), (0.5, 0.1)], fg);
    let front = [(0.4, 0.5), (0.74, 0.5), (0.74, 0.84), (0.4, 0.84)];
    pen.fill(&front, accent.gamma_multiply(0.45));
    pen.closed(&front, accent);
    pen.line(
        &[(0.4, 0.5), (0.52, 0.38), (0.86, 0.38), (0.74, 0.5)],
        accent,
    );
    pen.line(&[(0.86, 0.38), (0.86, 0.72), (0.74, 0.84)], accent);
}

fn rename(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A name field with a text cursor.
    pen.closed(
        &[(0.06, 0.34), (0.94, 0.34), (0.94, 0.66), (0.06, 0.66)],
        fg,
    );
    pen.line(&[(0.16, 0.5), (0.5, 0.5)], fg.gamma_multiply(0.6));
    pen.line(&[(0.62, 0.24), (0.62, 0.76)], accent);
}

fn replace(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A square giving its place to a disc: an arrow each way.
    pen.closed(&[(0.06, 0.32), (0.4, 0.32), (0.4, 0.68), (0.06, 0.68)], fg);
    pen.circle((0.77, 0.5), 0.18, accent);
    pen.arrow((0.76, 0.16), (0.24, 0.16), accent);
    pen.arrow((0.24, 0.86), (0.76, 0.86), fg);
}

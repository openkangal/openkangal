// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the commands of module `data`: the vault. A sheet with a
//! folded corner stands for a document, a box with a lid for the vault.

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("vault_new", new);
    r.icon("vault_open", open);
    r.icon("vault_save", save);
    r.icon("vault_open_item", open_item);
    r.icon("vault_check_out", check_out);
    r.icon("vault_check_in", check_in);
    r.icon("vault_undo_check_out", undo_check_out);
    r.icon("vault_promote", promote);
    r.icon("vault_demote", demote);
    r.icon("vault_revise", revise);
    r.icon("vault_where_used", where_used);
    r.icon("vault_impact", impact);
    r.icon("vault_history", history);
    r.icon("vault_compare", compare);
    r.icon("compare_shapes", over_each_other);
    r.icon("vault_search", search);
    r.icon("vault_baselines", baselines);
    r.icon("vault_changes", changes);
    r.icon("vault_verify", verify);
}

/// The vault: a low box with its lid.
fn vault(pen: &Pen, y: f32) {
    pen.closed(
        &[(0.12, y), (0.88, y), (0.88, y + 0.14), (0.12, y + 0.14)],
        pen.fg,
    );
    pen.line(
        &[
            (0.18, y + 0.14),
            (0.18, 0.92),
            (0.82, 0.92),
            (0.82, y + 0.14),
        ],
        pen.fg,
    );
}

/// A document `w` wide with its upper left corner at (x, y).
fn sheet(pen: &Pen, x: f32, y: f32, w: f32, color: Color32) {
    let (r, b, fold) = (x + w, y + 1.3 * w, 0.3 * w);
    pen.closed(
        &[(x, y), (r - fold, y), (r, y + fold), (r, b), (x, b)],
        color,
    );
}

fn new(pen: &Pen) {
    vault(pen, 0.4);
    pen.line(&[(0.5, 0.05), (0.5, 0.31)], pen.accent);
    pen.line(&[(0.37, 0.18), (0.63, 0.18)], pen.accent);
}

fn open(pen: &Pen) {
    // The lid stands open.
    pen.line(&[(0.12, 0.44), (0.24, 0.1), (0.88, 0.3)], pen.accent);
    pen.closed(
        &[(0.12, 0.44), (0.88, 0.44), (0.82, 0.92), (0.18, 0.92)],
        pen.fg,
    );
}

fn save(pen: &Pen) {
    vault(pen, 0.46);
    pen.arrow((0.5, 0.04), (0.5, 0.4), pen.accent);
}

fn open_item(pen: &Pen) {
    vault(pen, 0.46);
    pen.arrow((0.5, 0.42), (0.5, 0.04), pen.accent);
}

/// A sheet and a lock with its shackle, closed or open.
fn lock(pen: &Pen, closed: bool) {
    sheet(pen, 0.08, 0.08, 0.5, pen.fg);
    let lift = if closed { 0.0 } else { 0.09 };
    pen.closed(
        &[(0.52, 0.62), (0.92, 0.62), (0.92, 0.93), (0.52, 0.93)],
        pen.accent,
    );
    let top = 0.44 - lift;
    let mut shackle = vec![(0.6, 0.62), (0.6, top), (0.72, top - 0.08), (0.84, top)];
    if closed {
        shackle.push((0.84, 0.62));
    }
    pen.line(&shackle, pen.accent);
}

fn check_out(pen: &Pen) {
    lock(pen, true);
}

fn check_in(pen: &Pen) {
    lock(pen, false);
}

fn undo_check_out(pen: &Pen) {
    sheet(pen, 0.08, 0.08, 0.5, pen.fg);
    pen.arc_arrow((0.7, 0.72), 0.2, -60.0, 200.0, DANGER);
}

/// Three steps; the arrow says which way.
fn steps(pen: &Pen, up: bool) {
    pen.line(
        &[
            (0.06, 0.9),
            (0.36, 0.9),
            (0.36, 0.68),
            (0.64, 0.68),
            (0.64, 0.46),
            (0.94, 0.46),
        ],
        pen.fg,
    );
    let (low, high) = ((0.14, 0.62), (0.58, 0.14));
    if up {
        pen.arrow(low, high, pen.accent);
    } else {
        pen.arrow(high, low, pen.accent);
    }
}

fn promote(pen: &Pen) {
    steps(pen, true);
}

fn demote(pen: &Pen) {
    steps(pen, false);
}

fn revise(pen: &Pen) {
    // The next sheet in front of the released one.
    sheet(pen, 0.1, 0.08, 0.42, pen.fg.gamma_multiply(0.5));
    sheet(pen, 0.42, 0.28, 0.46, pen.accent);
    pen.line(&[(0.65, 0.5), (0.65, 0.74)], pen.accent);
    pen.line(&[(0.53, 0.62), (0.77, 0.62)], pen.accent);
}

/// One box below, `levels` rows of what uses it above.
fn users(pen: &Pen, levels: usize) {
    let node = |x: f32, y: f32, color| {
        pen.closed(
            &[
                (x - 0.1, y - 0.08),
                (x + 0.1, y - 0.08),
                (x + 0.1, y + 0.08),
                (x - 0.1, y + 0.08),
            ],
            color,
        )
    };
    node(0.5, 0.86, pen.accent);
    let first = if levels > 1 { 0.5 } else { 0.24 };
    for x in [0.22, 0.78] {
        node(x, first, pen.fg);
        pen.line(&[(0.5, 0.78), (x, first + 0.08)], pen.fg);
    }
    if levels > 1 {
        node(0.5, 0.14, pen.fg);
        for x in [0.22, 0.78] {
            pen.line(&[(x, first - 0.08), (0.5, 0.22)], pen.fg);
        }
    }
}

fn where_used(pen: &Pen) {
    users(pen, 1);
}

fn impact(pen: &Pen) {
    users(pen, 2);
}

fn history(pen: &Pen) {
    // A clock running back.
    pen.arc_arrow((0.5, 0.5), 0.38, 60.0, 390.0, pen.fg);
    pen.line(&[(0.5, 0.26), (0.5, 0.5), (0.66, 0.6)], pen.accent);
}

fn compare(pen: &Pen) {
    sheet(pen, 0.05, 0.2, 0.36, pen.fg);
    sheet(pen, 0.59, 0.2, 0.36, pen.fg);
    pen.line(&[(0.13, 0.5), (0.33, 0.5)], pen.fg);
    pen.line(&[(0.67, 0.5), (0.87, 0.5)], pen.accent);
    pen.line(&[(0.44, 0.38), (0.56, 0.38)], pen.accent);
    pen.line(&[(0.44, 0.48), (0.56, 0.48)], pen.accent);
}

/// Two shapes over each other.
fn over_each_other(pen: &Pen) {
    pen.closed(
        &[(0.1, 0.1), (0.66, 0.1), (0.66, 0.66), (0.1, 0.66)],
        pen.fg,
    );
    pen.closed(
        &[(0.34, 0.34), (0.9, 0.34), (0.9, 0.9), (0.34, 0.9)],
        pen.accent,
    );
}

fn search(pen: &Pen) {
    vault(pen, 0.4);
    pen.circle((0.44, 0.3), 0.22, pen.accent);
    pen.line(&[(0.6, 0.46), (0.82, 0.7)], pen.accent);
}

fn baselines(pen: &Pen) {
    // Sheets on one line, held by it.
    sheet(pen, 0.08, 0.24, 0.24, pen.fg);
    sheet(pen, 0.38, 0.24, 0.24, pen.fg);
    sheet(pen, 0.68, 0.24, 0.24, pen.fg);
    pen.line(&[(0.04, 0.72), (0.96, 0.72)], pen.accent);
    pen.line(&[(0.04, 0.6), (0.04, 0.84)], pen.accent);
    pen.line(&[(0.96, 0.6), (0.96, 0.84)], pen.accent);
}

fn changes(pen: &Pen) {
    // A request with its lines, and the tick of the decision.
    sheet(pen, 0.1, 0.08, 0.56, pen.fg);
    pen.line(&[(0.2, 0.34), (0.54, 0.34)], pen.fg);
    pen.line(&[(0.2, 0.48), (0.46, 0.48)], pen.fg);
    pen.line(&[(0.52, 0.72), (0.66, 0.88), (0.92, 0.54)], pen.accent);
}

fn verify(pen: &Pen) {
    vault(pen, 0.4);
    pen.line(&[(0.3, 0.16), (0.44, 0.3), (0.72, 0.04)], pen.accent);
}

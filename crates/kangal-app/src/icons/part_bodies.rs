// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the commands of core module `part_bodies` (`kangal_commands::modules::part_bodies`).

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("insert_body", insert_body);
    r.icon("insert_in_new_body", insert_in_new_body);
    r.icon("change_main_body", change_main_body);
    r.icon("define_in_work_object", define_in_work_object);
    r.icon("boolean_add", boolean_add);
    r.icon("boolean_remove", boolean_remove);
    r.icon("boolean_intersect", boolean_intersect);
    r.icon("boolean_assemble", boolean_assemble);
    r.icon("union_trim", union_trim);
    r.icon("outline_dxf", outline_dxf);
    r.icon("mould_halves", mould_halves);
    r.icon("mould_holes", mould_holes);
}

/// Two blocks one above the other with the hollow of a part between them.
fn mould_halves(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let upper = [
        (0.1, 0.06),
        (0.9, 0.06),
        (0.9, 0.42),
        (0.7, 0.42),
        (0.62, 0.24),
        (0.38, 0.24),
        (0.3, 0.42),
        (0.1, 0.42),
    ];
    pen.closed(&upper, fg);
    let lower = [
        (0.1, 0.56),
        (0.3, 0.56),
        (0.38, 0.72),
        (0.62, 0.72),
        (0.7, 0.56),
        (0.9, 0.56),
        (0.9, 0.94),
        (0.1, 0.94),
    ];
    pen.closed(&lower, fg);
    pen.line(&[(0.02, 0.49), (0.98, 0.49)], accent);
}

/// A block with a drilled way that turns a corner, and a pin through it.
fn mould_holes(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.1, 0.2), (0.9, 0.2), (0.9, 0.8), (0.1, 0.8)], fg);
    pen.line(&[(0.1, 0.42), (0.52, 0.42), (0.52, 0.8)], accent);
    pen.line(&[(0.1, 0.56), (0.38, 0.56), (0.38, 0.8)], accent);
    pen.line(&[(0.68, 0.2), (0.68, 0.94)], fg);
    pen.line(&[(0.78, 0.2), (0.78, 0.94)], fg);
    pen.line(&[(0.62, 0.94), (0.84, 0.94)], fg);
}

/// A plate with a hole, and an arrow out of it.
fn outline_dxf(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.1, 0.12), (0.7, 0.12), (0.7, 0.6), (0.1, 0.6)], fg);
    pen.circle((0.4, 0.36), 0.12, fg);
    pen.line(&[(0.62, 0.8), (0.92, 0.8)], accent);
    pen.line(&[(0.82, 0.7), (0.92, 0.8), (0.82, 0.9)], accent);
}

/// Bodies and boolean features: two overlapping squares, the body in work (fg)
/// and the body operated (accent).
fn insert_body(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A new body: a block with a plus.
    block(pen, (0.08, 0.38), 0.5, fg, true);
    pen.line(&[(0.78, 0.08), (0.78, 0.4)], accent);
    pen.line(&[(0.62, 0.24), (0.94, 0.24)], accent);
}

fn define_in_work_object(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A body, underlined like the In Work Object in the tree.
    block(pen, (0.16, 0.32), 0.48, fg, true);
    pen.line(&[(0.08, 0.92), (0.92, 0.92)], accent);
}

fn boolean_add(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // The union: one outline around both squares.
    let union = [
        (0.08, 0.3),
        (0.6, 0.3),
        (0.6, 0.44),
        (0.92, 0.44),
        (0.92, 0.92),
        (0.4, 0.92),
        (0.4, 0.78),
        (0.08, 0.78),
    ];
    pen.fill(
        &[(0.08, 0.3), (0.6, 0.3), (0.6, 0.78), (0.08, 0.78)],
        fg.gamma_multiply(0.3),
    );
    pen.fill(
        &[(0.4, 0.44), (0.92, 0.44), (0.92, 0.92), (0.4, 0.92)],
        accent.gamma_multiply(0.3),
    );
    pen.closed(&union, fg);
    pen.line(&[(0.76, 0.08), (0.76, 0.32)], accent);
    pen.line(&[(0.64, 0.2), (0.88, 0.2)], accent);
}

fn boolean_remove(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // The body with the operated square cut out of its corner.
    let rest = [
        (0.08, 0.2),
        (0.64, 0.2),
        (0.64, 0.44),
        (0.4, 0.44),
        (0.4, 0.76),
        (0.08, 0.76),
    ];
    pen.fill(
        &[(0.08, 0.2), (0.64, 0.2), (0.64, 0.44), (0.08, 0.44)],
        fg.gamma_multiply(0.3),
    );
    pen.fill(
        &[(0.08, 0.44), (0.4, 0.44), (0.4, 0.76), (0.08, 0.76)],
        fg.gamma_multiply(0.3),
    );
    pen.closed(&rest, fg);
    pen.dashed(
        &[(0.4, 0.44), (0.92, 0.44), (0.92, 0.92), (0.4, 0.92)],
        accent,
    );
}

fn boolean_intersect(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // Two squares; only what they share is kept (filled).
    pen.dashed(
        &[(0.08, 0.14), (0.62, 0.14), (0.62, 0.68), (0.08, 0.68)],
        fg,
    );
    pen.dashed(
        &[(0.38, 0.38), (0.92, 0.38), (0.92, 0.92), (0.38, 0.92)],
        accent,
    );
    let common = [(0.38, 0.38), (0.62, 0.38), (0.62, 0.68), (0.38, 0.68)];
    pen.fill(&common, accent.gamma_multiply(0.5));
    pen.closed(&common, accent);
}

fn boolean_assemble(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A body brought against another one, arrows meeting.
    pen.closed(&[(0.06, 0.3), (0.42, 0.3), (0.42, 0.7), (0.06, 0.7)], fg);
    pen.fill(
        &[(0.58, 0.3), (0.94, 0.3), (0.94, 0.7), (0.58, 0.7)],
        accent.gamma_multiply(0.3),
    );
    pen.closed(
        &[(0.58, 0.3), (0.94, 0.3), (0.94, 0.7), (0.58, 0.7)],
        accent,
    );
    pen.arrow((0.76, 0.86), (0.5, 0.86), accent);
    pen.arrow((0.24, 0.14), (0.5, 0.14), fg);
}

fn union_trim(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A bar standing on a plate; its lower end, below the plate, goes.
    let plate = [(0.06, 0.48), (0.94, 0.48), (0.94, 0.66), (0.06, 0.66)];
    let bar = [(0.38, 0.1), (0.62, 0.1), (0.62, 0.48), (0.38, 0.48)];
    pen.fill(&plate, fg.gamma_multiply(0.3));
    pen.closed(&plate, fg);
    pen.fill(&bar, accent.gamma_multiply(0.3));
    pen.closed(&bar, accent);
    pen.dashed(
        &[(0.38, 0.66), (0.38, 0.92), (0.62, 0.92), (0.62, 0.66)],
        accent,
    );
}

fn insert_in_new_body(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A frame (the new body) that a small block goes into.
    pen.closed(&[(0.4, 0.4), (0.94, 0.4), (0.94, 0.92), (0.4, 0.92)], fg);
    block(pen, (0.06, 0.14), 0.3, accent, true);
    pen.arrow((0.34, 0.5), (0.66, 0.68), accent);
}

fn change_main_body(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // Two bodies in a list, the lower one going to the top.
    pen.closed(&[(0.3, 0.12), (0.92, 0.12), (0.92, 0.42), (0.3, 0.42)], fg);
    let picked = [(0.3, 0.58), (0.92, 0.58), (0.92, 0.88), (0.3, 0.88)];
    pen.fill(&picked, accent.gamma_multiply(0.3));
    pen.closed(&picked, accent);
    pen.arrow((0.14, 0.8), (0.14, 0.2), accent);
}

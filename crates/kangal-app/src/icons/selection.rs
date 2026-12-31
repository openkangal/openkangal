// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the commands of core module `selection` (`kangal_commands::modules::selection`).

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("select_other", select_other);
    r.icon("select_all", select_all);
    r.icon("select_invert", select_invert);
    r.icon("select_tangent", select_tangent);
    r.icon("select_loop", select_loop);
    r.icon("select_connected", select_connected);
    r.icon("select_same_radius", select_same_radius);
    r.icon("select_same_colour", select_same_colour);
    r.icon("select_same_type", select_same_type);
    r.icon("select_same_feature", select_same_feature);
    r.icon("select_parents", select_parents);
    r.icon("select_children", select_children);
    r.icon("trap_polygon", trap_polygon);
    r.icon("trap_free_hand", trap_free_hand);
    r.icon("trap_outside", trap_outside);
    r.icon("trap_outside_intersecting", trap_outside_intersecting);
    r.icon("trap_above_geometry", trap_above_geometry);
    r.icon("trap_visible_only", trap_visible_only);
    r.icon("select_preselection", select_preselection);
    r.icon("scope_all", scope_all);
    r.icon("scope_part", scope_part);
    r.icon("scope_body", scope_body);
    r.icon("filter_reset", filter_reset);
    r.icon("search", search);
    r.icon("selection_sets", selection_sets);
    r.icon("group", group);
    r.icon("template_save", template_save);
    r.icon("template_insert", template_insert);
    r.icon("template_renew", template_renew);
    r.icon("template_block", template_block);
    r.icon("ungroup", ungroup);
    r.icon("isolate", isolate);
    r.icon("hide_others", hide_others);
    r.icon("show_all", show_all);
    r.icon("swap_hidden", swap_hidden);
    r.icon("show_by_kind", show_by_kind);
}

fn select_other(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.15, 0.2), (0.85, 0.2)], fg);
    pen.line(&[(0.15, 0.45), (0.85, 0.45)], accent);
    pen.line(&[(0.15, 0.7), (0.85, 0.7)], fg);
    pen.closed(&[(0.55, 0.45), (0.55, 0.9), (0.67, 0.78), (0.86, 0.76)], fg);
}

fn select_all(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.dashed(&[(0.1, 0.1), (0.9, 0.1), (0.9, 0.9), (0.1, 0.9)], fg);
    pen.closed(&[(0.20, 0.47), (0.32, 0.23), (0.44, 0.47)], accent);
    pen.closed(&[(0.56, 0.47), (0.68, 0.23), (0.80, 0.47)], accent);
    pen.closed(&[(0.38, 0.82), (0.50, 0.58), (0.62, 0.82)], accent);
}

fn select_invert(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.fill(
        &[(0.12, 0.12), (0.5, 0.12), (0.5, 0.88), (0.12, 0.88)],
        accent.gamma_multiply(0.7),
    );
    pen.closed(
        &[(0.12, 0.12), (0.88, 0.12), (0.88, 0.88), (0.12, 0.88)],
        fg,
    );
}

fn select_tangent(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(
        &[
            (0.1, 0.85),
            (0.45, 0.85),
            (0.7, 0.75),
            (0.85, 0.5),
            (0.85, 0.1),
        ],
        accent,
    );
    pen.line(
        &[
            (0.1, 0.55),
            (0.4, 0.55),
            (0.52, 0.45),
            (0.55, 0.35),
            (0.55, 0.1),
        ],
        fg,
    );
}

fn select_loop(pen: &Pen) {
    let accent = pen.accent;
    pen.closed(
        &[
            (0.15, 0.35),
            (0.55, 0.15),
            (0.9, 0.45),
            (0.75, 0.85),
            (0.25, 0.8),
        ],
        accent,
    );
}

fn select_connected(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.fill(
        &[(0.36, 0.36), (0.64, 0.36), (0.64, 0.64), (0.36, 0.64)],
        fg,
    );
    pen.closed(
        &[(0.36, 0.08), (0.64, 0.08), (0.64, 0.36), (0.36, 0.36)],
        accent,
    );
    pen.closed(
        &[(0.36, 0.64), (0.64, 0.64), (0.64, 0.92), (0.36, 0.92)],
        accent,
    );
    pen.closed(
        &[(0.08, 0.36), (0.36, 0.36), (0.36, 0.64), (0.08, 0.64)],
        accent,
    );
    pen.closed(
        &[(0.64, 0.36), (0.92, 0.36), (0.92, 0.64), (0.64, 0.64)],
        accent,
    );
}

fn select_same_radius(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.circle((0.3, 0.32), 0.18, accent);
    pen.circle((0.7, 0.68), 0.18, accent);
    pen.line(&[(0.3, 0.32), (0.46, 0.24)], fg);
    pen.line(&[(0.7, 0.68), (0.86, 0.6)], fg);
}

fn select_same_colour(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.fill(
        &[(0.1, 0.15), (0.42, 0.15), (0.42, 0.47), (0.1, 0.47)],
        accent,
    );
    pen.fill(
        &[(0.58, 0.53), (0.9, 0.53), (0.9, 0.85), (0.58, 0.85)],
        accent,
    );
    pen.closed(&[(0.58, 0.15), (0.9, 0.15), (0.9, 0.47), (0.58, 0.47)], fg);
}

fn select_same_type(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.16, 0.42), (0.28, 0.18), (0.40, 0.42)], accent);
    pen.closed(&[(0.60, 0.82), (0.72, 0.58), (0.84, 0.82)], accent);
    pen.circle((0.72, 0.3), 0.12, fg);
}

fn select_same_feature(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.fill(
        &[(0.15, 0.45), (0.6, 0.45), (0.6, 0.88), (0.15, 0.88)],
        accent.gamma_multiply(0.7),
    );
    pen.closed(
        &[(0.15, 0.45), (0.6, 0.45), (0.6, 0.88), (0.15, 0.88)],
        accent,
    );
    pen.closed(
        &[(0.15, 0.45), (0.4, 0.2), (0.85, 0.2), (0.6, 0.45)],
        accent,
    );
    pen.line(&[(0.85, 0.2), (0.85, 0.63), (0.6, 0.88)], fg);
}

fn select_parents(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(
        &[(0.35, 0.08), (0.65, 0.08), (0.65, 0.32), (0.35, 0.32)],
        accent,
    );
    pen.closed(
        &[(0.35, 0.68), (0.65, 0.68), (0.65, 0.92), (0.35, 0.92)],
        fg,
    );
    pen.arrow((0.5, 0.66), (0.5, 0.36), accent);
}

fn select_children(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(
        &[(0.35, 0.08), (0.65, 0.08), (0.65, 0.32), (0.35, 0.32)],
        fg,
    );
    pen.closed(
        &[(0.35, 0.68), (0.65, 0.68), (0.65, 0.92), (0.35, 0.92)],
        accent,
    );
    pen.arrow((0.5, 0.34), (0.5, 0.64), accent);
}

fn trap_polygon(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.dashed(
        &[
            (0.1, 0.4),
            (0.45, 0.1),
            (0.9, 0.3),
            (0.75, 0.88),
            (0.2, 0.8),
        ],
        fg,
    );
    pen.closed(&[(0.38, 0.62), (0.50, 0.38), (0.62, 0.62)], accent);
}

fn trap_free_hand(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(
        &[
            (0.5, 0.12),
            (0.25, 0.18),
            (0.1, 0.45),
            (0.2, 0.75),
            (0.5, 0.88),
            (0.8, 0.78),
            (0.9, 0.5),
            (0.78, 0.22),
            (0.6, 0.16),
        ],
        fg,
    );
    pen.closed(&[(0.38, 0.64), (0.50, 0.40), (0.62, 0.64)], accent);
}

fn trap_outside(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.dashed(&[(0.1, 0.3), (0.55, 0.3), (0.55, 0.9), (0.1, 0.9)], fg);
    pen.closed(&[(0.64, 0.37), (0.76, 0.13), (0.88, 0.37)], accent);
}

fn trap_outside_intersecting(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.dashed(&[(0.1, 0.3), (0.6, 0.3), (0.6, 0.9), (0.1, 0.9)], fg);
    pen.closed(&[(0.48, 0.47), (0.60, 0.23), (0.72, 0.47)], accent);
}

fn trap_above_geometry(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.05, 0.8), (0.95, 0.2)], accent);
    pen.dashed(&[(0.3, 0.3), (0.8, 0.3), (0.8, 0.8), (0.3, 0.8)], fg);
}

fn trap_visible_only(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.dashed(
        &[(0.08, 0.08), (0.92, 0.08), (0.92, 0.92), (0.08, 0.92)],
        fg,
    );
    pen.circle((0.5, 0.5), 0.22, accent);
    pen.dot((0.5, 0.5), 0.08, accent);
}

fn select_preselection(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.fill(
        &[(0.12, 0.12), (0.62, 0.12), (0.62, 0.62), (0.12, 0.62)],
        accent.gamma_multiply(0.5),
    );
    pen.closed(
        &[(0.12, 0.12), (0.62, 0.12), (0.62, 0.62), (0.12, 0.62)],
        accent,
    );
    pen.closed(&[(0.55, 0.45), (0.55, 0.9), (0.67, 0.78), (0.86, 0.76)], fg);
}

fn scope_all(pen: &Pen) {
    let accent = pen.accent;
    pen.closed(
        &[(0.08, 0.08), (0.92, 0.08), (0.92, 0.92), (0.08, 0.92)],
        accent,
    );
    pen.closed(&[(0.3, 0.3), (0.7, 0.3), (0.7, 0.7), (0.3, 0.7)], accent);
}

fn scope_part(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(
        &[(0.08, 0.08), (0.92, 0.08), (0.92, 0.92), (0.08, 0.92)],
        fg,
    );
    pen.fill(
        &[(0.24, 0.24), (0.76, 0.24), (0.76, 0.76), (0.24, 0.76)],
        accent.gamma_multiply(0.7),
    );
}

fn scope_body(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(
        &[(0.08, 0.08), (0.92, 0.08), (0.92, 0.92), (0.08, 0.92)],
        fg,
    );
    pen.fill(&[(0.4, 0.4), (0.8, 0.4), (0.8, 0.8), (0.4, 0.8)], accent);
}

fn filter_reset(pen: &Pen) {
    let fg = pen.fg;
    pen.closed(
        &[
            (0.12, 0.15),
            (0.88, 0.15),
            (0.58, 0.5),
            (0.58, 0.88),
            (0.42, 0.8),
            (0.42, 0.5),
        ],
        fg,
    );
    pen.line(&[(0.15, 0.88), (0.85, 0.12)], DANGER);
}

fn search(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.circle((0.42, 0.42), 0.28, fg);
    pen.line(&[(0.63, 0.63), (0.9, 0.9)], accent);
}

fn selection_sets(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.12, 0.3), (0.88, 0.3), (0.88, 0.88), (0.12, 0.88)], fg);
    pen.line(&[(0.12, 0.3), (0.12, 0.16), (0.45, 0.16), (0.52, 0.3)], fg);
    pen.closed(&[(0.38, 0.72), (0.50, 0.48), (0.62, 0.72)], accent);
}

fn group(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(
        &[(0.35, 0.12), (0.15, 0.12), (0.15, 0.88), (0.35, 0.88)],
        accent,
    );
    pen.line(&[(0.4, 0.3), (0.9, 0.3)], fg);
    pen.line(&[(0.4, 0.5), (0.9, 0.5)], fg);
    pen.line(&[(0.4, 0.7), (0.9, 0.7)], fg);
}

fn ungroup(pen: &Pen) {
    let fg = pen.fg;
    pen.line(
        &[(0.35, 0.12), (0.15, 0.12), (0.15, 0.88), (0.35, 0.88)],
        fg.gamma_multiply(0.5),
    );
    pen.line(&[(0.4, 0.3), (0.9, 0.3)], fg);
    pen.line(&[(0.4, 0.7), (0.9, 0.7)], fg);
    pen.line(&[(0.05, 0.65), (0.28, 0.35)], DANGER);
}

fn isolate(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.dashed(
        &[(0.06, 0.06), (0.94, 0.06), (0.94, 0.94), (0.06, 0.94)],
        fg.gamma_multiply(0.6),
    );
    pen.fill(
        &[(0.32, 0.32), (0.68, 0.32), (0.68, 0.68), (0.32, 0.68)],
        accent,
    );
}

fn hide_others(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(
        &[
            (0.08, 0.5),
            (0.3, 0.3),
            (0.5, 0.25),
            (0.7, 0.3),
            (0.92, 0.5),
            (0.7, 0.7),
            (0.5, 0.75),
            (0.3, 0.7),
            (0.08, 0.5),
        ],
        fg,
    );
    pen.dot((0.5, 0.5), 0.1, accent);
    pen.line(&[(0.75, 0.95), (0.95, 0.75)], DANGER);
}

fn show_all(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(
        &[
            (0.08, 0.5),
            (0.3, 0.3),
            (0.5, 0.25),
            (0.7, 0.3),
            (0.92, 0.5),
            (0.7, 0.7),
            (0.5, 0.75),
            (0.3, 0.7),
            (0.08, 0.5),
        ],
        fg,
    );
    pen.circle((0.5, 0.5), 0.14, accent);
}

fn swap_hidden(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(
        &[
            (0.08, 0.5),
            (0.3, 0.3),
            (0.5, 0.25),
            (0.7, 0.3),
            (0.92, 0.5),
            (0.7, 0.7),
            (0.5, 0.75),
            (0.3, 0.7),
            (0.08, 0.5),
        ],
        fg,
    );
    pen.arrow((0.3, 0.1), (0.7, 0.1), accent);
    pen.arrow((0.7, 0.9), (0.3, 0.9), accent);
}

fn show_by_kind(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(
        &[(0.12, 0.12), (0.3, 0.12), (0.3, 0.3), (0.12, 0.3)],
        accent,
    );
    pen.line(&[(0.42, 0.21), (0.9, 0.21)], fg);
    pen.closed(
        &[(0.12, 0.42), (0.3, 0.42), (0.3, 0.6), (0.12, 0.6)],
        accent,
    );
    pen.line(&[(0.42, 0.51), (0.9, 0.51)], fg);
    pen.closed(
        &[
            (0.12, 0.72),
            (0.3, 0.72),
            (0.3, 0.8999999999999999),
            (0.12, 0.8999999999999999),
        ],
        accent,
    );
    pen.line(&[(0.42, 0.81), (0.9, 0.81)], fg);
}

/// A boss on a base inside a dashed frame: the shape that is kept.
fn boss_in_frame(pen: &Pen) {
    let (fg, faint) = (pen.fg, pen.fg.gamma_multiply(0.5));
    for side in [
        [(0.05, 0.1), (0.7, 0.1)],
        [(0.7, 0.1), (0.7, 0.75)],
        [(0.7, 0.75), (0.05, 0.75)],
        [(0.05, 0.75), (0.05, 0.1)],
    ] {
        pen.dashed(&side, faint);
    }
    pen.closed(&[(0.15, 0.5), (0.6, 0.5), (0.6, 0.64), (0.15, 0.64)], fg);
    pen.closed(&[(0.28, 0.24), (0.47, 0.24), (0.47, 0.5), (0.28, 0.5)], fg);
}

fn template_save(pen: &Pen) {
    boss_in_frame(pen);
    pen.arrow((0.55, 0.9), (0.95, 0.9), pen.accent);
}

fn template_insert(pen: &Pen) {
    boss_in_frame(pen);
    pen.arrow((0.95, 0.9), (0.55, 0.9), pen.accent);
}

/// The boss in its frame, an arrow up beside it.
fn template_renew(pen: &Pen) {
    boss_in_frame(pen);
    pen.arrow((0.86, 0.2), (0.86, 0.85), pen.accent);
}

/// The boss in a box closed all round.
fn template_block(pen: &Pen) {
    boss_in_frame(pen);
    let edge = [(0.05, 0.08), (0.75, 0.08), (0.75, 0.78), (0.05, 0.78)];
    pen.closed(&edge, pen.accent);
}

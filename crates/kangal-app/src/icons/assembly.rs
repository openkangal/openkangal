// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the commands of core module `assembly` (`kangal_commands::modules::assembly`).

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("new_product", new_product);
    r.icon("asm_new_component", new_component);
    r.icon("asm_new_product", asm_new_product);
    r.icon("asm_new_part", new_part);
    r.icon("asm_existing_component", existing_component);
    r.icon("asm_rename", rename);
    r.icon("asm_manipulation", manipulation);
    r.icon("compass_edit", compass_edit);
    r.icon("compass_reset", compass_reset);
    r.icon("asm_explode", explode);
    r.icon("asm_equal_gaps", equal_gaps);
    r.icon("asm_fix", fix);
    r.icon("asm_coincidence", coincidence);
    r.icon("asm_contact", contact);
    r.icon("asm_middle", middle);
    r.icon("asm_frame", frame);
    r.icon("asm_copy_constraints", copy_constraints);
    r.icon("asm_offset", offset);
    r.icon("asm_angle", angle);
    r.icon("asm_constraint_edit", constraint_edit);
    r.icon("asm_constraint_toggle", constraint_toggle);
    r.icon("asm_update", update);
    r.icon("asm_clash", clash);
    r.icon("asm_part_number_conflict", rename);
    r.icon("asm_snap", snap);
    r.icon("asm_smart_move", smart_move);
    r.icon("asm_replace_component", replace_component);
    r.icon("asm_take_found", take_found);
    r.icon("asm_new_version", new_version);
    r.icon("asm_reuse_pattern", reuse_pattern);
    r.icon("asm_row_edit", multi_instantiation);
    r.icon("asm_set_free", set_free);
    r.icon("asm_symmetry", symmetry);
    r.icon("asm_fix_together", fix_together);
    r.icon("asm_quick_constraint", quick_constraint);
    r.icon("asm_change_constraint", change_constraint);
    r.icon("asm_analyze_constraints", analyze_constraints);
    r.icon("asm_dof_analysis", dof_analysis);
    r.icon("asm_dependencies", dependencies);
    r.icon("asm_sectioning", sectioning);
    r.icon("asm_generate_numbering", generate_numbering);
    r.icon("asm_tree_reorder", tree_reorder);
    r.icon("asm_component_state", component_state);
    r.icon("asm_loading", loading);
    r.icon("asm_stand_in", stand_in);
    r.icon("asm_component_size", component_size);
    r.icon("asm_taking_apart", taking_apart);
    r.icon("asm_versions", versions);
    r.icon("asm_move_into", move_into);
    r.icon("asm_new_part_at", new_part_at);
    r.icon("asm_multi_instantiation", multi_instantiation);
    r.icon("asm_fast_multi_instantiation", fast_multi_instantiation);
    r.icon("asm_distance", distance);
    r.icon("asm_tolerance_chain", tolerance_chain);
    r.icon("asm_drill", drill);
    r.icon("asm_weld", weld);
    r.icon("asm_weld_list", weld_list);
    r.icon("asm_flexible", flexible);
    r.icon("asm_insert_at", insert_at);
    r.icon("asm_bill", bill);
    r.icon("part_bill", bill);
    r.workbench_icon("wb_assembly", wb_assembly);
}

/// Clash: two blocks that run into each other, the shared part marked.
fn clash(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    block(pen, (0.1, 0.5), 0.4, fg, true);
    block(pen, (0.42, 0.28), 0.4, fg, true);
    // A flash where they meet.
    pen.line(
        &[(0.46, 0.38), (0.56, 0.5), (0.48, 0.56), (0.6, 0.72)],
        accent,
    );
}

/// A product: two blocks put together, joined by a bracket of lines (the
/// tree of its components).
fn product(pen: &Pen, color: Color32) {
    block(pen, (0.08, 0.5), 0.34, color, true);
    block(pen, (0.46, 0.3), 0.34, color, true);
}

/// A plus in the upper left corner: something new.
fn plus(pen: &Pen) {
    let accent = pen.accent;
    pen.line(&[(0.2, 0.04), (0.2, 0.36)], accent);
    pen.line(&[(0.04, 0.2), (0.36, 0.2)], accent);
}

fn new_product(pen: &Pen) {
    product(pen, pen.fg);
    plus(pen);
}

fn asm_new_product(pen: &Pen) {
    // A product below a branch of the tree.
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.1, 0.08), (0.1, 0.62), (0.3, 0.62)], fg);
    block(pen, (0.36, 0.5), 0.26, accent, true);
    block(pen, (0.62, 0.36), 0.26, accent, true);
    plus(pen);
}

fn new_component(pen: &Pen) {
    // A branch of the tree with an empty node (no file of its own).
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.1, 0.08), (0.1, 0.62), (0.34, 0.62)], fg);
    pen.closed(&[(0.4, 0.44), (0.9, 0.44), (0.9, 0.8), (0.4, 0.8)], accent);
    pen.line(&[(0.4, 0.56), (0.9, 0.56)], accent);
    plus(pen);
}

fn new_part(pen: &Pen) {
    // One block below a branch of the tree.
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.1, 0.08), (0.1, 0.66), (0.3, 0.66)], fg);
    block(pen, (0.4, 0.46), 0.38, accent, true);
    plus(pen);
}

fn existing_component(pen: &Pen) {
    // A sheet (a saved file) and an arrow into the tree.
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(
        &[
            (0.5, 0.06),
            (0.8, 0.06),
            (0.94, 0.2),
            (0.94, 0.56),
            (0.5, 0.56),
        ],
        fg,
    );
    pen.line(&[(0.8, 0.06), (0.8, 0.2), (0.94, 0.2)], fg);
    pen.line(&[(0.1, 0.3), (0.1, 0.84), (0.36, 0.84)], fg);
    block(pen, (0.48, 0.72), 0.18, fg, true);
    pen.arrow((0.6, 0.5), (0.3, 0.74), accent);
}

fn rename(pen: &Pen) {
    // A text field with a cursor.
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(
        &[(0.06, 0.32), (0.94, 0.32), (0.94, 0.68), (0.06, 0.68)],
        fg,
    );
    pen.line(&[(0.16, 0.5), (0.5, 0.5)], fg);
    pen.line(&[(0.62, 0.2), (0.62, 0.8)], accent);
    pen.line(&[(0.54, 0.2), (0.7, 0.2)], accent);
    pen.line(&[(0.54, 0.8), (0.7, 0.8)], accent);
}

/// The compass: three arrows from a base and an arc.
fn compass(pen: &Pen, at: Pt, s: f32, color: Color32, accent: Color32) {
    let (x, y) = at;
    pen.arrow((x, y), (x + s, y), accent);
    pen.arrow((x, y), (x, y - s), accent);
    pen.arrow((x, y), (x - s * 0.6, y + s * 0.5), accent);
    pen.arc((x, y), s * 0.55, 0.0, std::f32::consts::FRAC_PI_2, color);
    pen.dot((x, y), 0.05, color);
}

fn manipulation(pen: &Pen) {
    // A block dragged along an arrow, a hand's path behind it.
    let (fg, accent) = (pen.fg, pen.accent);
    pen.dashed(&[(0.08, 0.78), (0.4, 0.62)], fg);
    block(pen, (0.36, 0.38), 0.36, fg, true);
    pen.arrow((0.6, 0.36), (0.94, 0.18), accent);
}

/// Explode: three blocks drawn apart, arrows going out from where they met.
fn explode(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    block(pen, (0.04, 0.22), 0.26, fg, true);
    block(pen, (0.62, 0.2), 0.26, fg, true);
    block(pen, (0.34, 0.68), 0.26, fg, true);
    pen.arrow((0.44, 0.46), (0.3, 0.36), accent);
    pen.arrow((0.52, 0.46), (0.64, 0.36), accent);
    pen.arrow((0.48, 0.5), (0.48, 0.64), accent);
}

fn compass_edit(pen: &Pen) {
    // The compass over a dialog's lines.
    let fg = pen.fg;
    pen.line(&[(0.52, 0.66), (0.92, 0.66)], fg);
    pen.line(&[(0.52, 0.8), (0.92, 0.8)], fg);
    pen.line(&[(0.52, 0.94), (0.8, 0.94)], fg);
    compass(pen, (0.3, 0.52), 0.34, fg, pen.accent);
}

fn compass_reset(pen: &Pen) {
    // The compass going back to the corner.
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(
        &[(0.04, 0.04), (0.96, 0.04), (0.96, 0.96), (0.04, 0.96)],
        fg,
    );
    compass(pen, (0.7, 0.32), 0.2, fg, accent);
    pen.arc_arrow((0.62, 0.48), 0.32, 200.0, 290.0, accent);
}

fn fix(pen: &Pen) {
    // A block held by an anchor.
    let (fg, accent) = (pen.fg, pen.accent);
    block(pen, (0.06, 0.5), 0.36, fg, true);
    pen.circle((0.7, 0.16), 0.07, accent);
    pen.line(&[(0.7, 0.23), (0.7, 0.86)], accent);
    pen.line(&[(0.56, 0.34), (0.84, 0.34)], accent);
    pen.arc(
        (0.7, 0.62),
        0.24,
        std::f32::consts::PI,
        2.0 * std::f32::consts::PI,
        accent,
    );
}

fn coincidence(pen: &Pen) {
    // A shaft in a hole: two circles on one axis, the axis dashed.
    let (fg, accent) = (pen.fg, pen.accent);
    pen.circle((0.5, 0.5), 0.36, fg);
    pen.circle((0.5, 0.5), 0.2, accent);
    pen.dashed(&[(0.5, 0.02), (0.5, 0.98)], accent);
    pen.dashed(&[(0.02, 0.5), (0.98, 0.5)], accent);
}

fn contact(pen: &Pen) {
    // A block resting on a plate: the faces in contact drawn bold.
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(
        &[(0.06, 0.62), (0.94, 0.62), (0.94, 0.86), (0.06, 0.86)],
        fg,
    );
    pen.closed(&[(0.3, 0.2), (0.7, 0.2), (0.7, 0.62), (0.3, 0.62)], fg);
    pen.line(&[(0.22, 0.62), (0.78, 0.62)], accent);
    pen.line(&[(0.22, 0.6), (0.78, 0.6)], accent);
}

/// One block leaves its row.
fn set_free(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    for x in [0.08, 0.68] {
        pen.closed(
            &[(x, 0.6), (x + 0.24, 0.6), (x + 0.24, 0.84), (x, 0.84)],
            fg,
        );
    }
    pen.closed(
        &[(0.38, 0.14), (0.62, 0.14), (0.62, 0.38), (0.38, 0.38)],
        accent,
    );
    pen.dashed(&[(0.5, 0.42), (0.5, 0.72)], accent);
}

/// Three blocks of different width with the same room between them.
fn equal_gaps(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    for (from, to, color) in [(0.06, 0.2, fg), (0.36, 0.6, accent), (0.76, 0.94, fg)] {
        pen.closed(&[(from, 0.24), (to, 0.24), (to, 0.62), (from, 0.62)], color);
    }
    for (from, to) in [(0.2, 0.36), (0.6, 0.76)] {
        pen.line(&[(from, 0.8), (to, 0.8)], accent);
    }
}

/// A block halfway between two walls.
fn middle(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.1, 0.12), (0.1, 0.88)], fg);
    pen.line(&[(0.9, 0.12), (0.9, 0.88)], fg);
    pen.closed(
        &[(0.34, 0.3), (0.66, 0.3), (0.66, 0.7), (0.34, 0.7)],
        accent,
    );
    pen.dashed(&[(0.5, 0.06), (0.5, 0.94)], fg);
}

/// An axis system on another.
fn frame(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.2, 0.1), (0.2, 0.62), (0.72, 0.62)], fg);
    pen.line(&[(0.36, 0.26), (0.36, 0.78), (0.88, 0.78)], accent);
    pen.line(&[(0.2, 0.62), (0.36, 0.78)], fg);
}

/// Two blocks alike, each on the same line.
fn copy_constraints(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.08, 0.3), (0.42, 0.3), (0.42, 0.7), (0.08, 0.7)], fg);
    pen.closed(&[(0.56, 0.3), (0.9, 0.3), (0.9, 0.7), (0.56, 0.7)], accent);
    pen.line(&[(0.04, 0.7), (0.96, 0.7)], fg);
    pen.line(&[(0.44, 0.16), (0.54, 0.16)], accent);
    pen.line(&[(0.49, 0.11), (0.49, 0.21)], accent);
}

fn offset(pen: &Pen) {
    // Two parallel faces and the distance between them.
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.06, 0.2), (0.7, 0.2)], fg);
    pen.line(&[(0.06, 0.8), (0.7, 0.8)], fg);
    pen.arrow((0.84, 0.5), (0.84, 0.22), accent);
    pen.arrow((0.84, 0.5), (0.84, 0.78), accent);
}

fn angle(pen: &Pen) {
    // Two faces meeting at an angle, the arc between them.
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.1, 0.86), (0.94, 0.86)], fg);
    pen.line(&[(0.1, 0.86), (0.7, 0.14)], fg);
    pen.arc((0.1, 0.86), 0.5, 0.0, 0.87, accent);
}

fn constraint_edit(pen: &Pen) {
    // A constraint (an offset) and a pencil.
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.06, 0.2), (0.5, 0.2)], fg);
    pen.line(&[(0.06, 0.62), (0.5, 0.62)], fg);
    pen.arrow((0.28, 0.41), (0.28, 0.22), fg);
    pen.arrow((0.28, 0.41), (0.28, 0.6), fg);
    pen.closed(
        &[
            (0.86, 0.2),
            (0.96, 0.3),
            (0.6, 0.86),
            (0.48, 0.92),
            (0.52, 0.78),
        ],
        accent,
    );
}

fn constraint_toggle(pen: &Pen) {
    // A coincidence crossed out.
    let (fg, accent) = (pen.fg, pen.accent);
    pen.circle((0.5, 0.5), 0.34, fg);
    pen.circle((0.5, 0.5), 0.18, fg);
    pen.line(&[(0.12, 0.88), (0.88, 0.12)], accent);
}

fn update(pen: &Pen) {
    // Blocks brought together by a turning arrow.
    let (fg, accent) = (pen.fg, pen.accent);
    block(pen, (0.24, 0.62), 0.28, fg, true);
    block(pen, (0.5, 0.44), 0.28, fg, true);
    pen.arc_arrow((0.5, 0.5), 0.44, 200.0, 340.0, accent);
}

/// The Assembly Design workbench: two parts put together, the contact
/// between them marked.
fn wb_assembly(pen: &Pen) {
    product(pen, pen.fg);
    let accent = pen.accent;
    pen.line(&[(0.46, 0.5), (0.46, 0.84)], accent);
    pen.dot((0.46, 0.5), 0.05, accent);
}

/// Snap: a block brought onto a plate's face by an arrow.
fn snap(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.06, 0.7), (0.94, 0.7), (0.94, 0.92), (0.06, 0.92)], fg);
    block(pen, (0.52, 0.06), 0.3, fg, true);
    pen.arrow((0.64, 0.4), (0.4, 0.66), accent);
    pen.line(&[(0.2, 0.7), (0.6, 0.7)], accent);
}

/// Smart Move: Snap with a coincidence mark left behind.
fn smart_move(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.06, 0.7), (0.94, 0.7), (0.94, 0.92), (0.06, 0.92)], fg);
    block(pen, (0.5, 0.06), 0.3, fg, true);
    pen.arrow((0.62, 0.4), (0.38, 0.66), accent);
    pen.circle((0.2, 0.36), 0.12, accent);
    pen.dot((0.2, 0.36), 0.04, accent);
}

/// Replace Component: one block goes out, another comes in its place.
fn replace_component(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.dashed(
        &[
            (0.06, 0.4),
            (0.42, 0.4),
            (0.42, 0.9),
            (0.06, 0.9),
            (0.06, 0.4),
        ],
        fg,
    );
    block(pen, (0.52, 0.1), 0.36, fg, true);
    pen.arc_arrow((0.48, 0.5), 0.3, 200.0, 300.0, accent);
}

/// Take the Document Found: the gap of a component and the sheet that fills
/// it.
/// Two blocks, one of them changed, and a file coming in.
fn new_version(pen: &Pen) {
    block(pen, (0.04, 0.54), 0.3, pen.fg, true);
    block(pen, (0.44, 0.54), 0.3, pen.accent, true);
    pen.closed(
        &[(0.6, 0.05), (0.92, 0.05), (0.92, 0.4), (0.6, 0.4)],
        pen.fg,
    );
    pen.arrow((0.08, 0.22), (0.5, 0.22), pen.accent);
}

fn take_found(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.dashed(
        &[
            (0.06, 0.46),
            (0.46, 0.46),
            (0.46, 0.92),
            (0.06, 0.92),
            (0.06, 0.46),
        ],
        fg,
    );
    pen.closed(
        &[
            (0.54, 0.06),
            (0.8, 0.06),
            (0.94, 0.2),
            (0.94, 0.54),
            (0.54, 0.54),
        ],
        fg,
    );
    pen.arrow((0.74, 0.36), (0.28, 0.7), accent);
}

/// Reuse Pattern: a row of holes, a bolt in each.
fn reuse_pattern(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(
        &[(0.04, 0.56), (0.96, 0.56), (0.96, 0.84), (0.04, 0.84)],
        fg,
    );
    for x in [0.2, 0.5, 0.8] {
        pen.line(&[(x, 0.2), (x, 0.7)], accent);
        pen.line(&[(x - 0.08, 0.2), (x + 0.08, 0.2)], accent);
    }
}

/// Symmetry: a wedge and its image on both sides of a plane.
fn symmetry(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.06, 0.8), (0.38, 0.8), (0.38, 0.3)], fg);
    pen.closed(&[(0.94, 0.8), (0.62, 0.8), (0.62, 0.3)], accent);
    for y in [0.1, 0.36, 0.62] {
        pen.line(&[(0.5, y), (0.5, y + 0.18)], accent);
    }
}

/// Fix Together: two blocks bound by one anchor.
fn fix_together(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    block(pen, (0.04, 0.56), 0.3, fg, true);
    block(pen, (0.34, 0.56), 0.3, fg, true);
    pen.circle((0.78, 0.14), 0.07, accent);
    pen.line(&[(0.78, 0.21), (0.78, 0.6)], accent);
    pen.line(&[(0.66, 0.32), (0.9, 0.32)], accent);
    pen.line(&[(0.2, 0.48), (0.78, 0.48)], accent);
}

/// Flexible/Rigid Sub-Assembly: two blocks with a joint between them.
fn flexible(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    block(pen, (0.04, 0.56), 0.3, fg, true);
    block(pen, (0.62, 0.3), 0.3, fg, true);
    pen.arc_arrow((0.44, 0.44), 0.26, 150.0, 260.0, accent);
    pen.dot((0.46, 0.62), 0.06, accent);
}

/// Insert at a Position: a block put on a cross that marks the place.
fn insert_at(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    block(pen, (0.34, 0.12), 0.32, fg, true);
    pen.arrow((0.5, 0.5), (0.5, 0.74), accent);
    pen.line(&[(0.26, 0.82), (0.74, 0.82)], fg);
    pen.line(&[(0.5, 0.68), (0.5, 0.96)], fg);
}

/// Bill of Material: a table with a column of numbers.
fn bill(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.1, 0.12), (0.9, 0.12), (0.9, 0.88), (0.1, 0.88)], fg);
    pen.line(&[(0.34, 0.12), (0.34, 0.88)], fg);
    for y in [0.32, 0.51, 0.7] {
        pen.line(&[(0.1, y), (0.9, y)], fg);
    }
    for y in [0.415, 0.605, 0.79] {
        pen.dot((0.22, y), 0.05, accent);
        pen.line(&[(0.44, y), (0.78, y)], accent);
    }
}

/// Quick Constraint: a coincidence with a lightning stroke.
fn quick_constraint(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.circle((0.38, 0.56), 0.3, fg);
    pen.circle((0.38, 0.56), 0.14, fg);
    pen.line(
        &[(0.82, 0.04), (0.64, 0.36), (0.8, 0.36), (0.62, 0.7)],
        accent,
    );
}

/// Change Constraint: an offset turning into a coincidence.
fn change_constraint(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.06, 0.14), (0.42, 0.14)], fg);
    pen.line(&[(0.06, 0.44), (0.42, 0.44)], fg);
    pen.circle((0.72, 0.68), 0.2, fg);
    pen.dot((0.72, 0.68), 0.05, fg);
    pen.arc_arrow((0.44, 0.62), 0.26, 120.0, 230.0, accent);
}

/// Analyze Constraints: a constraint and a check list.
fn analyze_constraints(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.circle((0.3, 0.3), 0.22, fg);
    pen.circle((0.3, 0.3), 0.1, fg);
    for y in [0.62, 0.78, 0.94] {
        pen.line(&[(0.36, y), (0.94, y)], fg);
        pen.line(
            &[(0.08, y - 0.02), (0.14, y + 0.04), (0.24, y - 0.08)],
            accent,
        );
    }
}

/// Degrees of Freedom: a block with a free axis and a turning arrow.
fn dof_analysis(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    block(pen, (0.28, 0.36), 0.36, fg, true);
    pen.dashed(&[(0.46, 0.02), (0.46, 0.98)], accent);
    pen.arc_arrow((0.46, 0.2), 0.2, 200.0, 340.0, accent);
}

/// Dependencies: a component with lines to the ones it is tied to.
fn dependencies(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    block(pen, (0.06, 0.36), 0.3, fg, true);
    block(pen, (0.62, 0.06), 0.24, fg, true);
    block(pen, (0.62, 0.66), 0.24, fg, true);
    pen.line(&[(0.38, 0.5), (0.62, 0.22)], accent);
    pen.line(&[(0.38, 0.56), (0.62, 0.8)], accent);
}

/// Sectioning: a block cut by a plane, the cut hatched.
fn sectioning(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    block(pen, (0.1, 0.4), 0.46, fg, true);
    pen.closed(&[(0.5, 0.04), (0.9, 0.2), (0.9, 0.96), (0.5, 0.8)], accent);
    pen.line(&[(0.56, 0.4), (0.84, 0.52)], accent);
    pen.line(&[(0.56, 0.56), (0.84, 0.68)], accent);
}

/// Generate Numbering: three tree rows, a numbered tag on each.
fn generate_numbering(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.1, 0.08), (0.1, 0.86)], fg);
    for y in [0.24, 0.54, 0.84] {
        pen.line(&[(0.1, y), (0.3, y)], fg);
        pen.closed(
            &[
                (0.36, y - 0.1),
                (0.62, y - 0.1),
                (0.62, y + 0.1),
                (0.36, y + 0.1),
            ],
            fg,
        );
        pen.dot((0.8, y), 0.08, accent);
    }
}

/// Graph Tree Reordering: tree rows and an arrow taking one up.
fn tree_reorder(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.1, 0.08), (0.1, 0.86)], fg);
    for y in [0.24, 0.54, 0.84] {
        pen.line(&[(0.1, y), (0.56, y)], fg);
    }
    pen.arrow((0.8, 0.84), (0.8, 0.2), accent);
}

/// Component State: a block that is there, one that is not, and a switch.
fn component_state(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    block(pen, (0.06, 0.34), 0.34, fg, true);
    pen.dashed(
        &[(0.56, 0.12), (0.92, 0.12), (0.92, 0.46), (0.56, 0.46)],
        fg,
    );
    pen.dashed(&[(0.56, 0.46), (0.56, 0.12)], fg);
    pen.closed(
        &[(0.3, 0.72), (0.7, 0.72), (0.7, 0.92), (0.3, 0.92)],
        accent,
    );
    pen.dot((0.6, 0.82), 0.07, accent);
}

/// Loaded Components: a block that is there, a box in its place, an arrow.
fn loading(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    block(pen, (0.04, 0.5), 0.36, fg, true);
    let frame = [(0.56, 0.5), (0.94, 0.5), (0.94, 0.9), (0.56, 0.9)];
    pen.dashed(&frame, fg);
    pen.arrow((0.74, 0.26), (0.24, 0.26), accent);
}

/// Stand-In: parts in a shell, and the shell alone.
fn stand_in(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.dashed(&[(0.06, 0.3), (0.42, 0.3), (0.42, 0.74), (0.06, 0.74)], fg);
    pen.dot((0.18, 0.46), 0.05, fg);
    pen.dot((0.3, 0.6), 0.05, fg);
    pen.closed(
        &[(0.58, 0.3), (0.94, 0.3), (0.94, 0.74), (0.58, 0.74)],
        accent,
    );
}

/// Size of a Component: a short and a long bar of one shape.
fn component_size(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.1, 0.18), (0.5, 0.18), (0.5, 0.4), (0.1, 0.4)], fg);
    pen.closed(
        &[(0.1, 0.56), (0.92, 0.56), (0.92, 0.78), (0.1, 0.78)],
        accent,
    );
    pen.line(&[(0.1, 0.9), (0.92, 0.9)], accent);
}

/// Exploded View in Steps: three plates over each other on one line, the upper
/// ones on their way.
fn taking_apart(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.12, 0.74), (0.72, 0.74), (0.72, 0.9), (0.12, 0.9)], fg);
    pen.closed(
        &[(0.12, 0.44), (0.72, 0.44), (0.72, 0.58), (0.12, 0.58)],
        accent,
    );
    pen.closed(
        &[(0.12, 0.12), (0.72, 0.12), (0.72, 0.26), (0.12, 0.26)],
        accent,
    );
    pen.arrow((0.88, 0.84), (0.88, 0.16), accent);
}

/// Versions: a table with one line marked.
fn versions(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(
        &[(0.08, 0.14), (0.92, 0.14), (0.92, 0.88), (0.08, 0.88)],
        fg,
    );
    pen.line(&[(0.08, 0.34), (0.92, 0.34)], fg);
    pen.line(&[(0.08, 0.61), (0.92, 0.61)], fg);
    pen.line(&[(0.38, 0.14), (0.38, 0.88)], fg);
    pen.dot((0.23, 0.475), 0.08, accent);
    pen.line(&[(0.48, 0.475), (0.82, 0.475)], accent);
}

/// New Part at a Place: axes standing on a face.
fn new_part_at(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.06, 0.86), (0.3, 0.56), (0.94, 0.56), (0.7, 0.86)], fg);
    pen.arrow((0.5, 0.7), (0.5, 0.12), accent);
    pen.line(&[(0.5, 0.7), (0.82, 0.7)], accent);
    pen.dot((0.5, 0.7), 0.06, accent);
}

/// Put into Product: a block on its way below another row of the tree.
fn move_into(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.1, 0.1), (0.1, 0.8)], fg);
    pen.line(&[(0.1, 0.24), (0.34, 0.24)], fg);
    pen.line(&[(0.1, 0.8), (0.34, 0.8)], fg);
    block(pen, (0.44, 0.76), 0.22, fg, true);
    block(pen, (0.44, 0.2), 0.22, accent, true);
    pen.arrow((0.86, 0.24), (0.86, 0.8), accent);
}

/// Define Multi Instantiation: a block and two copies along a dashed line.
fn multi_instantiation(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    block(pen, (0.04, 0.5), 0.24, fg, true);
    block(pen, (0.34, 0.5), 0.24, accent, false);
    block(pen, (0.64, 0.5), 0.24, accent, false);
    pen.dashed(&[(0.04, 0.92), (0.96, 0.92)], fg);
}

/// Fast Multi Instantiation: the copies and a flash (at once).
fn fast_multi_instantiation(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    block(pen, (0.04, 0.56), 0.24, fg, true);
    block(pen, (0.34, 0.56), 0.24, accent, false);
    block(pen, (0.64, 0.56), 0.24, accent, false);
    pen.line(
        &[(0.5, 0.04), (0.36, 0.26), (0.52, 0.26), (0.4, 0.46)],
        accent,
    );
}

/// Drill Through Parts: two plates on each other and the drill through both.
fn drill(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    for (y, h) in [(0.42, 0.2), (0.66, 0.26)] {
        for (a, b) in [(0.06, 0.38), (0.62, 0.94)] {
            pen.line(&[(b, y), (b, y + h), (a, y + h), (a, y), (b, y)], fg);
        }
    }
    pen.line(
        &[
            (0.42, 0.06),
            (0.42, 0.84),
            (0.5, 0.96),
            (0.58, 0.84),
            (0.58, 0.06),
        ],
        accent,
    );
    pen.line(&[(0.42, 0.34), (0.58, 0.2)], accent);
    pen.line(&[(0.42, 0.62), (0.58, 0.48)], accent);
}

/// Two plates in a corner.
fn corner(pen: &Pen, (x, y): (f32, f32), size: f32) {
    pen.line(&[(x, y - size), (x, y), (x + size, y)], pen.fg);
}

/// Weld: the triangle of the metal in the corner of two plates.
fn weld(pen: &Pen) {
    corner(pen, (0.22, 0.78), 0.7);
    let metal = [(0.22, 0.34), (0.22, 0.78), (0.66, 0.78), (0.22, 0.34)];
    pen.line(&metal, pen.accent);
    for at in [0.12, 0.24] {
        pen.line(&[(0.22 + at, 0.78), (0.22, 0.78 - at)], pen.accent);
    }
}

/// Weld List: a small weld beside the lines of a table.
fn weld_list(pen: &Pen) {
    corner(pen, (0.08, 0.44), 0.36);
    let metal = [(0.08, 0.2), (0.32, 0.44)];
    pen.line(&metal, pen.accent);
    for y in [0.18, 0.4, 0.66, 0.88] {
        let from = if y < 0.5 { 0.54 } else { 0.08 };
        pen.line(&[(from, y), (0.94, y)], pen.fg);
    }
}

/// Tolerance Chain: one length above, two that take from it below, and the
/// gap that is left.
fn tolerance_chain(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    for x in [0.06, 0.94] {
        pen.line(&[(x, 0.12), (x, 0.88)], fg);
    }
    pen.arrow((0.5, 0.26), (0.08, 0.26), fg);
    pen.arrow((0.5, 0.26), (0.92, 0.26), fg);
    pen.line(&[(0.06, 0.66), (0.4, 0.66), (0.4, 0.52)], fg);
    pen.line(&[(0.4, 0.66), (0.72, 0.66), (0.72, 0.52)], fg);
    pen.line(&[(0.72, 0.8), (0.94, 0.8)], accent);
    pen.line(&[(0.76, 0.66), (0.9, 0.66)], accent);
}

/// Distance and Band Analysis: two blocks apart, the gap measured.
fn distance(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    block(pen, (0.04, 0.44), 0.28, fg, true);
    block(pen, (0.6, 0.44), 0.28, fg, true);
    pen.arrow((0.46, 0.64), (0.34, 0.64), accent);
    pen.arrow((0.46, 0.64), (0.58, 0.64), accent);
}

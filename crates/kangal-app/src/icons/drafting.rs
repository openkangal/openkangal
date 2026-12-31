// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of core module `drafting` (`kangal_commands::modules::drafting`):
//! the workbench's and its commands'. Sheets and views are drawn in the
//! foreground colour, what the command adds in the accent colour.

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    super::drafting_views::register(r);
    r.workbench_icon("wb_drafting", wb_drafting);
    // Views.
    r.icon("drw_front_view", front_view);
    r.icon("drw_projection_view", projection_view);
    r.icon("drw_section_view", section_view);
    r.icon("drw_detail_view", detail_view);
    super::drafting_editing::register(r);
    super::drafting_parts::register(r);
    super::drafting_sheets::register(r);
    super::drafting_shop::register(r);
    r.icon("drw_isometric_view", isometric_view);
    r.icon("drw_auxiliary_view", auxiliary_view);
    r.icon("drw_view_properties", view_properties);
    // Sheets.
    r.icon("new_drawing", new_drawing);
    r.icon("drw_new_sheet", new_sheet);
    r.icon("drw_delete_sheet", delete_sheet);
    r.icon("drw_rename_sheet", rename_sheet);
    r.icon("drw_activate_sheet", activate_sheet);
    r.icon("drw_sheet_setup", sheet_setup);
    r.icon("drw_insert_dxf", insert_dxf);
    // Dimensions and tolerances.
    r.icon("drw_dimension", dimension);
    r.icon("drw_dim_angle", dim_angle);
    r.icon("drw_dim_radius", dim_radius);
    r.icon("drw_dim_diameter", dim_diameter);
    r.icon("drw_dim_chamfer", dim_chamfer);
    r.icon("drw_dim_chained", dim_chained);
    r.icon("drw_dim_cumulated", dim_cumulated);
    r.icon("drw_dim_stacked", dim_stacked);
    r.icon("drw_dim_properties", dim_properties);
    r.icon("drw_line_up", line_up);
    r.icon("drw_copy_format", copy_format);
    r.icon("drw_gdt", gdt);
    r.icon("drw_datum_feature", datum_feature);
    r.icon("drw_dim_thread", dim_thread);
    r.icon("drw_generate_dimensions", generate_dimensions);
    r.icon("drw_generate_dimensions_step", generate_dimensions_step);
    // Annotations.
    r.icon("drw_text", text);
    r.icon("drw_balloon", balloon);
    r.icon("drw_roughness", roughness);
    r.icon("drw_axis_line", axis_line);
    r.icon("drw_center_line", center_line);
    r.icon("drw_area_fill", area_fill);
    // Geometry.
    r.icon("drw_line", line);
    r.icon("drw_circle", circle);
    r.icon("drw_arc", arc);
    // Tables.
    r.icon("drw_table", table);
    r.icon("drw_bom", bom);
    r.icon("drw_generate_balloons", generate_balloons);
    r.icon("drw_note_properties", note_properties);
    r.icon("drw_renumber_balloons", renumber_balloons);
    // Texts, marks and tables.
    r.icon("drw_text_leader", text_leader);
    r.icon("drw_flag_note", flag_note);
    r.icon("drw_arrow", arrow);
    r.icon("drw_datum_target", datum_target);
    r.icon("drw_weld", weld);
    r.icon("drw_coord_dim", coord_dim);
    r.icon("drw_hole_table", hole_table);
    r.icon("drw_table_properties", table_properties);
}

/// The Drafting workbench: a sheet with its frame and title block, a view
/// on it.
fn wb_drafting(pen: &Pen) {
    let fg = pen.fg;
    pen.closed(&[(0.1, 0.2), (0.9, 0.2), (0.9, 0.82), (0.1, 0.82)], fg);
    pen.line(&[(0.55, 0.82), (0.55, 0.68), (0.9, 0.68)], fg);
    let accent = pen.accent;
    pen.closed(
        &[(0.22, 0.32), (0.44, 0.32), (0.44, 0.62), (0.22, 0.62)],
        accent,
    );
    pen.circle((0.33, 0.47), 0.06, accent);
}

/// A rectangle from `(x0, y0)` to `(x1, y1)`.
fn rect(pen: &Pen, (x0, y0): Pt, (x1, y1): Pt, color: Color32) {
    pen.closed(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)], color);
}

/// A sheet of paper with its title block, on the left of the icon.
fn sheet(pen: &Pen) {
    let fg = pen.fg;
    rect(pen, (0.12, 0.15), (0.7, 0.85), fg);
    pen.line(&[(0.42, 0.85), (0.42, 0.72), (0.7, 0.72)], fg);
}

/// An L-shaped part seen from the front.
fn l_part(pen: &Pen, dx: f32, dy: f32, s: f32, color: Color32) {
    let p = |x: f32, y: f32| (dx + x * s, dy + y * s);
    pen.closed(
        &[
            p(0.0, 0.0),
            p(0.3, 0.0),
            p(0.3, 0.6),
            p(0.6, 0.6),
            p(0.6, 0.9),
            p(0.0, 0.9),
        ],
        color,
    );
}

fn front_view(pen: &Pen) {
    let fg = pen.fg;
    rect(pen, (0.1, 0.1), (0.9, 0.9), fg);
    l_part(pen, 0.2, 0.18, 0.9, pen.accent);
}

fn projection_view(pen: &Pen) {
    let fg = pen.fg;
    l_part(pen, 0.08, 0.2, 0.6, fg);
    let accent = pen.accent;
    rect(pen, (0.62, 0.32), (0.9, 0.74), accent);
    pen.line(&[(0.62, 0.56), (0.9, 0.56)], accent);
    pen.arrow((0.44, 0.15), (0.75, 0.15), accent);
}

fn section_view(pen: &Pen) {
    let fg = pen.fg;
    rect(pen, (0.15, 0.25), (0.85, 0.75), fg);
    let accent = pen.accent;
    for k in 0..5 {
        let x = 0.15 + k as f32 * 0.14;
        pen.line(&[(x, 0.75), (x + 0.14, 0.25)], accent);
    }
    pen.line(&[(0.08, 0.12), (0.08, 0.88)], accent);
    pen.head((0.2, 0.12), vec2(1.0, 0.0), accent);
    pen.line(&[(0.08, 0.12), (0.2, 0.12)], accent);
}

fn detail_view(pen: &Pen) {
    let fg = pen.fg;
    l_part(pen, 0.08, 0.3, 0.6, fg);
    let accent = pen.accent;
    pen.circle((0.32, 0.67), 0.11, accent);
    pen.circle((0.7, 0.32), 0.22, accent);
    pen.line(&[(0.6, 0.48), (0.7, 0.32), (0.86, 0.32)], fg);
}

/// A cube seen corner on.
fn iso_cube(pen: &Pen, color: Color32) {
    let top = [(0.5, 0.12), (0.86, 0.3), (0.5, 0.48), (0.14, 0.3)];
    pen.closed(&top, color);
    pen.line(
        &[
            (0.14, 0.3),
            (0.14, 0.7),
            (0.5, 0.88),
            (0.86, 0.7),
            (0.86, 0.3),
        ],
        color,
    );
    pen.line(&[(0.5, 0.48), (0.5, 0.88)], color);
}

fn isometric_view(pen: &Pen) {
    iso_cube(pen, pen.accent);
}

fn auxiliary_view(pen: &Pen) {
    let fg = pen.fg;
    pen.closed(&[(0.1, 0.6), (0.45, 0.25), (0.6, 0.4), (0.25, 0.75)], fg);
    let accent = pen.accent;
    pen.closed(
        &[(0.55, 0.85), (0.9, 0.5), (0.98, 0.58), (0.63, 0.93)],
        accent,
    );
    pen.arrow((0.5, 0.55), (0.72, 0.72), accent);
}

fn view_properties(pen: &Pen) {
    let fg = pen.fg;
    rect(pen, (0.1, 0.12), (0.62, 0.6), fg);
    let accent = pen.accent;
    for y in [0.7, 0.8, 0.9] {
        pen.line(&[(0.3, y), (0.9, y)], accent);
        pen.dot((0.22, y), 0.035, accent);
    }
}

fn new_sheet(pen: &Pen) {
    sheet(pen);
    let accent = pen.accent;
    pen.line(&[(0.78, 0.2), (0.78, 0.5)], accent);
    pen.line(&[(0.63, 0.35), (0.93, 0.35)], accent);
}

/// A drawing: a sheet with a part on it, and a plus in the upper left corner
/// as New Product has it.
fn new_drawing(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(
        &[
            (0.46, 0.14),
            (0.86, 0.14),
            (0.86, 0.9),
            (0.14, 0.9),
            (0.14, 0.46),
        ],
        fg,
    );
    pen.line(&[(0.54, 0.9), (0.54, 0.76), (0.86, 0.76)], fg);
    l_part(pen, 0.42, 0.28, 0.42, fg);
    pen.line(&[(0.2, 0.04), (0.2, 0.36)], accent);
    pen.line(&[(0.04, 0.2), (0.36, 0.2)], accent);
}

fn delete_sheet(pen: &Pen) {
    sheet(pen);
    let accent = pen.accent;
    pen.line(&[(0.65, 0.22), (0.92, 0.49)], accent);
    pen.line(&[(0.65, 0.49), (0.92, 0.22)], accent);
}

fn rename_sheet(pen: &Pen) {
    sheet(pen);
    let accent = pen.accent;
    pen.line(&[(0.2, 0.4), (0.55, 0.4)], accent);
    pen.line(&[(0.62, 0.25), (0.62, 0.55)], accent);
    pen.line(&[(0.56, 0.25), (0.68, 0.25)], accent);
    pen.line(&[(0.56, 0.55), (0.68, 0.55)], accent);
}

fn activate_sheet(pen: &Pen) {
    sheet(pen);
    let accent = pen.accent;
    pen.line(&[(0.58, 0.4), (0.7, 0.52), (0.92, 0.22)], accent);
}

fn sheet_setup(pen: &Pen) {
    let fg = pen.fg;
    rect(pen, (0.1, 0.18), (0.9, 0.82), fg);
    let accent = pen.accent;
    rect(pen, (0.17, 0.25), (0.83, 0.75), accent);
    pen.line(&[(0.5, 0.75), (0.5, 0.62), (0.83, 0.62)], accent);
}

fn insert_dxf(pen: &Pen) {
    sheet(pen);
    let accent = pen.accent;
    pen.closed(
        &[(0.25, 0.3), (0.5, 0.3), (0.5, 0.55), (0.25, 0.55)],
        accent,
    );
    pen.arrow((0.95, 0.42), (0.58, 0.42), accent);
}

/// A dimension line from `a` to `b` with arrows at both ends.
fn dim_line(pen: &Pen, a: Pt, b: Pt, color: Color32) {
    pen.line(&[a, b], color);
    let d = vec2(b.0 - a.0, b.1 - a.1);
    pen.head(b, d, color);
    pen.head(a, -d, color);
}

fn dimension(pen: &Pen) {
    let fg = pen.fg;
    pen.line(&[(0.15, 0.85), (0.85, 0.85)], fg);
    pen.line(&[(0.15, 0.8), (0.15, 0.3)], fg);
    pen.line(&[(0.85, 0.8), (0.85, 0.3)], fg);
    dim_line(pen, (0.15, 0.45), (0.85, 0.45), pen.accent);
}

fn dim_angle(pen: &Pen) {
    let fg = pen.fg;
    pen.line(&[(0.9, 0.85), (0.12, 0.85), (0.7, 0.2)], fg);
    let accent = pen.accent;
    pen.arc((0.12, 0.85), 0.55, 0.15, 0.75, accent);
    pen.head(Pen::polar((0.12, 0.85), 0.55, 0.0), vec2(0.0, 1.0), accent);
}

fn dim_radius(pen: &Pen) {
    let fg = pen.fg;
    pen.arc((0.2, 0.8), 0.6, 0.0, std::f32::consts::FRAC_PI_2, fg);
    let accent = pen.accent;
    pen.dot((0.2, 0.8), 0.04, accent);
    pen.arrow((0.2, 0.8), Pen::polar((0.2, 0.8), 0.6, 0.8), accent);
}

fn dim_diameter(pen: &Pen) {
    let fg = pen.fg;
    pen.circle((0.5, 0.5), 0.36, fg);
    dim_line(pen, (0.25, 0.75), (0.75, 0.25), pen.accent);
}

fn dim_chamfer(pen: &Pen) {
    let fg = pen.fg;
    pen.line(&[(0.1, 0.9), (0.1, 0.45), (0.45, 0.1), (0.9, 0.1)], fg);
    let accent = pen.accent;
    pen.arrow((0.75, 0.6), (0.3, 0.3), accent);
    pen.line(&[(0.75, 0.6), (0.92, 0.6)], accent);
}

/// The three ticks the chained, cumulated and stacked icons measure.
fn ticks(pen: &Pen) {
    let fg = pen.fg;
    pen.line(&[(0.1, 0.9), (0.9, 0.9)], fg);
    for x in [0.1, 0.4, 0.9] {
        pen.line(&[(x, 0.9), (x, 0.2)], fg);
    }
}

fn dim_chained(pen: &Pen) {
    ticks(pen);
    let accent = pen.accent;
    dim_line(pen, (0.1, 0.45), (0.4, 0.45), accent);
    dim_line(pen, (0.4, 0.45), (0.9, 0.45), accent);
}

fn dim_cumulated(pen: &Pen) {
    ticks(pen);
    let accent = pen.accent;
    pen.dot((0.1, 0.45), 0.05, accent);
    pen.line(&[(0.1, 0.45), (0.9, 0.45)], accent);
    pen.head((0.4, 0.45), vec2(1.0, 0.0), accent);
    pen.head((0.9, 0.45), vec2(1.0, 0.0), accent);
}

fn dim_stacked(pen: &Pen) {
    ticks(pen);
    let accent = pen.accent;
    dim_line(pen, (0.1, 0.6), (0.4, 0.6), accent);
    dim_line(pen, (0.1, 0.32), (0.9, 0.32), accent);
}

/// A threaded shaft from the side, its thin thread lines dimensioned.
fn dim_thread(pen: &Pen) {
    let fg = pen.fg;
    pen.line(&[(0.25, 0.9), (0.25, 0.4)], fg);
    pen.line(&[(0.75, 0.9), (0.75, 0.4)], fg);
    for y in [0.48, 0.6, 0.72, 0.84] {
        pen.line(&[(0.25, y), (0.75, y - 0.06)], fg);
    }
    let accent = pen.accent;
    pen.line(&[(0.25, 0.36), (0.25, 0.12)], accent);
    pen.line(&[(0.75, 0.36), (0.75, 0.12)], accent);
    dim_line(pen, (0.25, 0.2), (0.75, 0.2), accent);
}

/// A part in 3D (the source of the dimensions) under a dimension.
fn generated(pen: &Pen) {
    let fg = pen.fg;
    let p = |x: f32, y: f32| (0.1 + x * 0.62, 0.36 + y * 0.56);
    pen.closed(&[p(0.0, 0.3), p(0.7, 0.3), p(0.7, 1.0), p(0.0, 1.0)], fg);
    pen.line(&[p(0.0, 0.3), p(0.3, 0.0), p(1.0, 0.0), p(0.7, 0.3)], fg);
    pen.line(&[p(1.0, 0.0), p(1.0, 0.7), p(0.7, 1.0)], fg);
    let accent = pen.accent;
    pen.line(&[(0.1, 0.48), (0.1, 0.1)], accent);
    pen.line(&[(0.534, 0.48), (0.534, 0.1)], accent);
    dim_line(pen, (0.1, 0.17), (0.534, 0.17), accent);
}

fn generate_dimensions(pen: &Pen) {
    generated(pen);
}

/// As Generate Dimensions, with a step mark: one at a time.
fn generate_dimensions_step(pen: &Pen) {
    generated(pen);
    let accent = pen.accent;
    pen.closed(&[(0.7, 0.06), (0.92, 0.18), (0.7, 0.3)], accent);
}

fn dim_properties(pen: &Pen) {
    dim_line(pen, (0.1, 0.25), (0.9, 0.25), pen.fg);
    let accent = pen.accent;
    for y in [0.5, 0.65, 0.8] {
        pen.line(&[(0.3, y), (0.9, y)], accent);
        pen.dot((0.18, y), 0.035, accent);
    }
}

/// Line Up: two dimensions on one line, the guide through both.
fn line_up(pen: &Pen) {
    dim_line(pen, (0.06, 0.4), (0.44, 0.4), pen.fg);
    dim_line(pen, (0.56, 0.4), (0.94, 0.4), pen.accent);
    pen.arrow((0.75, 0.86), (0.75, 0.52), pen.accent);
}

/// Copy Format: a brush over a dimension.
fn copy_format(pen: &Pen) {
    dim_line(pen, (0.1, 0.84), (0.9, 0.84), pen.fg);
    let accent = pen.accent;
    pen.closed(
        &[(0.3, 0.44), (0.7, 0.44), (0.7, 0.64), (0.3, 0.64)],
        accent,
    );
    pen.line(&[(0.5, 0.44), (0.5, 0.1)], accent);
}

fn gdt(pen: &Pen) {
    let fg = pen.fg;
    rect(pen, (0.06, 0.32), (0.94, 0.68), fg);
    pen.line(&[(0.35, 0.32), (0.35, 0.68)], fg);
    pen.line(&[(0.72, 0.32), (0.72, 0.68)], fg);
    let accent = pen.accent;
    pen.line(&[(0.12, 0.6), (0.24, 0.4)], accent);
    pen.line(&[(0.18, 0.6), (0.3, 0.4)], accent);
    pen.line(&[(0.42, 0.5), (0.65, 0.5)], accent);
    pen.line(&[(0.78, 0.6), (0.83, 0.4), (0.88, 0.6)], accent);
}

fn datum_feature(pen: &Pen) {
    let fg = pen.fg;
    pen.line(&[(0.1, 0.9), (0.9, 0.9)], fg);
    let accent = pen.accent;
    pen.fill(&[(0.38, 0.9), (0.62, 0.9), (0.5, 0.74)], accent);
    pen.line(&[(0.5, 0.74), (0.5, 0.55)], accent);
    rect(pen, (0.3, 0.15), (0.7, 0.55), accent);
}

fn text(pen: &Pen) {
    let fg = pen.fg;
    pen.line(&[(0.1, 0.9), (0.4, 0.6), (0.9, 0.6)], fg);
    let accent = pen.accent;
    pen.line(&[(0.4, 0.15), (0.85, 0.15)], accent);
    pen.line(&[(0.625, 0.15), (0.625, 0.5)], accent);
    pen.head((0.1, 0.9), vec2(-1.0, 1.0), fg);
}

fn balloon(pen: &Pen) {
    let fg = pen.fg;
    pen.arrow((0.48, 0.52), (0.12, 0.88), fg);
    let accent = pen.accent;
    pen.circle((0.64, 0.36), 0.24, accent);
    pen.line(&[(0.64, 0.24), (0.64, 0.48)], accent);
}

fn roughness(pen: &Pen) {
    let fg = pen.fg;
    pen.line(&[(0.05, 0.88), (0.95, 0.88)], fg);
    let accent = pen.accent;
    pen.line(
        &[(0.2, 0.58), (0.38, 0.88), (0.72, 0.18), (0.95, 0.18)],
        accent,
    );
    pen.line(&[(0.2, 0.58), (0.55, 0.58)], accent);
}

fn axis_line(pen: &Pen) {
    let fg = pen.fg;
    pen.line(&[(0.25, 0.1), (0.25, 0.9)], fg);
    pen.line(&[(0.75, 0.1), (0.75, 0.9)], fg);
    let accent = pen.accent;
    for (y0, y1) in [(0.02, 0.3), (0.38, 0.44), (0.52, 0.8), (0.88, 0.98)] {
        pen.line(&[(0.5, y0), (0.5, y1)], accent);
    }
}

fn center_line(pen: &Pen) {
    let fg = pen.fg;
    pen.circle((0.5, 0.5), 0.28, fg);
    let accent = pen.accent;
    for (a, b) in [((0.05, 0.5), (0.4, 0.5)), ((0.6, 0.5), (0.95, 0.5))] {
        pen.line(&[a, b], accent);
        pen.line(&[(a.1, a.0), (b.1, b.0)], accent);
    }
    pen.line(&[(0.45, 0.5), (0.55, 0.5)], accent);
}

fn area_fill(pen: &Pen) {
    let accent = pen.accent;
    let pts = [(0.12, 0.85), (0.88, 0.85), (0.7, 0.15), (0.25, 0.3)];
    pen.fill(&pts, accent);
    pen.closed(&pts, pen.fg);
}

fn line(pen: &Pen) {
    let accent = pen.accent;
    pen.line(&[(0.15, 0.85), (0.85, 0.15)], accent);
    let fg = pen.fg;
    pen.dot((0.15, 0.85), 0.06, fg);
    pen.dot((0.85, 0.15), 0.06, fg);
}

fn circle(pen: &Pen) {
    pen.circle((0.5, 0.5), 0.36, pen.accent);
    pen.dot((0.5, 0.5), 0.05, pen.fg);
}

fn arc(pen: &Pen) {
    pen.arc((0.5, 0.6), 0.36, 0.0, std::f32::consts::PI, pen.accent);
    let fg = pen.fg;
    pen.dot((0.14, 0.6), 0.06, fg);
    pen.dot((0.86, 0.6), 0.06, fg);
    pen.dot((0.5, 0.6), 0.04, fg);
}

/// A grid of `rows` rows and three columns, its first row filled when
/// `header`.
fn grid(pen: &Pen, (x0, y0): Pt, (x1, y1): Pt, rows: usize, header: bool) {
    let fg = pen.fg;
    let h = (y1 - y0) / rows as f32;
    if header {
        pen.fill(
            &[(x0, y0), (x1, y0), (x1, y0 + h), (x0, y0 + h)],
            pen.accent,
        );
    }
    rect(pen, (x0, y0), (x1, y1), fg);
    for k in 1..rows {
        let y = y0 + h * k as f32;
        pen.line(&[(x0, y), (x1, y)], fg);
    }
    let w = (x1 - x0) / 3.0;
    for k in 1..3 {
        let x = x0 + w * k as f32;
        pen.line(&[(x, y0), (x, y1)], fg);
    }
}

fn table(pen: &Pen) {
    grid(pen, (0.1, 0.15), (0.9, 0.85), 4, true);
}

fn bom(pen: &Pen) {
    grid(pen, (0.08, 0.35), (0.92, 0.92), 3, true);
    pen.circle((0.25, 0.16), 0.11, pen.accent);
}

/// A balloon and a text being edited (a caret beside the text).
fn note_properties(pen: &Pen) {
    let fg = pen.fg;
    pen.circle((0.3, 0.3), 0.2, fg);
    pen.line(&[(0.3, 0.2), (0.3, 0.4)], fg);
    let accent = pen.accent;
    pen.line(&[(0.1, 0.75), (0.65, 0.75)], accent);
    pen.line(&[(0.82, 0.55), (0.82, 0.92)], accent);
    pen.line(&[(0.74, 0.55), (0.9, 0.55)], accent);
    pen.line(&[(0.74, 0.92), (0.9, 0.92)], accent);
}

/// Two balloons in a row and the arrow that orders them.
fn renumber_balloons(pen: &Pen) {
    let fg = pen.fg;
    pen.circle((0.25, 0.35), 0.17, fg);
    pen.line(&[(0.25, 0.26), (0.25, 0.44)], fg);
    pen.circle((0.75, 0.35), 0.17, fg);
    pen.line(&[(0.69, 0.28), (0.8, 0.28), (0.69, 0.42), (0.8, 0.42)], fg);
    let accent = pen.accent;
    pen.arrow((0.2, 0.78), (0.82, 0.78), accent);
}

fn generate_balloons(pen: &Pen) {
    let fg = pen.fg;
    iso_cube(pen, fg);
    let accent = pen.accent;
    for c in [(0.18, 0.16), (0.84, 0.84)] {
        pen.dot(c, 0.13, accent);
    }
}

/// A text on a leader whose arrow touches an edge.
fn text_leader(pen: &Pen) {
    let fg = pen.fg;
    pen.line(&[(0.05, 0.95), (0.95, 0.95)], fg);
    pen.line(&[(0.25, 0.95), (0.45, 0.55), (0.9, 0.55)], fg);
    let accent = pen.accent;
    pen.line(&[(0.45, 0.15), (0.9, 0.15)], accent);
    pen.line(&[(0.675, 0.15), (0.675, 0.45)], accent);
}

/// A flag on a leader.
fn flag_note(pen: &Pen) {
    let fg = pen.fg;
    pen.line(&[(0.08, 0.92), (0.35, 0.55)], fg);
    let accent = pen.accent;
    pen.closed(
        &[
            (0.35, 0.3),
            (0.78, 0.3),
            (0.95, 0.475),
            (0.78, 0.65),
            (0.35, 0.65),
        ],
        accent,
    );
    pen.line(&[(0.48, 0.475), (0.72, 0.475)], accent);
}

/// A free arrow.
fn arrow(pen: &Pen) {
    pen.arrow((0.12, 0.88), (0.88, 0.12), pen.accent);
}

/// A datum target: the divided circle on a leader, a cross on the part.
fn datum_target(pen: &Pen) {
    let fg = pen.fg;
    pen.line(&[(0.05, 0.9), (0.95, 0.9)], fg);
    let accent = pen.accent;
    pen.circle((0.62, 0.32), 0.26, accent);
    pen.line(&[(0.36, 0.32), (0.88, 0.32)], accent);
    pen.line(&[(0.43, 0.5), (0.25, 0.9)], accent);
    pen.line(&[(0.17, 0.82), (0.33, 0.98)], accent);
    pen.line(&[(0.17, 0.98), (0.33, 0.82)], accent);
}

/// A welding symbol: arrow, reference line and a fillet triangle.
fn weld(pen: &Pen) {
    let fg = pen.fg;
    pen.arrow((0.3, 0.55), (0.08, 0.9), fg);
    pen.line(&[(0.3, 0.55), (0.95, 0.55)], fg);
    let accent = pen.accent;
    pen.closed(&[(0.5, 0.55), (0.5, 0.25), (0.8, 0.55)], accent);
}

/// A point and its coordinates.
fn coord_dim(pen: &Pen) {
    let fg = pen.fg;
    pen.line(&[(0.1, 0.9), (0.1, 0.55)], fg);
    pen.line(&[(0.1, 0.9), (0.45, 0.9)], fg);
    pen.circle((0.3, 0.7), 0.05, fg);
    let accent = pen.accent;
    pen.line(&[(0.3, 0.7), (0.5, 0.35), (0.95, 0.35)], accent);
    pen.line(&[(0.55, 0.15), (0.6, 0.25)], accent);
    pen.line(&[(0.65, 0.15), (0.55, 0.3)], accent);
    pen.line(&[(0.75, 0.15), (0.8, 0.22), (0.85, 0.15)], accent);
    pen.line(&[(0.8, 0.22), (0.8, 0.3)], accent);
}

/// A plate with two holes and the table that lists them.
fn hole_table(pen: &Pen) {
    let fg = pen.fg;
    rect(pen, (0.05, 0.08), (0.45, 0.5), fg);
    pen.circle((0.17, 0.2), 0.06, fg);
    pen.circle((0.33, 0.38), 0.06, fg);
    let accent = pen.accent;
    grid(pen, (0.5, 0.5), (0.95, 0.95), 3, true);
    pen.line(&[(0.17, 0.2), (0.33, 0.38)], accent);
}

/// A bill of material with a column being added.
fn table_properties(pen: &Pen) {
    grid(pen, (0.08, 0.15), (0.7, 0.85), 3, true);
    let accent = pen.accent;
    rect(pen, (0.75, 0.15), (0.92, 0.85), accent);
    pen.line(&[(0.835, 0.4), (0.835, 0.6)], accent);
    pen.line(&[(0.765, 0.5), (0.905, 0.5)], accent);
}

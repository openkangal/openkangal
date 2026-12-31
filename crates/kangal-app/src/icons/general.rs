// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the commands of core module `general` (`kangal_commands::modules::general`).

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("new", new);
    r.icon("open", open);
    r.icon("save", save);
    r.icon("save_as", save_as);
    r.icon("save_all", save_all);
    r.icon("exit", exit);
    r.icon("options", options);
    r.icon("document_units", document_units);
    r.icon("shortcuts", shortcuts);
    r.icon("undo", undo);
    r.icon("redo", redo);
    r.icon("delete", delete);
    r.icon("hide_show", hide_show);
    r.icon("object_properties", object_properties);
    r.icon("fit_all", fit_all);
    r.icon("normal_view", normal_view);
    r.icon("view_iso", view_iso);
    r.icon("view_front", view_front);
    r.icon("view_back", view_back);
    r.icon("view_left", view_left);
    r.icon("view_right", view_right);
    r.icon("view_top", view_top);
    r.icon("view_bottom", view_bottom);
    r.icon("zoom_area", zoom_area);
    r.icon("swap_visible_space", swap_visible_space);
    r.icon("view_zebra", view_zebra);
    r.icon("view_curvature_comb", view_curvature_comb);
    r.icon("trap_rectangle", trap_rectangle);
    r.icon("trap_intersecting", trap_intersecting);
    r.icon("view_shading", view_shading);
    r.icon("view_shading_edges", view_shading_edges);
    r.icon("view_hidden_edges", view_hidden_edges);
    r.icon("view_wireframe", view_wireframe);
    r.icon("view_hidden_removed", view_hidden_removed);
    r.icon("view_section", view_section);
    r.icon("view_smooth_fast", view_smooth_fast);
    r.icon("view_smooth_automatic", view_smooth_automatic);
    r.icon("view_smooth_fine", view_smooth_fine);
    r.icon("view_smooth_finest", view_smooth_finest);
    r.icon("view_shading_material", view_shading_material);
    r.icon("filter_point", filter_point);
    r.icon("filter_curve", filter_curve);
    r.icon("filter_surface", filter_surface);
    r.icon("filter_volume", filter_volume);
    r.icon("filter_feature", filter_feature);
    r.icon("filter_geometry", filter_geometry);
}

/// Three sliders, each set to another value.
fn options(pen: &Pen) {
    for (y, x) in [(0.24, 0.66), (0.5, 0.32), (0.76, 0.56)] {
        pen.line(&[(0.1, y), (0.9, y)], pen.fg);
        pen.dot((x, y), 0.09, pen.accent);
    }
}

/// A keyboard, one of its keys in colour.
fn shortcuts(pen: &Pen) {
    pen.closed(
        &[(0.06, 0.26), (0.94, 0.26), (0.94, 0.76), (0.06, 0.76)],
        pen.fg,
    );
    for x in [0.22, 0.41, 0.6] {
        pen.dot((x, 0.42), 0.035, pen.fg);
    }
    pen.dot((0.78, 0.42), 0.055, pen.accent);
    pen.line(&[(0.28, 0.61), (0.72, 0.61)], pen.fg);
}

fn new(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(
        &[(0.22, 0.1), (0.6, 0.1), (0.8, 0.3), (0.8, 0.9), (0.22, 0.9)],
        fg,
    );
    pen.line(&[(0.6, 0.1), (0.6, 0.3), (0.8, 0.3)], fg);
    pen.line(&[(0.36, 0.62), (0.66, 0.62)], accent);
    pen.line(&[(0.51, 0.47), (0.51, 0.77)], accent);
}

fn open(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(
        &[
            (0.08, 0.26),
            (0.38, 0.26),
            (0.46, 0.35),
            (0.92, 0.35),
            (0.92, 0.84),
            (0.08, 0.84),
        ],
        fg,
    );
    pen.arrow((0.5, 0.76), (0.5, 0.45), accent);
}

fn save(pen: &Pen) {
    save_or_save_as(pen, false);
}

fn save_as(pen: &Pen) {
    save_or_save_as(pen, true);
}

/// Two trays, one behind the other, under the Save arrow.
fn save_all(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.24, 0.5), (0.24, 0.76), (0.94, 0.76), (0.94, 0.5)], fg);
    pen.line(&[(0.06, 0.62), (0.06, 0.9), (0.78, 0.9), (0.78, 0.62)], fg);
    pen.arrow((0.58, 0.08), (0.58, 0.6), accent);
}

fn save_or_save_as(pen: &Pen, save_as: bool) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(
        &[(0.14, 0.58), (0.14, 0.86), (0.86, 0.86), (0.86, 0.58)],
        fg,
    );
    pen.arrow((0.5, 0.1), (0.5, 0.66), accent);
    if save_as {
        for x in [0.66, 0.76, 0.86] {
            pen.dot((x, 0.2), 0.045, fg);
        }
    }
}

fn exit(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(
        &[
            (0.5, 0.3),
            (0.5, 0.1),
            (0.14, 0.1),
            (0.14, 0.9),
            (0.5, 0.9),
            (0.5, 0.7),
        ],
        fg,
    );
    pen.arrow((0.32, 0.5), (0.88, 0.5), accent);
}

fn undo(pen: &Pen) {
    let fg = pen.fg;
    pen.arc_arrow((0.52, 0.56), 0.3, -30.0, 180.0, fg);
}

fn redo(pen: &Pen) {
    let fg = pen.fg;
    pen.arc_arrow((0.48, 0.56), 0.3, 210.0, 0.0, fg);
}

fn delete(pen: &Pen) {
    let red = pen.dim(DANGER);
    pen.line(&[(0.24, 0.24), (0.76, 0.76)], red);
    pen.line(&[(0.76, 0.24), (0.24, 0.76)], red);
}

fn hide_show(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let lens: Vec<Pt> = (0..=16)
        .map(|k| {
            let t = k as f32 / 16.0;
            (0.1 + 0.8 * t, 0.5 - 0.26 * (t * std::f32::consts::PI).sin())
        })
        .chain((1..16).map(|k| {
            let t = 1.0 - k as f32 / 16.0;
            (0.1 + 0.8 * t, 0.5 + 0.26 * (t * std::f32::consts::PI).sin())
        }))
        .collect();
    pen.closed(&lens, fg);
    pen.dot((0.5, 0.5), 0.11, fg);
    pen.line(&[(0.2, 0.86), (0.8, 0.14)], accent);
}

/// Properties: a card with a colour swatch and two lines of text.
/// A ruler on a sheet.
fn document_units(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.2, 0.52), (0.2, 0.1), (0.8, 0.1), (0.8, 0.52)], fg);
    pen.closed(
        &[(0.08, 0.6), (0.92, 0.6), (0.92, 0.88), (0.08, 0.88)],
        accent,
    );
    for (i, x) in [0.22, 0.36, 0.5, 0.64, 0.78].into_iter().enumerate() {
        let foot = if i % 2 == 0 { 0.76 } else { 0.7 };
        pen.line(&[(x, 0.6), (x, foot)], accent);
    }
}

fn object_properties(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(
        &[(0.12, 0.16), (0.88, 0.16), (0.88, 0.84), (0.12, 0.84)],
        fg,
    );
    pen.closed(
        &[(0.22, 0.28), (0.42, 0.28), (0.42, 0.48), (0.22, 0.48)],
        accent,
    );
    pen.line(&[(0.52, 0.32), (0.78, 0.32)], fg);
    pen.line(&[(0.52, 0.46), (0.72, 0.46)], fg);
    pen.line(&[(0.22, 0.64), (0.78, 0.64)], fg);
}

fn fit_all(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.1, 0.32), (0.1, 0.1), (0.32, 0.1)], fg);
    pen.line(&[(0.68, 0.1), (0.9, 0.1), (0.9, 0.32)], fg);
    pen.line(&[(0.9, 0.68), (0.9, 0.9), (0.68, 0.9)], fg);
    pen.line(&[(0.32, 0.9), (0.1, 0.9), (0.1, 0.68)], fg);
    pen.closed(
        &[(0.34, 0.34), (0.66, 0.34), (0.66, 0.66), (0.34, 0.66)],
        accent,
    );
}

fn normal_view(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(
        &[(0.14, 0.14), (0.86, 0.14), (0.86, 0.86), (0.14, 0.86)],
        fg,
    );
    pen.circle((0.5, 0.5), 0.16, accent);
    pen.dot((0.5, 0.5), 0.05, accent);
}

fn view_iso(pen: &Pen) {
    cube(pen, None);
}

fn view_front(pen: &Pen) {
    cube(pen, Some(Face::Front));
}

fn view_back(pen: &Pen) {
    cube(pen, Some(Face::Back));
}

fn view_left(pen: &Pen) {
    cube(pen, Some(Face::Left));
}

fn view_right(pen: &Pen) {
    cube(pen, Some(Face::Right));
}

fn view_top(pen: &Pen) {
    cube(pen, Some(Face::Top));
}

fn view_bottom(pen: &Pen) {
    cube(pen, Some(Face::Bottom));
}

fn zoom_area(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.circle((0.42, 0.42), 0.3, fg);
    pen.line(&[(0.64, 0.64), (0.9, 0.9)], accent);
    pen.dashed(
        &[(0.28, 0.3), (0.56, 0.3), (0.56, 0.54), (0.28, 0.54)],
        accent,
    );
}

fn swap_visible_space(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // The shown space (solid) and the hidden one (dashed), swapped.
    pen.closed(&[(0.1, 0.12), (0.5, 0.12), (0.5, 0.46), (0.1, 0.46)], fg);
    pen.dashed(
        &[(0.5, 0.54), (0.9, 0.54), (0.9, 0.88), (0.5, 0.88)],
        accent,
    );
    pen.arrow((0.6, 0.29), (0.9, 0.29), accent);
    pen.arrow((0.4, 0.71), (0.1, 0.71), fg);
}

/// Placeholder: stripes bent over a bump.
fn view_zebra(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.1, 0.12), (0.9, 0.12), (0.9, 0.88), (0.1, 0.88)], fg);
    for x in [0.3, 0.5, 0.7] {
        pen.line(
            &[(x, 0.12), (x + 0.06, 0.4), (x - 0.06, 0.6), (x, 0.88)],
            accent,
        );
    }
}

/// Placeholder: a curve with the teeth of its comb.
fn view_curvature_comb(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(
        &[
            (0.1, 0.8),
            (0.3, 0.45),
            (0.5, 0.35),
            (0.7, 0.45),
            (0.9, 0.8),
        ],
        fg,
    );
    for (x, y, dx, dy) in [
        (0.3, 0.45, -0.1, -0.1),
        (0.5, 0.35, 0.0, -0.18),
        (0.7, 0.45, 0.1, -0.1),
    ] {
        pen.line(&[(x, y), (x + dx, y + dy)], accent);
    }
}

fn trap_rectangle(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.dashed(&[(0.1, 0.16), (0.9, 0.16), (0.9, 0.84), (0.1, 0.84)], fg);
    let shape = [(0.3, 0.68), (0.5, 0.32), (0.7, 0.68)];
    pen.fill(&shape, accent.gamma_multiply(0.7));
    pen.closed(&shape, accent);
}

fn trap_intersecting(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.dashed(&[(0.1, 0.16), (0.66, 0.16), (0.66, 0.84), (0.1, 0.84)], fg);
    let shape = [(0.42, 0.7), (0.66, 0.28), (0.92, 0.7)];
    pen.fill(&shape, accent.gamma_multiply(0.7));
    pen.closed(&shape, accent);
}

fn view_shading(pen: &Pen) {
    mode_cube(pen, true, false, false);
}

fn view_shading_edges(pen: &Pen) {
    mode_cube(pen, true, true, false);
}

fn view_hidden_edges(pen: &Pen) {
    mode_cube(pen, true, true, true);
}

/// All twelve edges, the hidden ones too, no faces.
fn view_wireframe(pen: &Pen) {
    mode_cube(pen, false, true, true);
}

/// The edges in sight, no faces and no hidden edges.
fn view_hidden_removed(pen: &Pen) {
    mode_cube(pen, false, true, false);
}

/// A disk of `corners`, and `dots` under it: the steps of Smoothness.
fn smoothness(pen: &Pen, corners: usize, dots: usize) {
    let rim: Vec<Pt> = (0..corners)
        .map(|k| {
            let a = std::f32::consts::TAU * k as f32 / corners as f32;
            (0.5 + 0.34 * a.cos(), 0.42 + 0.34 * a.sin())
        })
        .collect();
    pen.fill(&rim, pen.accent.gamma_multiply(0.45));
    pen.closed(&rim, pen.fg);
    for k in 0..dots {
        let x = 0.5 + 0.18 * (k as f32 - 0.5 * (dots as f32 - 1.0));
        pen.dot((x, 0.92), 0.06, pen.accent);
    }
}

fn view_smooth_fast(pen: &Pen) {
    smoothness(pen, 6, 0);
}

/// Round, and a glass over it: as fine as it is looked at.
fn view_smooth_automatic(pen: &Pen) {
    smoothness(pen, 32, 0);
    let glass: Vec<Pt> = (0..16)
        .map(|k| {
            let a = std::f32::consts::TAU * k as f32 / 16.0;
            (0.66 + 0.17 * a.cos(), 0.62 + 0.17 * a.sin())
        })
        .collect();
    pen.closed(&glass, pen.accent);
    pen.line(&[(0.78, 0.74), (0.94, 0.92)], pen.accent);
}

fn view_smooth_fine(pen: &Pen) {
    smoothness(pen, 32, 1);
}

fn view_smooth_finest(pen: &Pen) {
    smoothness(pen, 32, 3);
}

/// The shaded cube with a cutting plane standing through it.
fn view_section(pen: &Pen) {
    mode_cube(pen, true, false, false);
    let plane = [(0.36, 0.3), (0.64, 0.06), (0.64, 0.7), (0.36, 0.94)];
    pen.fill(&plane, pen.accent.gamma_multiply(0.45));
    pen.closed(&plane, pen.accent);
}

/// The shaded cube with a sphere of material in front of its corner.
fn view_shading_material(pen: &Pen) {
    mode_cube(pen, true, false, false);
    let warm = Color32::from_rgb(196, 140, 72);
    pen.dot((0.74, 0.74), 0.2, warm);
    pen.dot((0.68, 0.68), 0.06, Color32::from_rgb(244, 222, 190));
}

fn filter_point(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.1, 0.36), (0.5, 0.36)], fg);
    pen.line(&[(0.3, 0.16), (0.3, 0.56)], fg);
    pen.dot((0.3, 0.36), 0.1, accent);
    funnel(pen);
}

fn filter_curve(pen: &Pen) {
    let accent = pen.accent;
    let pts: Vec<Pt> = (0..=16)
        .map(|k| {
            let t = k as f32 / 16.0;
            (
                0.08 + 0.5 * t,
                0.36 - 0.2 * (t * std::f32::consts::TAU).sin(),
            )
        })
        .collect();
    pen.line(&pts, accent);
    funnel(pen);
}

fn filter_surface(pen: &Pen) {
    let accent = pen.accent;
    let sheet = [(0.08, 0.5), (0.26, 0.12), (0.62, 0.12), (0.44, 0.5)];
    pen.fill(&sheet, accent.gamma_multiply(0.6));
    pen.closed(&sheet, accent);
    funnel(pen);
}

/// A tree branch: a feature node with two children.
fn filter_feature(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let node = [(0.08, 0.1), (0.26, 0.1), (0.26, 0.26), (0.08, 0.26)];
    pen.fill(&node, accent.gamma_multiply(0.7));
    pen.closed(&node, accent);
    pen.line(&[(0.17, 0.26), (0.17, 0.5), (0.34, 0.5)], fg);
    pen.line(&[(0.17, 0.38), (0.34, 0.38)], fg);
    pen.dot((0.42, 0.38), 0.05, fg);
    pen.dot((0.42, 0.5), 0.05, fg);
    funnel(pen);
}

/// A face with its edges and corner points: geometrical elements.
fn filter_geometry(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let tri = [(0.08, 0.54), (0.3, 0.1), (0.56, 0.42)];
    pen.fill(&tri, accent.gamma_multiply(0.35));
    pen.closed(&tri, fg);
    for p in tri {
        pen.dot(p, 0.06, accent);
    }
    funnel(pen);
}

fn filter_volume(pen: &Pen) {
    let accent = pen.accent;
    let front = [(0.08, 0.26), (0.38, 0.26), (0.38, 0.56), (0.08, 0.56)];
    let top = [(0.08, 0.26), (0.2, 0.12), (0.5, 0.12), (0.38, 0.26)];
    let side = [(0.38, 0.26), (0.5, 0.12), (0.5, 0.42), (0.38, 0.56)];
    for (face, shade) in [(front, 0.55), (top, 0.8), (side, 0.35)] {
        pen.fill(&face, accent.gamma_multiply(shade));
        pen.closed(&face, accent);
    }
    funnel(pen);
}

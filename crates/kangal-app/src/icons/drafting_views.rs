// SPDX-License-Identifier: AGPL-3.0-or-later
//! Icons of the broken, limited and opened views, the slope, taper and curve
//! dimensions, and the title block and table read from files.

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("drw_unfolded_view", unfolded_view);
    r.icon("drw_break_view", break_view);
    r.icon("drw_limit_view", limit_view);
    r.icon("drw_breakout_view", breakout_view);
    r.icon("drw_dim_slope", dim_slope);
    r.icon("drw_dim_taper", dim_taper);
    r.icon("drw_dim_curve", dim_curve);
    r.icon("drw_sheet_template", sheet_template);
    r.icon("drw_export_pdf", export_pdf);
    r.icon("drw_table_file", table_file);
}

/// A blank with its two bend lines.
fn unfolded_view(pen: &Pen) {
    let fg = pen.fg;
    let outline = [(0.06, 0.25), (0.94, 0.25), (0.94, 0.75), (0.06, 0.75)];
    pen.closed(&outline, fg);
    pen.circle((0.5, 0.5), 0.08, fg);
    let accent = pen.accent;
    for x in [0.28, 0.72] {
        for (a, b) in [(0.12, 0.42), (0.47, 0.53), (0.58, 0.88)] {
            pen.line(&[(x, a), (x, b)], accent);
        }
    }
}

/// A bar whose middle is taken out.
fn break_view(pen: &Pen) {
    let fg = pen.fg;
    pen.line(&[(0.38, 0.3), (0.08, 0.3), (0.08, 0.7), (0.38, 0.7)], fg);
    pen.line(&[(0.62, 0.3), (0.92, 0.3), (0.92, 0.7), (0.62, 0.7)], fg);
    let accent = pen.accent;
    for x in [0.38, 0.62] {
        let side = [
            (x, 0.18),
            (x, 0.42),
            (x - 0.07, 0.46),
            (x + 0.07, 0.54),
            (x, 0.58),
            (x, 0.82),
        ];
        pen.line(&side, accent);
    }
}

/// Half a flange, ending on its axis.
fn limit_view(pen: &Pen) {
    let fg = pen.fg;
    pen.line(
        &[
            (0.55, 0.12),
            (0.35, 0.17),
            (0.22, 0.31),
            (0.17, 0.5),
            (0.22, 0.69),
            (0.35, 0.83),
            (0.55, 0.88),
        ],
        fg,
    );
    pen.circle((0.36, 0.5), 0.07, fg);
    let accent = pen.accent;
    for (a, b) in [(0.04, 0.34), (0.42, 0.58), (0.66, 0.96)] {
        pen.line(&[(0.55, a), (0.55, b)], accent);
    }
}

/// A block with a hatched opening in it.
fn breakout_view(pen: &Pen) {
    let fg = pen.fg;
    pen.closed(&[(0.08, 0.2), (0.92, 0.2), (0.92, 0.8), (0.08, 0.8)], fg);
    let accent = pen.accent;
    pen.line(
        &[
            (0.3, 0.2),
            (0.27, 0.4),
            (0.38, 0.56),
            (0.56, 0.62),
            (0.72, 0.5),
            (0.75, 0.33),
            (0.7, 0.2),
        ],
        accent,
    );
    pen.line(&[(0.32, 0.44), (0.52, 0.22)], accent);
    pen.line(&[(0.45, 0.57), (0.7, 0.3)], accent);
}

fn dim_slope(pen: &Pen) {
    pen.line(
        &[(0.08, 0.85), (0.92, 0.85), (0.92, 0.5), (0.08, 0.85)],
        pen.fg,
    );
    let accent = pen.accent;
    pen.line(&[(0.2, 0.4), (0.7, 0.4), (0.2, 0.18), (0.2, 0.4)], accent);
}

fn dim_taper(pen: &Pen) {
    let fg = pen.fg;
    pen.closed(&[(0.1, 0.35), (0.9, 0.5), (0.9, 0.75), (0.1, 0.9)], fg);
    let accent = pen.accent;
    pen.closed(&[(0.25, 0.08), (0.7, 0.18), (0.25, 0.28)], accent);
    pen.line(&[(0.12, 0.18), (0.85, 0.18)], accent);
}

fn dim_curve(pen: &Pen) {
    let arc = |r: f32| -> Vec<(f32, f32)> {
        (0..=8)
            .map(|i| {
                let a = std::f32::consts::PI * (1.15 + 0.7 * i as f32 / 8.0);
                (0.5 + r * a.cos(), 0.95 + r * a.sin())
            })
            .collect()
    };
    pen.line(&arc(0.45), pen.fg);
    let accent = pen.accent;
    let outer = arc(0.75);
    pen.line(&outer, accent);
    pen.arrow(outer[1], outer[0], accent);
    pen.arrow(outer[7], outer[8], accent);
}

/// A sheet whose title block comes in.
fn sheet_template(pen: &Pen) {
    let fg = pen.fg;
    pen.closed(
        &[(0.08, 0.15), (0.92, 0.15), (0.92, 0.88), (0.08, 0.88)],
        fg,
    );
    let accent = pen.accent;
    pen.closed(
        &[(0.5, 0.64), (0.92, 0.64), (0.92, 0.88), (0.5, 0.88)],
        accent,
    );
    pen.line(&[(0.5, 0.76), (0.92, 0.76)], accent);
    pen.arrow((0.7, 0.25), (0.7, 0.58), accent);
}

/// Two sheets, one of them going out.
fn export_pdf(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.3, 0.1), (0.3, 0.06), (0.8, 0.06), (0.8, 0.62)], fg);
    pen.closed(&[(0.14, 0.2), (0.64, 0.2), (0.64, 0.92), (0.14, 0.92)], fg);
    pen.line(&[(0.24, 0.36), (0.54, 0.36)], fg);
    pen.line(&[(0.24, 0.48), (0.54, 0.48)], fg);
    pen.arrow((0.4, 0.74), (0.94, 0.74), accent);
}

/// A table that comes in from a file.
fn table_file(pen: &Pen) {
    let fg = pen.fg;
    pen.closed(&[(0.1, 0.42), (0.9, 0.42), (0.9, 0.9), (0.1, 0.9)], fg);
    pen.line(&[(0.1, 0.58), (0.9, 0.58)], fg);
    pen.line(&[(0.1, 0.74), (0.9, 0.74)], fg);
    pen.line(&[(0.45, 0.42), (0.45, 0.9)], fg);
    pen.arrow((0.5, 0.06), (0.5, 0.36), pen.accent);
}

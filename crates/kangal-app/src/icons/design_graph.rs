// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of core module `design_graph`: blocks whose wire comes back to
//! the first one.

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("new_design_graph", new_graph);
    r.icon("graph_documents", documents);
    r.icon("graph_run", |pen| {
        circle(pen);
        play(pen, 0.0);
    });
    r.icon("graph_run_once", |pen| {
        play(pen, -0.1);
        pen.line(&[(0.72, 0.3), (0.72, 0.7)], pen.fg);
    });
    r.icon("graph_example", blocks);
    r.icon("graph_chain", chain);
    r.icon("graph_fill", fill);
    r.icon("ana_chain", |pen| {
        chain(pen);
        play(pen, 0.0);
    });
    r.icon("graph_compare", compare);
    r.icon("graph_apply", apply);
    r.icon("graph_put", put);
    r.icon("graph_clear", clear);
    r.workbench_icon("wb_design_graph", blocks);
}

/// Two blocks, and the wire that carries the round before back.
fn blocks(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.1, 0.22), (0.4, 0.22), (0.4, 0.48), (0.1, 0.48)], fg);
    pen.closed(&[(0.6, 0.22), (0.9, 0.22), (0.9, 0.48), (0.6, 0.48)], fg);
    pen.line(&[(0.4, 0.35), (0.6, 0.35)], fg);
    pen.line(&[(0.75, 0.48), (0.75, 0.78), (0.25, 0.78)], accent);
    pen.arrow((0.25, 0.78), (0.25, 0.5), accent);
}

/// Three blocks one after the other.
fn chain(pen: &Pen) {
    for (x, y) in [(0.06, 0.14), (0.38, 0.4), (0.7, 0.66)] {
        pen.closed(
            &[(x, y), (x + 0.24, y), (x + 0.24, y + 0.2), (x, y + 0.2)],
            pen.fg,
        );
    }
    pen.arrow((0.18, 0.34), (0.38, 0.5), pen.accent);
    pen.arrow((0.5, 0.6), (0.7, 0.76), pen.accent);
}

/// A block, and what goes into its open inputs.
fn fill(pen: &Pen) {
    pen.closed(&[(0.46, 0.2), (0.9, 0.2), (0.9, 0.8), (0.46, 0.8)], pen.fg);
    for y in [0.36, 0.64] {
        pen.arrow((0.1, y), (0.44, y), pen.accent);
    }
}

fn new_graph(pen: &Pen) {
    pen.closed(
        &[
            (0.16, 0.08),
            (0.66, 0.08),
            (0.84, 0.26),
            (0.84, 0.92),
            (0.16, 0.92),
        ],
        pen.fg,
    );
    pen.closed(
        &[(0.28, 0.42), (0.44, 0.42), (0.44, 0.56), (0.28, 0.56)],
        pen.accent,
    );
    pen.closed(
        &[(0.56, 0.42), (0.72, 0.42), (0.72, 0.56), (0.56, 0.56)],
        pen.accent,
    );
    pen.line(&[(0.44, 0.49), (0.56, 0.49)], pen.accent);
    pen.line(
        &[(0.64, 0.56), (0.64, 0.74), (0.36, 0.74), (0.36, 0.56)],
        pen.accent,
    );
}

fn documents(pen: &Pen) {
    pen.closed(
        &[(0.1, 0.14), (0.48, 0.14), (0.48, 0.62), (0.1, 0.62)],
        pen.fg,
    );
    pen.line(&[(0.18, 0.3), (0.4, 0.3)], pen.fg);
    pen.line(&[(0.18, 0.44), (0.4, 0.44)], pen.fg);
    pen.arrow((0.3, 0.62), (0.6, 0.8), pen.accent);
    pen.closed(
        &[(0.62, 0.66), (0.9, 0.66), (0.9, 0.9), (0.62, 0.9)],
        pen.accent,
    );
}

fn play(pen: &Pen, dx: f32) {
    pen.closed(
        &[(0.4 + dx, 0.3), (0.7 + dx, 0.5), (0.4 + dx, 0.7)],
        pen.accent,
    );
}

fn circle(pen: &Pen) {
    let at = |i: usize| {
        let a = i as f32 * std::f32::consts::TAU / 24.0;
        (0.5 + 0.4 * a.cos(), 0.5 + 0.4 * a.sin())
    };
    let points: Vec<(f32, f32)> = (0..24).map(at).collect();
    pen.closed(&points, pen.fg);
}

fn compare(pen: &Pen) {
    pen.line(&[(0.12, 0.1), (0.12, 0.88), (0.9, 0.88)], pen.fg);
    let bars = [(0.28, 0.5), (0.48, 0.26), (0.68, 0.62)];
    for (x, top) in bars {
        let own = if top < 0.3 { pen.accent } else { pen.fg };
        pen.closed(
            &[(x, 0.88), (x, top), (x + 0.12, top), (x + 0.12, 0.88)],
            own,
        );
    }
}

/// The bars of Compare Designs, crossed out.
fn clear(pen: &Pen) {
    pen.line(&[(0.12, 0.1), (0.12, 0.88), (0.9, 0.88)], pen.fg);
    pen.closed(
        &[(0.26, 0.88), (0.26, 0.6), (0.4, 0.6), (0.4, 0.88)],
        pen.fg,
    );
    pen.line(&[(0.48, 0.2), (0.84, 0.6)], pen.accent);
    pen.line(&[(0.84, 0.2), (0.48, 0.6)], pen.accent);
}

/// A block whose value goes into a solid.
fn apply(pen: &Pen) {
    pen.closed(
        &[(0.08, 0.12), (0.4, 0.12), (0.4, 0.36), (0.08, 0.36)],
        pen.fg,
    );
    pen.arrow((0.24, 0.38), (0.44, 0.62), pen.accent);
    pen.closed(&[(0.46, 0.5), (0.9, 0.5), (0.9, 0.9), (0.46, 0.9)], pen.fg);
    pen.line(&[(0.46, 0.62), (0.9, 0.62)], pen.fg);
}

/// A block whose result goes down into a tray.
fn put(pen: &Pen) {
    pen.closed(
        &[(0.3, 0.12), (0.7, 0.12), (0.7, 0.36), (0.3, 0.36)],
        pen.fg,
    );
    pen.arrow((0.5, 0.36), (0.5, 0.74), pen.accent);
    let tray = [(0.15, 0.62), (0.15, 0.88), (0.85, 0.88), (0.85, 0.62)];
    pen.line(&tray, pen.fg);
}

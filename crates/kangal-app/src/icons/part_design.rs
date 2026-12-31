// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the commands of core module `part_design` (`kangal_commands::modules::part_design`).

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("sketch", sketch);
    r.icon("positioned_sketch", positioned_sketch);
    r.icon("pad", pad);
    r.icon("pocket", pocket);
    r.icon("pad_drafted_filleted", pad_drafted_filleted);
    r.icon("pocket_drafted_filleted", pocket_drafted_filleted);
    r.icon("multi_pad", multi_pad);
    r.icon("multi_pocket", multi_pocket);
    r.icon("shaft", shaft);
    r.icon("groove", groove);
    r.icon("exit_sketch", exit_sketch);
    r.icon("edge_chamfer", edge_chamfer);
    r.icon("hole", hole);
    r.icon("edge_fillet", edge_fillet);
    r.icon("variable_fillet", variable_fillet);
    r.icon("tritangent_fillet", tritangent_fillet);
    r.icon("face_fillet", face_fillet);
    r.icon("shell", shell);
    r.icon("thickness", thickness);
    r.icon("draft_angle", draft_angle);
    r.icon("stiffener", stiffener);
    r.icon("thread_tap", thread_tap);
    r.icon("rib", rib);
    r.icon("slot", slot);
    r.icon("multi_sections", multi_sections);
    r.icon("removed_multi_sections", removed_multi_sections);
    r.workbench_icon("wb_part_design", wb_part_design);
    r.icon("remove_face", remove_face);
    r.icon("replace_face", replace_face);
    r.icon("small_detail", small_detail);
    r.icon("remove_lump", remove_lump);
    r.icon("solid_combine", solid_combine);
}

fn sketch(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.06, 0.82), (0.32, 0.5), (0.94, 0.5), (0.68, 0.82)], fg);
    pen.line(
        &[(0.3, 0.72), (0.42, 0.58), (0.56, 0.68), (0.7, 0.56)],
        accent,
    );
    pen.line(&[(0.62, 0.36), (0.84, 0.1)], accent);
    pen.dot((0.6, 0.39), 0.04, accent);
}

fn positioned_sketch(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(
        &[(0.06, 0.86), (0.32, 0.54), (0.94, 0.54), (0.68, 0.86)],
        fg,
    );
    pen.arrow((0.38, 0.72), (0.86, 0.72), accent);
    pen.arrow((0.38, 0.72), (0.38, 0.14), accent);
    pen.dot((0.38, 0.72), 0.06, accent);
}

fn pad(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let base = [(0.06, 0.7), (0.38, 0.86), (0.7, 0.7), (0.38, 0.54)];
    let top = base.map(|(x, y)| (x, y - 0.32));
    pen.fill(&top, fg.gamma_multiply(0.25));
    pen.closed(&top, fg);
    for i in [0, 1, 2] {
        pen.line(&[base[i], top[i]], fg);
    }
    pen.line(&[base[0], base[1], base[2]], accent);
    pen.line(&[base[2], base[3], base[0]], accent.gamma_multiply(0.5));
    pen.arrow((0.88, 0.7), (0.88, 0.14), accent);
}

fn pocket(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A slab with a recess sunk into its top, and the cut going down.
    let top = [(0.06, 0.46), (0.42, 0.62), (0.78, 0.46), (0.42, 0.3)];
    let base = top.map(|(x, y)| (x, y + 0.24));
    pen.fill(&top, fg.gamma_multiply(0.25));
    pen.closed(&top, fg);
    for i in [0, 1, 2] {
        pen.line(&[top[i], base[i]], fg);
    }
    pen.line(&[base[0], base[1], base[2]], fg);
    // The recess: a smaller outline on the top, its far walls showing.
    let hole = [(0.26, 0.46), (0.42, 0.53), (0.58, 0.46), (0.42, 0.39)];
    pen.fill(&hole, accent.gamma_multiply(0.35));
    pen.closed(&hole, accent);
    let floor = hole.map(|(x, y)| (x, y + 0.1));
    pen.line(&[hole[0], floor[0], floor[1], floor[2], hole[2]], accent);
    pen.arrow((0.88, 0.12), (0.88, 0.58), accent);
}

fn pad_drafted_filleted(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A block whose walls lean in toward the top, its upper edges rounded.
    let base = [(0.06, 0.72), (0.4, 0.88), (0.74, 0.72), (0.4, 0.56)];
    let top = [(0.18, 0.34), (0.4, 0.44), (0.62, 0.34), (0.4, 0.24)];
    pen.fill(&top, fg.gamma_multiply(0.25));
    pen.closed(&top, fg);
    for i in [0, 1, 2] {
        pen.line(&[base[i], top[i]], fg);
    }
    pen.line(&[base[0], base[1], base[2]], fg);
    pen.line(&[(0.16, 0.3), (0.4, 0.19), (0.64, 0.3)], accent);
    pen.line(&[(0.86, 0.72), (0.86, 0.16)], accent);
    pen.line(&[(0.86, 0.72), (0.96, 0.16)], accent.gamma_multiply(0.6));
}

fn pocket_drafted_filleted(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A slab with a recess whose walls lean in toward its floor.
    let top = [(0.06, 0.46), (0.42, 0.62), (0.78, 0.46), (0.42, 0.3)];
    let base = top.map(|(x, y)| (x, y + 0.24));
    pen.fill(&top, fg.gamma_multiply(0.25));
    pen.closed(&top, fg);
    for i in [0, 1, 2] {
        pen.line(&[top[i], base[i]], fg);
    }
    pen.line(&[base[0], base[1], base[2]], fg);
    let hole = [(0.22, 0.46), (0.42, 0.55), (0.62, 0.46), (0.42, 0.37)];
    pen.fill(&hole, accent.gamma_multiply(0.35));
    pen.closed(&hole, accent);
    let floor = [(0.32, 0.54), (0.42, 0.59), (0.52, 0.54)];
    pen.line(&[hole[0], floor[0], floor[1], floor[2], hole[2]], accent);
    pen.line(&[(0.88, 0.12), (0.88, 0.58)], accent);
    pen.line(&[(0.88, 0.12), (0.96, 0.58)], accent.gamma_multiply(0.6));
}

fn multi_pad(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // Two blocks from one sketch, extruded to different heights.
    let tall = [(0.06, 0.62), (0.24, 0.7), (0.42, 0.62), (0.24, 0.54)];
    let tall_top = tall.map(|(x, y)| (x, y - 0.46));
    let low = [(0.5, 0.8), (0.68, 0.88), (0.86, 0.8), (0.68, 0.72)];
    let low_top = low.map(|(x, y)| (x, y - 0.24));
    for (base, top) in [(tall, tall_top), (low, low_top)] {
        pen.fill(&top, fg.gamma_multiply(0.25));
        pen.closed(&top, fg);
        for i in [0, 1, 2] {
            pen.line(&[base[i], top[i]], fg);
        }
        pen.line(&[base[0], base[1], base[2]], accent);
    }
}

fn multi_pocket(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A slab with two recesses of different depths.
    let top = [(0.06, 0.46), (0.42, 0.62), (0.78, 0.46), (0.42, 0.3)];
    let base = top.map(|(x, y)| (x, y + 0.24));
    pen.fill(&top, fg.gamma_multiply(0.25));
    pen.closed(&top, fg);
    for i in [0, 1, 2] {
        pen.line(&[top[i], base[i]], fg);
    }
    pen.line(&[base[0], base[1], base[2]], fg);
    for (cx, depth) in [(0.28, 0.06), (0.54, 0.16)] {
        let hole = [(cx - 0.1, 0.46), (cx, 0.5), (cx + 0.1, 0.46), (cx, 0.42)];
        pen.fill(&hole, accent.gamma_multiply(0.35));
        pen.closed(&hole, accent);
        pen.line(&[hole[0], (hole[0].0, hole[0].1 + depth)], accent);
    }
}

fn shaft(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A profile beside a dash-dot axis, its mirror image showing
    // where it goes, and the turn around the axis.
    axis_line(pen, 0.5, 0.04, 0.96, fg);
    let profile = [(0.58, 0.26), (0.84, 0.26), (0.84, 0.7), (0.58, 0.7)];
    pen.fill(&profile, accent.gamma_multiply(0.35));
    pen.closed(&profile, accent);
    pen.dashed(&profile.map(|(x, y)| (1.0 - x, y)), fg);
    ellipse_arrow(pen, (0.5, 0.84), (0.4, 0.1), 200.0, 340.0, accent);
}

fn groove(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A turned part with a ring cut into it, around its axis.
    let (top, bottom) = (0.16, 0.86);
    ellipse(pen, (0.5, top), (0.32, 0.08), 0.0, 360.0, fg);
    ellipse(pen, (0.5, bottom), (0.32, 0.08), 180.0, 360.0, fg);
    pen.line(&[(0.18, top), (0.18, 0.42)], fg);
    pen.line(&[(0.82, top), (0.82, 0.42)], fg);
    pen.line(&[(0.18, 0.62), (0.18, bottom)], fg);
    pen.line(&[(0.82, 0.62), (0.82, bottom)], fg);
    // The groove: the sides step in, a ring at the bottom of the cut.
    pen.line(
        &[(0.18, 0.42), (0.32, 0.46), (0.32, 0.58), (0.18, 0.62)],
        accent,
    );
    pen.line(
        &[(0.82, 0.42), (0.68, 0.46), (0.68, 0.58), (0.82, 0.62)],
        accent,
    );
    ellipse(pen, (0.5, 0.58), (0.18, 0.05), 180.0, 360.0, accent);
    axis_line(pen, 0.5, 0.02, 0.98, fg.gamma_multiply(0.6));
}

fn exit_sketch(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(
        &[(0.06, 0.88), (0.28, 0.62), (0.76, 0.62), (0.54, 0.88)],
        fg,
    );
    pen.arrow((0.41, 0.75), (0.86, 0.14), accent);
}

fn edge_chamfer(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // An end view of a bar: one corner cut off by a straight bevel.
    let d = 0.34;
    let outline = [
        (0.14, 0.86),
        (0.14, 0.14),
        (0.86 - d, 0.14),
        (0.86, 0.14 + d),
        (0.86, 0.86),
    ];
    pen.fill(&outline, fg.gamma_multiply(0.3));
    pen.closed(&outline, fg);
    pen.line(&[(0.86 - d, 0.14), (0.86, 0.14 + d)], accent);
}

fn hole(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A slab with a round hole drilled into its top along an axis.
    let top = [(0.04, 0.5), (0.5, 0.7), (0.96, 0.5), (0.5, 0.3)];
    let base = top.map(|(x, y)| (x, y + 0.2));
    pen.fill(&top, fg.gamma_multiply(0.25));
    pen.closed(&top, fg);
    for i in [0, 1, 2] {
        pen.line(&[top[i], base[i]], fg);
    }
    pen.line(&[base[0], base[1], base[2]], fg);
    ellipse(pen, (0.5, 0.5), (0.18, 0.08), 0.0, 360.0, accent);
    pen.line(&[(0.32, 0.5), (0.32, 0.66)], accent);
    pen.line(&[(0.68, 0.5), (0.68, 0.66)], accent);
    ellipse(pen, (0.5, 0.66), (0.18, 0.08), 180.0, 360.0, accent);
    axis_line(pen, 0.5, 0.04, 0.96, fg.gamma_multiply(0.6));
}

fn edge_fillet(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // An end view of a bar: one corner rounded by a quarter circle.
    let d = 0.34;
    let c = (0.86 - d, 0.14 + d);
    let mut outline: Vec<Pt> = vec![(0.14, 0.86), (0.14, 0.14), (0.86 - d, 0.14)];
    let round: Vec<Pt> = (0..=8)
        .map(|k| Pen::polar(c, d, FRAC_PI_2 * (1.0 - k as f32 / 8.0)))
        .collect();
    outline.extend(&round);
    outline.push((0.86, 0.86));
    pen.fill(&outline, fg.gamma_multiply(0.3));
    pen.closed(&outline, fg);
    pen.line(&round, accent);
}

fn variable_fillet(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A block seen from the front with its top edge rounded by a band that
    // is narrow at the left and wide at the right; dots at the two radii.
    let body = [(0.08, 0.3), (0.92, 0.1), (0.92, 0.88), (0.08, 0.88)];
    pen.fill(&body, fg.gamma_multiply(0.3));
    pen.closed(&body, fg);
    let band = [(0.08, 0.3), (0.92, 0.1), (0.92, 0.46), (0.08, 0.38)];
    pen.fill(&band, accent.gamma_multiply(0.35));
    pen.line(&[band[0], band[1]], accent);
    pen.line(&[band[3], band[2]], accent);
    pen.dot((0.08, 0.34), 0.05, accent);
    pen.dot((0.92, 0.28), 0.07, accent);
}

fn tritangent_fillet(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A rib seen end on, standing on a plate: its top is a half circle
    // touching both sides; dots where the round meets them and at its top.
    let (l, r, top) = (0.34, 0.66, 0.3);
    let c = (0.5, top + (r - l) / 2.0);
    let rad = (r - l) / 2.0;
    let arc: Vec<Pt> = (0..=12)
        .map(|k| Pen::polar(c, rad, std::f32::consts::PI * (1.0 - k as f32 / 12.0)))
        .collect();
    let mut outline: Vec<Pt> = vec![(0.06, 0.92), (0.06, 0.72), (l, 0.72)];
    outline.extend(&arc);
    outline.extend([(r, 0.72), (0.94, 0.72), (0.94, 0.92)]);
    pen.fill(&outline, fg.gamma_multiply(0.3));
    pen.closed(&outline, fg);
    pen.line(&arc, accent);
    pen.dot((l, c.1), 0.04, accent);
    pen.dot((r, c.1), 0.04, accent);
    pen.dot((0.5, top), 0.04, accent);
}

fn face_fillet(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A floor and a wall seen end on with a small step in their corner; the
    // round passes over the step, with the ball that makes it dashed as a
    // thin circle, and dots where it touches the two faces.
    let part = [
        (0.06, 0.94),
        (0.06, 0.76),
        (0.64, 0.76),
        (0.64, 0.66),
        (0.74, 0.66),
        (0.74, 0.06),
        (0.94, 0.06),
        (0.94, 0.94),
    ];
    pen.fill(&part, fg.gamma_multiply(0.3));
    pen.closed(&part, fg);
    let r = 0.44;
    let c = (0.74 - r, 0.76 - r);
    ellipse(
        pen,
        c,
        (r * 0.96, r * 0.96),
        0.0,
        360.0,
        fg.gamma_multiply(0.45),
    );
    let round: Vec<Pt> = (0..=10)
        .map(|k| Pen::polar(c, r, -FRAC_PI_2 * (k as f32 / 10.0)))
        .collect();
    pen.line(&round, accent);
    pen.dot((0.74, c.1), 0.05, accent);
    pen.dot((c.0, 0.76), 0.05, accent);
}

fn shell(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A box seen from above, hollowed: its top face removed shows the thin
    // rim of the walls and the cavity inside.
    let top = [(0.06, 0.4), (0.5, 0.6), (0.94, 0.4), (0.5, 0.2)];
    let base = top.map(|(x, y)| (x, y + 0.3));
    let sides = [top[0], top[1], top[2], base[2], base[1], base[0]];
    pen.fill(&sides, fg.gamma_multiply(0.3));
    pen.fill(&top, fg.gamma_multiply(0.3));
    pen.closed(&top, fg);
    for i in [0, 1, 2] {
        pen.line(&[top[i], base[i]], fg);
    }
    pen.line(&[base[0], base[1], base[2]], fg);
    // The opening, a little inside the rim; the far inner corner goes down
    // to the cavity's floor.
    let c = (0.5, 0.4);
    let inner = top.map(|(x, y)| (c.0 + (x - c.0) * 0.72, c.1 + (y - c.1) * 0.72));
    pen.fill(&inner, fg.gamma_multiply(0.65));
    pen.line(&[inner[3], (inner[3].0, inner[3].1 + 0.16)], accent);
    pen.closed(&inner, accent);
}

fn thickness(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A slab whose top face is lifted by a layer of material: the slab in
    // the body colour, the added layer outlined in the accent colour.
    let top = [(0.06, 0.56), (0.5, 0.76), (0.94, 0.56), (0.5, 0.36)];
    let base = top.map(|(x, y)| (x, y + 0.16));
    let sides = [top[0], top[1], top[2], base[2], base[1], base[0]];
    pen.fill(&sides, fg.gamma_multiply(0.3));
    for i in [0, 1, 2] {
        pen.line(&[top[i], base[i]], fg);
    }
    pen.line(&[base[0], base[1], base[2]], fg);
    pen.line(&[top[0], top[1], top[2]], fg);
    // The layer: the top moved up, its sides down to the old top.
    let lift = top.map(|(x, y)| (x, y - 0.2));
    let layer = [lift[0], lift[1], lift[2], top[2], top[1], top[0]];
    pen.fill(&layer, accent.gamma_multiply(0.35));
    pen.fill(&lift, accent.gamma_multiply(0.2));
    pen.closed(&lift, accent);
    for i in [0, 1, 2] {
        pen.line(&[lift[i], top[i]], accent);
    }
    pen.arrow((0.5, 0.5), (0.5, 0.06), accent);
}

fn draft_angle(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A block seen from the front whose side walls lean in towards the top
    // (the drafted shape, accent outline) over the square block it came
    // from (body colour); the pulling arrow points up out of the mould.
    pen.closed(
        &[(0.14, 0.92), (0.86, 0.92), (0.86, 0.38), (0.14, 0.38)],
        fg,
    );
    let drafted = [(0.14, 0.92), (0.86, 0.92), (0.74, 0.38), (0.26, 0.38)];
    pen.fill(&drafted, accent.gamma_multiply(0.3));
    pen.closed(&drafted, accent);
    // The angle between the old wall and the drafted one.
    pen.line(&[(0.86, 0.6), (0.81, 0.62)], accent);
    pen.arrow((0.5, 0.34), (0.5, 0.04), accent);
}

fn stiffener(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // An L bracket seen from the side (body colour) with the triangular rib
    // filling its inner corner (accent), and the profile line the rib was
    // made from, prolonged past the material at both ends.
    pen.closed(
        &[
            (0.1, 0.9),
            (0.9, 0.9),
            (0.9, 0.76),
            (0.24, 0.76),
            (0.24, 0.1),
            (0.1, 0.1),
        ],
        fg,
    );
    let rib = [(0.24, 0.76), (0.7, 0.76), (0.24, 0.3)];
    pen.fill(&rib, accent.gamma_multiply(0.3));
    pen.closed(&rib, accent);
    pen.line(&[(0.16, 0.22), (0.78, 0.84)], accent);
}

fn thread_tap(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A shaft seen from the side (body colour): its outline and the end
    // face at the top. The lower part carries the cosmetic thread, slanted
    // accent lines across the shaft, the way a thread is drawn on a part.
    pen.closed(&[(0.3, 0.14), (0.7, 0.14), (0.7, 0.9), (0.3, 0.9)], fg);
    pen.line(&[(0.3, 0.24), (0.7, 0.24)], fg);
    for i in 0..5 {
        let y = 0.4 + 0.1 * i as f32;
        pen.line(&[(0.3, y + 0.05), (0.7, y - 0.05)], accent);
    }
    // The thread depth, measured from the end face.
    pen.line(&[(0.82, 0.14), (0.82, 0.9)], accent);
    pen.line(&[(0.76, 0.9), (0.88, 0.9)], accent);
}

fn rib(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    use std::f32::consts::FRAC_PI_2;
    // A bent pipe: the center curve (body colour), a line, a quarter turn
    // and a line, with the tube swept along it on both sides (accent), the
    // round profile at its start and the flat end cap at the top.
    let c = (0.5, 0.48);
    pen.line(&[(0.14, 0.78), (0.5, 0.78)], fg);
    pen.arc(c, 0.3, -FRAC_PI_2, 0.0, fg);
    pen.line(&[(0.8, 0.48), (0.8, 0.12)], fg);
    for (r, y) in [(0.4, 0.88), (0.2, 0.68)] {
        pen.line(&[(0.14, y), (0.5, y)], accent);
        pen.arc(c, r, -FRAC_PI_2, 0.0, accent);
        pen.line(&[(0.5 + r, 0.48), (0.5 + r, 0.12)], accent);
    }
    ellipse(pen, (0.14, 0.78), (0.05, 0.1), 0.0, 360.0, accent);
    pen.line(&[(0.7, 0.12), (0.9, 0.12)], accent);
}

fn slot(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    use std::f32::consts::PI;
    // A block seen from above (body colour) with a curved groove cut into
    // it (accent): a half turn that runs in and out at the front edge,
    // and its center curve dashed between the groove's walls.
    pen.closed(&[(0.1, 0.1), (0.9, 0.1), (0.9, 0.9), (0.1, 0.9)], fg);
    let c = (0.5, 0.9);
    pen.arc(c, 0.4, 0.0, PI, accent);
    pen.arc(c, 0.2, 0.0, PI, accent);
    for k in 0..6 {
        let a0 = PI * (2 * k) as f32 / 12.0 + 0.05;
        pen.arc(c, 0.3, a0, a0 + PI / 12.0, accent);
    }
}

fn multi_sections(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A square section at the bottom and a round one above it (body
    // colour), seen from slightly above, joined by the skin through them
    // (accent): the lines from the square's outer corners to the circle's
    // sides, and a section halfway up.
    pen.closed(&[(0.14, 0.8), (0.5, 0.92), (0.86, 0.8), (0.5, 0.68)], fg);
    ellipse(pen, (0.5, 0.2), (0.24, 0.08), 0.0, 360.0, fg);
    pen.line(&[(0.14, 0.8), (0.26, 0.2)], accent);
    pen.line(&[(0.86, 0.8), (0.74, 0.2)], accent);
    pen.line(&[(0.5, 0.92), (0.5, 0.28)], accent);
    ellipse(pen, (0.5, 0.52), (0.31, 0.1), 180.0, 360.0, accent);
}

fn removed_multi_sections(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A block seen from the front (body colour) with a funnel cut through
    // it (accent): the wide opening at the top, the narrow one at the
    // bottom and the walls between them.
    pen.closed(&[(0.1, 0.22), (0.9, 0.22), (0.9, 0.88), (0.1, 0.88)], fg);
    ellipse(pen, (0.5, 0.22), (0.28, 0.08), 0.0, 360.0, accent);
    ellipse(pen, (0.5, 0.88), (0.1, 0.04), 180.0, 360.0, accent);
    pen.line(&[(0.22, 0.22), (0.4, 0.88)], accent);
    pen.line(&[(0.78, 0.22), (0.6, 0.88)], accent);
}

/// The Part Design workbench: a solid block with a round boss on its top.
fn wb_part_design(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    block(pen, (0.08, 0.44), 0.48, fg, true);
    ellipse(pen, (0.42, 0.2), (0.16, 0.06), 0.0, 360.0, accent);
    pen.line(&[(0.26, 0.2), (0.26, 0.32)], accent);
    pen.line(&[(0.58, 0.2), (0.58, 0.32)], accent);
    ellipse(pen, (0.42, 0.32), (0.16, 0.06), 180.0, 360.0, accent);
}

fn remove_face(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A plate seen from the front (body colour) whose boss is gone: the
    // boss outlined in the accent colour, dashed away by a cross.
    let plate = [(0.06, 0.92), (0.94, 0.92), (0.94, 0.62), (0.06, 0.62)];
    pen.fill(&plate, fg.gamma_multiply(0.3));
    pen.closed(&plate, fg);
    let boss = [(0.34, 0.62), (0.34, 0.2), (0.66, 0.2), (0.66, 0.62)];
    pen.line(&boss, accent);
    pen.line(&[(0.38, 0.26), (0.62, 0.56)], accent);
    pen.line(&[(0.62, 0.26), (0.38, 0.56)], accent);
}

/// A plate with two small holes taken out, crossed, and a large one that stays.
pub(super) fn small_detail(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let plate = [(0.06, 0.84), (0.94, 0.84), (0.94, 0.16), (0.06, 0.16)];
    pen.fill(&plate, fg.gamma_multiply(0.3));
    pen.closed(&plate, fg);
    pen.circle((0.36, 0.5), 0.17, fg);
    for y in [0.34, 0.66] {
        pen.line(&[(0.68, y - 0.08), (0.84, y + 0.08)], accent);
        pen.line(&[(0.84, y - 0.08), (0.68, y + 0.08)], accent);
    }
}

fn replace_face(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A block seen from the front whose flat top runs up to a curved
    // surface (accent) above it: the walls lengthened to meet it.
    let wave: Vec<Pt> = (0..=12)
        .map(|k| {
            let x = 0.06 + 0.88 * k as f32 / 12.0;
            (
                x,
                0.3 - 0.12 * (std::f32::consts::PI * (x - 0.06) / 0.88).sin(),
            )
        })
        .collect();
    let mut body: Vec<Pt> = vec![(0.14, 0.92), (0.86, 0.92)];
    body.extend(
        wave.iter()
            .rev()
            .filter(|p| p.0 >= 0.14 && p.0 <= 0.86)
            .copied(),
    );
    pen.fill(&body, fg.gamma_multiply(0.3));
    pen.closed(&[(0.14, 0.92), (0.86, 0.92), (0.86, 0.6), (0.14, 0.6)], fg);
    pen.line(&wave, accent);
    pen.arrow((0.5, 0.56), (0.5, 0.28), accent);
}

fn remove_lump(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // Two separate blocks of one body: the left one kept (body colour), the
    // right one outlined in the accent colour and crossed out.
    let kept = [(0.06, 0.86), (0.42, 0.86), (0.42, 0.4), (0.06, 0.4)];
    pen.fill(&kept, fg.gamma_multiply(0.3));
    pen.closed(&kept, fg);
    let gone = [(0.58, 0.86), (0.94, 0.86), (0.94, 0.4), (0.58, 0.4)];
    pen.closed(&gone, accent);
    pen.line(&[(0.62, 0.46), (0.9, 0.8)], accent);
    pen.line(&[(0.9, 0.46), (0.62, 0.8)], accent);
}

fn solid_combine(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // Two profiles at right angles (body colour): a rectangle seen from
    // the front and a triangle seen from the side, and the solid common to
    // their extrusions (accent), a wedge.
    pen.closed(&[(0.06, 0.94), (0.46, 0.94), (0.46, 0.7), (0.06, 0.7)], fg);
    pen.closed(&[(0.54, 0.94), (0.94, 0.94), (0.54, 0.62)], fg);
    let top = [(0.2, 0.46), (0.62, 0.46), (0.8, 0.34), (0.38, 0.34)];
    let wedge = [(0.2, 0.46), (0.62, 0.46), (0.62, 0.12), (0.2, 0.12)];
    pen.fill(&wedge, accent.gamma_multiply(0.3));
    pen.closed(
        &[(0.2, 0.46), (0.62, 0.46), (0.62, 0.12), (0.2, 0.12)],
        accent,
    );
    pen.line(&[top[1], top[2], (0.62, 0.12)], accent);
    pen.line(&[(0.2, 0.12), top[3], top[2]], accent);
}

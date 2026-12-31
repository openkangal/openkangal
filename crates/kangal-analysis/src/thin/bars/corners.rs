// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the ends of two round pipes meet in a corner: a bend drawn as nothing
//! (docs/design/frame-case.md, "Pipes and bends"). Computed as it is drawn the
//! corner is stiff and says nothing of the stress in the bend, so either a bend is
//! laid in, or it is told.

use super::build::named;
use super::joints::{joints, Joint};
use super::stretch::{Run, Stretch, Turn};
use super::{BarPart, BarShape};
use crate::thin::several::Weld;
use crate::AnalysisError;
use glam::DVec3;
use kangal_shell::pipe::{bend_peak, Bend, Pipe};

/// Corners flatter than this go straight on, radians.
const FLAT: f64 = 0.035;
/// Radii that differ by less than this part of the outer one are the same.
const SAME: f64 = 1e-3;
/// The usual bend of a plant over the outer diameter of its pipe.
pub(super) const USUAL: f64 = 1.5;

/// Two pipes that meet with their ends.
struct Corner {
    bars: [usize; 2],
    /// Which end of each.
    ends: [usize; 2],
    at: DVec3,
    /// Along the first pipe into the corner, along the second out of it.
    ways: [DVec3; 2],
    /// Between both, radians.
    angle: f64,
    /// Both have the same radii and nothing else is joined there.
    is_plain: bool,
}

/// The end of a pipe that a joint at a part `t` of its length stands for: the end
/// itself, or its side so near to it that the other pipe covers it.
fn end_of(shape: &BarShape, t: f64) -> Option<usize> {
    let tube = shape.tube.as_ref()?;
    let slack = 1.1 * tube.outer / shape.length();
    if t <= slack && t < 0.5 {
        Some(0)
    } else if t >= 1.0 - slack {
        Some(1)
    } else {
        None
    }
}

/// Is the end held, or let go against the other pipe?
fn is_held(part: &BarPart, end: usize) -> bool {
    let own = &part.shape.end_faces[end];
    let hinges = part.hinges.iter().flat_map(|h| &h.faces);
    (part.restraints.iter())
        .flat_map(|r| &r.faces)
        .chain(hinges)
        .any(|f| own.contains(f))
}

fn found(parts: &[BarPart], all: &[Joint]) -> Vec<Corner> {
    let mut out = Vec::new();
    for (k, joint) in all.iter().enumerate() {
        let shapes = joint.bars.map(|n| parts[n].shape);
        let ends = [0, 1].map(|k| end_of(shapes[k], joint.at[k]));
        let ([Some(a), Some(b)], [Some(one), Some(two)]) = (ends, shapes.map(|s| s.tube.as_ref()))
        else {
            continue;
        };
        // A pipe beside the end of another that is not at its own end is a branch.
        if joint.at.iter().all(|t| *t > 0.0 && *t < 1.0) {
            continue;
        }
        let ends = [a, b];
        if (0..2).any(|k| is_held(&parts[joint.bars[k]], ends[k])) {
            continue;
        }
        let [Some(run_in), Some(run_on)] = shapes.map(|s| s.run.as_ref()) else {
            continue;
        };
        let ways = [run_in.out_of(a), -run_on.out_of(b)];
        let angle = ways[0].angle_between(ways[1]);
        if angle < FLAT {
            continue;
        }
        let shared = all.iter().enumerate().any(|(other, j)| {
            other != k
                && (0..2).any(|side| {
                    (0..2).any(|own| {
                        j.bars[side] == joint.bars[own]
                            && end_of(parts[j.bars[side]].shape, j.at[side]) == Some(ends[own])
                    })
                })
        });
        let alike = |a: f64, b: f64| (a - b).abs() < SAME * one.outer;
        let [p, q] = [0, 1].map(|k| shapes[k].ends[ends[k]]);
        // Where both lines come nearest to each other.
        let [u, v] = ways;
        let square = 1.0 - u.dot(v).powi(2);
        let gap = q - p;
        let s = (gap.dot(u) - gap.dot(v) * u.dot(v)) / square;
        let t = (gap.dot(u) * u.dot(v) - gap.dot(v)) / square;
        let (x, y) = (p + u * s, q + v * t);
        let near = square > 1e-6 && x.distance(y) < 0.2 * one.outer;
        out.push(Corner {
            bars: joint.bars,
            ends,
            at: if near { 0.5 * (x + y) } else { p },
            ways,
            angle,
            is_plain: near && !shared && alike(one.outer, two.outer) && alike(one.inner, two.inner),
        });
    }
    out
}

/// Those of a pipe; [`BarShape::follow_run`] afterwards.
fn stretches(shape: &mut BarShape) -> &mut Vec<Stretch> {
    &mut shape.run.get_or_insert(Run(Vec::new())).0
}

/// Ends the pipe at `x`, on its last straight stretch.
fn trimmed(shape: &mut BarShape, end: usize, x: DVec3) {
    let own = stretches(shape);
    let last = own.len() - 1;
    match end {
        0 => own[0].from = x,
        _ => own[last].to = x,
    }
    shape.ends[end] = x;
    shape.follow_run();
}

/// Lays a bend of `radius` into a corner; the first pipe carries it.
fn laid(
    parts: &[BarPart],
    shapes: &mut [BarShape],
    corner: &Corner,
    radius: f64,
) -> Result<(), AnalysisError> {
    let takes = radius * (0.5 * corner.angle).tan();
    let [into, on] = corner.ways;
    let places = [corner.at - into * takes, corner.at + on * takes];
    for k in 0..2 {
        let (n, end) = (corner.bars[k], corner.ends[k]);
        let way = stretches(&mut shapes[n]);
        let own = way[if end == 0 { 0 } else { way.len() - 1 }];
        let other = if end == 0 { own.to } else { own.from };
        let out = [into, -on][k];
        if own.turn.is_some() || (places[k] - other).dot(out) <= 0.0 {
            return Err(named(
                parts[n].name,
                format!(
                    "a bend with a radius of {radius:.1} mm takes {takes:.1} mm of straight pipe \
                     off each side of its corner, more than there is: take a smaller one, or \
                     draw the bend"
                ),
            ));
        }
        trimmed(&mut shapes[n], end, places[k]);
    }
    let middle = (on - into).normalize();
    let bend = Stretch {
        from: places[0],
        to: places[1],
        turn: Some(Turn {
            centre: corner.at + middle * (radius / (0.5 * corner.angle).cos()),
            axis: into.cross(on).normalize(),
            angle: corner.angle,
        }),
    };
    let first = &mut shapes[corner.bars[0]];
    match corner.ends[0] {
        0 => stretches(first).insert(0, bend.back()),
        _ => stretches(first).push(bend),
    }
    first.follow_run();
    first.ends[corner.ends[0]] = places[1];
    Ok(())
}

/// The shapes with their corners bent, when `bent` says over how many outer
/// diameters, and one line about the corners that stay stiff.
pub(super) fn rounded(
    parts: &[BarPart],
    welds: &[Weld],
    bent: Option<f64>,
) -> Result<(Vec<BarShape>, Option<String>), AnalysisError> {
    let corners = found(parts, &joints(parts, welds)?);
    let mut shapes: Vec<BarShape> = parts.iter().map(|p| p.shape.clone()).collect();
    let mut stiff: Vec<&Corner> = Vec::new();
    for corner in &corners {
        let outer = shapes[corner.bars[0]].tube.as_ref().map(|t| t.outer);
        match (bent, outer) {
            (Some(times), Some(outer)) if corner.is_plain => {
                laid(parts, &mut shapes, corner, 2.0 * times * outer)?;
            }
            _ => stiff.push(corner),
        }
    }
    Ok((shapes, told(parts, &stiff)))
}

/// What a real bend in the worst of these corners would do.
fn told(parts: &[BarPart], stiff: &[&Corner]) -> Option<String> {
    let of = |c: &&Corner| {
        let part = &parts[c.bars[0]];
        let tube = part.shape.tube.as_ref()?;
        let pipe = Pipe {
            outer: tube.outer,
            inner: tube.inner,
            young: part.material.young,
            poisson: part.material.poisson,
            pressure: 0.0,
        };
        let bend = Bend {
            radius: 2.0 * USUAL * tube.outer,
            angle: c.angle,
        };
        let oval = pipe.oval(bend, false);
        let peak = bend_peak(&oval, pipe.flatness(bend), pipe.poisson);
        Some((peak, c.bars))
    };
    let worst = stiff.iter().filter_map(of);
    let (peak, bars) = worst.max_by(|a, b| a.0.total_cmp(&b.0))?;
    let [one, two] = bars.map(|n| parts[n].name);
    let others = match stiff.len() {
        1 => String::new(),
        n => format!(" (and {} more corners)", n - 1),
    };
    Some(format!(
        "{one} and {two} meet in a stiff corner{others}: a bend there carries more stress than \
         shown, up to {peak:.1} times that of a straight pipe for one of {USUAL} diameters, and \
         it eases the forces on the supports; switch on Pipes and say its radius, or draw the bend"
    ))
}

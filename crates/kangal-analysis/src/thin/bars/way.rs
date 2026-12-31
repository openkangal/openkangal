// SPDX-License-Identifier: AGPL-3.0-or-later
//! The line and the sections of a slender solid that is bent, tapered or twisted.
//!
//! From one flat end the solid is walked through: cut square to the way, go to the
//! middle of the cut, turn as on an arc, and on by half the smaller side of the
//! section, until another flat end is met. Then the line is cut into even pieces, its
//! points are put on the middles of cuts square to it, and every piece gets the section
//! in its middle (docs/design/frame-case.md, "Bent and tapered bars").

use super::cut::{axes, cut, Slice};
use super::section::{of_slice, on_faces};
use super::shape::refused;
use crate::AnalysisError;
use glam::{DQuat, DVec3};
use kangal_geom::brep::{FaceId, Solid};
use kangal_geom::geom::Mesh;
use kangal_shell::Section;
use std::f64::consts::FRAC_PI_2;

/// Steps by the smaller side of the section, and so many at most.
const STEP: f64 = 0.5;
const STEPS: usize = 4000;
/// Shorter than so many larger sides it is no bar.
const SLENDER: f64 = 5.0;
/// Below this many the study says that it is short.
const LONG: f64 = 10.0;
/// The area may change by this part from step to step.
const SUDDEN: f64 = 0.2;
/// The cosine of the largest angle between the line and its end: 5 degrees.
const SQUARE: f64 = 0.996;
/// Pieces of a line, and for each quarter turn.
const PIECES: f64 = 24.0;
const MOST_PIECES: f64 = 96.0;
/// Sections are one when they differ by less than this part.
const EVEN: f64 = 0.005;
/// What the bar may miss of the volume of the solid.
const VOLUME: f64 = 0.02;
/// Above this the slant of the sides is told of: 5 degrees.
const SLANT: f64 = 0.0875;
/// Flat faces tried as the first end.
const TRIED: usize = 40;

/// The line of a bar in straight pieces.
#[derive(Clone, Debug)]
pub(super) struct Way {
    /// From the first end to the second.
    pub points: Vec<DVec3>,
    /// Where the section's `z` points, for each piece.
    pub ups: Vec<DVec3>,
    /// One for each piece, or one for all.
    pub sections: Vec<Section>,
    /// For each piece the way to the middle of the bend, and its radius; empty for a
    /// straight line.
    pub bends: Vec<(DVec3, f64)>,
}

pub(super) struct Found {
    pub way: Way,
    pub end_faces: [Vec<FaceId>; 2],
    pub notes: Vec<String>,
}

/// A flat face: where its middle is, its area, and out of the solid.
struct Flat {
    face: FaceId,
    middle: DVec3,
    area: f64,
    out: DVec3,
}

fn flats(solid: &Solid, skin: &Mesh) -> Vec<Flat> {
    let mut sums = vec![(DVec3::ZERO, 0.0); solid.faces.len()];
    for t in &skin.tris {
        let area = 0.5 * (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]).length();
        let own = &mut sums[t.face as usize];
        own.0 += (t.p[0] + t.p[1] + t.p[2]) * (area / 3.0);
        own.1 += area;
    }
    let one = |(face, (sum, area)): (usize, (DVec3, f64))| {
        let plane = solid.faces[face].plane()?;
        (area > 0.0).then(|| Flat {
            face,
            middle: sum / area,
            area,
            out: plane.x.cross(plane.y),
        })
    };
    let mut out: Vec<Flat> = sums.into_iter().enumerate().filter_map(one).collect();
    out.sort_by(|a, b| a.area.total_cmp(&b.area));
    out
}

/// The part of the cut whose middle is nearest to `at`, and that middle.
fn nearest(skin: &Mesh, at: DVec3, along: DVec3, up: DVec3) -> Option<(Slice, DVec3)> {
    let [y, z] = axes(along, up);
    let all = cut(skin, at, along, up).into_iter().map(|s| {
        let x = y * s.middle[0] + z * s.middle[1];
        (s, x)
    });
    let best = all.min_by(|a, b| a.1.length().total_cmp(&b.1.length()));
    best.map(|(s, x)| (s, at + x))
}

/// The direction at the end of a chord of an arc that begins with `d`.
fn onward(d: DVec3, chord: DVec3) -> DVec3 {
    let t = chord.normalize_or(d);
    (t * (2.0 * t.dot(d)) - d).normalize_or(d)
}

/// `up` carried from one direction to the next without twist.
fn carried(up: DVec3, from: DVec3, to: DVec3) -> DVec3 {
    let turned = DQuat::from_rotation_arc(from, to) * up;
    axes(to, turned)[1]
}

/// Where a walk ended.
struct Walk {
    points: Vec<DVec3>,
    ends: [usize; 2],
    length: f64,
}

/// Why a walk did not reach another end; the length it came.
struct Lost(f64, &'static str);

const CHANGES: &str = "holes, steps or lugs change it on its way; use a Static study, or a Thin \
                       Part study for thin walls";

/// Walks from the flat face `from` to another one.
fn walk(
    skin: &Mesh,
    flats: &[Flat],
    from: usize,
    up: DVec3,
    stopped: fn() -> bool,
) -> Result<Walk, Lost> {
    let first = &flats[from];
    let mut d = -first.out;
    let mut up = up;
    let mut p = first.middle;
    let mut points = vec![p];
    let mut length = 0.0;
    let near = 1e-3 * first.area.sqrt();
    let Some((start, _)) = nearest(skin, p + d * near, d, up) else {
        return Err(Lost(0.0, CHANGES));
    };
    if (start.area / first.area - 1.0).abs() > 0.05 {
        return Err(Lost(0.0, CHANGES));
    }
    let mut area = start.area;
    let [small, mut large] = start.sides();
    if small <= 0.0 {
        return Err(Lost(0.0, CHANGES));
    }
    let mut step = STEP * small;
    for n in 0..STEPS {
        if n % 16 == 0 && stopped() {
            return Err(Lost(length, CHANGES));
        }
        let reached = (0..flats.len()).find(|k| {
            let end = &flats[*k];
            let left = end.middle - p;
            *k != from && end.out.dot(d) > 0.9 && left.length() < 1.2 * step && left.dot(d) >= 0.0
        });
        if let Some(to) = reached {
            let end = &flats[to];
            let left = end.middle - p;
            length += left.length();
            if left.length() < 0.3 * step && points.len() > 1 {
                points.pop();
            }
            let last = points[points.len() - 1];
            points.push(end.middle);
            if onward(d, end.middle - last)
                .dot(end.out)
                .min(d.dot(end.out))
                < 0.9
            {
                return Err(Lost(length, CHANGES));
            }
            if length < SLENDER * large {
                return Err(Lost(
                    length,
                    "it is less than five times as long as it is wide",
                ));
            }
            return Ok(Walk {
                points,
                ends: [from, to],
                length,
            });
        }
        // Where the cut goes, and the way there, hang on each other.
        let mut at = p + d * step;
        let mut way = d;
        let mut found = None;
        for _ in 0..3 {
            let Some((slice, middle)) = nearest(skin, at, way, up) else {
                return Err(Lost(length, CHANGES));
            };
            if middle.distance(at) > large {
                return Err(Lost(length, CHANGES));
            }
            way = onward(d, middle - p);
            at = middle;
            found = Some(slice);
        }
        let Some(slice) = found else {
            return Err(Lost(length, CHANGES));
        };
        if (slice.area / area - 1.0).abs() > SUDDEN {
            return Err(Lost(length, CHANGES));
        }
        area = slice.area;
        let sides = slice.sides();
        large = large.max(sides[1]);
        step = STEP * sides[0].max(0.1 * small);
        length += at.distance(p);
        up = carried(up, d, way);
        (p, d) = (at, way);
        points.push(p);
    }
    Err(Lost(length, CHANGES))
}

/// `count` even stretches of a line of points.
fn evenly(points: &[DVec3], length: f64, count: usize) -> Vec<DVec3> {
    let mut out = Vec::with_capacity(count + 1);
    let (mut k, mut before) = (0, 0.0);
    for n in 0..count {
        let want = length * n as f64 / count as f64;
        loop {
            let own = points[k].distance(points[k + 1]);
            if before + own >= want || k + 2 == points.len() {
                let t = if own > 0.0 {
                    (want - before) / own
                } else {
                    0.0
                };
                out.push(points[k].lerp(points[k + 1], t.clamp(0.0, 1.0)));
                break;
            }
            before += own;
            k += 1;
        }
    }
    out.push(points[points.len() - 1]);
    out
}

/// The directions of the line at its points; at its ends those given.
fn tangents(points: &[DVec3], ends: [DVec3; 2]) -> Vec<DVec3> {
    let last = points.len() - 1;
    let one = |k: usize| match k {
        0 => ends[0],
        k if k == last => ends[1],
        k => (points[k + 1] - points[k - 1]).normalize_or(ends[0]),
    };
    (0..=last).map(one).collect()
}

fn volume(skin: &Mesh) -> f64 {
    let own = skin.tris.iter();
    own.map(|t| t.p[0].dot(t.p[1].cross(t.p[2])) / 6.0)
        .sum::<f64>()
        .abs()
}

/// The line of `solid`, whose `skin` is fine, from the longest walk between two of its
/// flat faces. `up_of`: where the section's `z` points for the direction at the first end.
pub(super) fn way_of(
    solid: &Solid,
    skin: &Mesh,
    up_of: fn(DVec3) -> DVec3,
    stopped: fn() -> bool,
) -> Result<Found, AnalysisError> {
    let flats = flats(solid, skin);
    let mut best: Option<Walk> = None;
    let mut lost = Lost(0.0, CHANGES);
    for from in 0..flats.len().min(TRIED) {
        if stopped() {
            return Err(AnalysisError::Stopped);
        }
        // The way back would be the same.
        if best.as_ref().is_some_and(|b| b.ends[1] == from) {
            continue;
        }
        match walk(skin, &flats, from, up_of(-flats[from].out), stopped) {
            Ok(w) if best.as_ref().is_none_or(|b| w.length > b.length) => best = Some(w),
            Ok(_) => {}
            Err(l) if l.0 > lost.0 => lost = l,
            Err(_) => {}
        }
    }
    if stopped() {
        return Err(AnalysisError::Stopped);
    }
    let Some(walk) = best else {
        return Err(refused(lost.1));
    };
    let [first, second] = walk.ends.map(|k| &flats[k]);
    let ends = [-first.out, second.out];

    let ways = walk
        .points
        .windows(2)
        .map(|w| (w[1] - w[0]).normalize_or_zero());
    let ways: Vec<DVec3> = ways.collect();
    let turn: f64 = ways.windows(2).map(|w| w[0].angle_between(w[1])).sum();
    let count = (PIECES * turn / FRAC_PI_2)
        .ceil()
        .clamp(PIECES, MOST_PIECES) as usize;
    let mut points = evenly(&walk.points, walk.length, count);
    let up = up_of(ends[0]);
    for _ in 0..3 {
        let along = tangents(&points, ends);
        let mut own = up;
        for k in 1..count {
            own = carried(own, along[k - 1], along[k]);
            let Some((_, middle)) = nearest(skin, points[k], along[k], own) else {
                return Err(refused(CHANGES));
            };
            points[k] = middle;
        }
    }
    let along = tangents(&points, ends);
    let arrives = |k: usize, at: DVec3| {
        let chord = (points[k + 1] - points[k]).normalize_or(at);
        let inner = along[if k == 0 { 1 } else { k }];
        onward(inner, chord).dot(at) > SQUARE
    };
    if !(arrives(0, ends[0]) && arrives(count - 1, ends[1])) {
        return Err(refused(
            "a bar that is bent or tapered must be cut square to its line at both ends",
        ));
    }

    let mut out = Way {
        ups: Vec::with_capacity(count),
        sections: Vec::new(),
        bends: Vec::new(),
        points,
    };
    let mut slices = Vec::with_capacity(count);
    let (mut own, mut before, mut holds) = (up, ends[0], 0.0);
    let mut slant = 0.0f64;
    for k in 0..count {
        let [a, b] = [out.points[k], out.points[k + 1]];
        let length = a.distance(b);
        let chord = (b - a).normalize_or(before);
        own = carried(own, before, chord);
        before = chord;
        let Some((slice, _)) = nearest(skin, 0.5 * (a + b), chord, own) else {
            return Err(refused(CHANGES));
        };
        let angle = along[k].angle_between(along[k + 1]);
        holds += slice.area * length * (1.0 + angle * angle / 24.0);
        out.ups.push(own);
        // The middle of the bend lies where the line turns to.
        let toward = (along[k + 1] - along[k]).normalize_or(own);
        out.bends.push((toward, length / angle.max(1e-9)));
        if let Some(last) = slices.last().map(Slice::sides) {
            let now = slice.sides();
            for (a, b) in last.iter().zip(now) {
                slant = slant.max(0.5 * (a - b).abs() / length);
            }
        }
        slices.push(slice);
    }
    let whole = volume(skin);
    if (holds - whole).abs() > VOLUME * whole {
        return Err(refused(
            "the bar found in it does not have its volume, so it has lugs, holes or branches",
        ));
    }

    let mut notes = Vec::new();
    if slices.iter().all(|s| s.is_like(&slices[0], EVEN)) {
        let (section, _) = on_faces(solid, &[first.face], [ends[0], up], walk.length, stopped)?;
        out.sections.push(section);
    } else {
        for slice in &slices {
            out.sections.push(of_slice(slice, stopped)?);
        }
        notes.push(format!(
            "its section changes along it, from {:.1} to {:.1} mm\u{b2}: the table has the one at \
             its first end",
            slices[0].area,
            slices[count - 1].area
        ));
    }
    if turn > 0.02 {
        notes.push(format!(
            "it is bent, by {:.0} degrees in all",
            turn.to_degrees()
        ));
    } else {
        out.bends.clear();
    }
    if slant > SLANT {
        notes.push(format!(
            "its sides slant by up to {:.0} degrees against its line: the shear stress of a beam \
             is rough there",
            slant.atan().to_degrees()
        ));
    }
    let large = slices
        .iter()
        .map(|s| s.sides()[1])
        .fold(0.0, kangal_field::larger);
    if walk.length < LONG * large {
        notes.push("it is less than ten times as long as it is wide, short for a beam".into());
    }
    Ok(Found {
        way: out,
        end_faces: [vec![first.face], vec![second.face]],
        notes,
    })
}

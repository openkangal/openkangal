// SPDX-License-Identifier: AGPL-3.0-or-later
//! The line, the length and the sections of a solid that is a bar.
//!
//! A solid is a straight bar of one section when a direction runs along all of its
//! faces but those of its two ends, which are flat. The ends may be cut at an angle,
//! each its own. A pipe with bends is found by its faces (`run.rs`); other slender solids
//! are walked through (`way.rs`).

use super::run::{run_of, tube_of, Tube};
use super::section::on_faces;
use super::stretch::{Run, Stretch};
use super::way::{way_of, Way};
use crate::AnalysisError;
use glam::{DQuat, DVec3};
use kangal_geom::brep::{BodyKind, FaceId, Solid};
use kangal_geom::geom::Mesh;
use kangal_geom::tess::{tessellate, tessellate_with};
use kangal_shell::Section;

/// A face runs along the bar when its normal is square to it but for this.
const ALONG: f64 = 1e-4;
/// Nearer to the direction of the bar than this an end is not cut (cosine).
const CUT: f64 = 0.17;
/// Straight bars shorter than so many widths may be the short side of a longer one.
const SLENDER: f64 = 5.0;
/// Segments of a turn in the skin that is cut.
const ROUND: usize = 256;

#[derive(Clone, Debug)]
pub struct BarShape {
    /// Where the line of the centroids meets the ends.
    pub ends: [DVec3; 2],
    /// The faces of each end.
    pub end_faces: [Vec<FaceId>; 2],
    /// The direction of the section's `z` at the first end.
    pub up: DVec3,
    /// At the first end.
    pub section: Section,
    /// From the line to the centroid, along the section's `y` and `z`, mm.
    pub offset: [f64; 2],
    /// What is worth knowing about how it was found.
    pub notes: Vec<String>,
    pub(super) way: Way,
    /// Of a round pipe, and its line.
    pub tube: Option<Tube>,
    pub run: Option<Run>,
    /// Of the solid, mm: what is given to draw or load it is on this.
    pub(super) skin: Mesh,
}

/// The place of a line that is nearest to a point.
#[derive(Clone, Copy, Debug)]
pub(in crate::thin) struct Foot {
    /// Part of the length, 0 to 1.
    pub t: f64,
    pub at: DVec3,
    /// The way of the line there.
    pub along: DVec3,
}

/// The nearest place of the line through `points`, whose parts of the length are `at`.
pub(super) fn foot(points: &[DVec3], at: &[f64], x: DVec3) -> Foot {
    let mut best = (f64::INFINITY, points[0], DVec3::X, 0.0);
    for (ends, t) in points.windows(2).zip(at.windows(2)) {
        let way = ends[1] - ends[0];
        let s = ((x - ends[0]).dot(way) / way.length_squared()).clamp(0.0, 1.0);
        let place = ends[0] + way * s;
        let far = place.distance_squared(x);
        if far < best.0 {
            best = (far, place, way, t[0] + s * (t[1] - t[0]));
        }
    }
    Foot {
        t: best.3,
        at: best.1,
        along: best.2.normalize(),
    }
}

impl BarShape {
    /// Along its line.
    pub fn length(&self) -> f64 {
        match &self.run {
            Some(run) => run.length(),
            None => self.of_pieces(),
        }
    }

    /// Of the straight pieces it is computed with, which cut the bends of a pipe short.
    fn of_pieces(&self) -> f64 {
        let own = self.way.points.windows(2);
        own.map(|w| w[0].distance(w[1])).sum()
    }

    /// Takes the line of a pipe as it is now.
    pub(super) fn follow_run(&mut self) {
        if let Some(run) = &self.run {
            self.way = run.way(&self.section);
            self.up = self.way.ups[0];
        }
    }

    /// Has it one direction and one section all along?
    pub fn is_even(&self) -> bool {
        self.way.points.len() == 2
    }

    /// The largest distance between two points of the section, about.
    pub fn width(&self) -> f64 {
        let widest = |s: &Section| {
            let all = s.outline.iter().flatten();
            2.0 * all.map(|p| p[0].hypot(p[1])).fold(0.0, f64::max)
        };
        self.way
            .sections
            .iter()
            .map(widest)
            .fold(0.0, kangal_field::larger)
    }

    /// The area of faces of the solid, mm².
    pub fn area_of(&self, faces: &[FaceId]) -> f64 {
        let own = self.skin.tris.iter();
        own.filter(|t| faces.contains(&(t.face as usize)))
            .map(|t| 0.5 * (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]).length())
            .sum()
    }

    /// Computed with a section that is given, not with the one of the solid. It is
    /// turned about the line by `turned` (radians, from the first end seen towards the
    /// second one clockwise), and its centroid lies `offset` beside the line.
    pub fn given(mut self, section: Section, turned: f64, offset: [f64; 2]) -> BarShape {
        for (up, w) in self.way.ups.iter_mut().zip(self.way.points.windows(2)) {
            *up = DQuat::from_axis_angle((w[1] - w[0]).normalize(), turned) * *up;
        }
        self.up = self.way.ups[0];
        self.way.sections = vec![section.clone()];
        self.section = section;
        self.offset = offset;
        // What is known of round pipes does not hold for any section.
        (self.tube, self.run) = (None, None);
        self
    }

    /// Where the points of the line are, 0 to 1.
    pub(super) fn parts(&self) -> Vec<f64> {
        let whole = self.of_pieces();
        let mut sum = 0.0;
        let mut out = vec![0.0];
        out.extend(self.way.points.windows(2).map(|w| {
            sum += w[0].distance(w[1]);
            sum / whole
        }));
        if let Some(last) = out.last_mut() {
            *last = 1.0;
        }
        out
    }

    /// Where the bends of a pipe begin and end, 0 to 1.
    pub(super) fn corners(&self) -> Vec<f64> {
        let Some(run) = &self.run else {
            return Vec::new();
        };
        let (on, parts) = (run.stretches(), self.parts());
        let ends = (1..on.len()).filter(|k| on[*k] != on[k - 1]);
        ends.map(|k| parts[k]).collect()
    }

    /// The place of its line nearest to `x`.
    pub(in crate::thin) fn foot(&self, x: DVec3) -> Foot {
        foot(&self.way.points, &self.parts(), x)
    }

    /// A place of its line, 0 to 1.
    pub(super) fn at(&self, t: f64) -> DVec3 {
        let parts = self.parts();
        let k = parts.partition_point(|p| *p <= t).clamp(1, parts.len() - 1);
        let s = (t - parts[k - 1]) / (parts[k] - parts[k - 1]);
        self.way.points[k - 1].lerp(self.way.points[k], s)
    }
}

/// Up is up where that is across the bar.
pub(super) fn up_of(d: DVec3) -> DVec3 {
    let up = [DVec3::Z, DVec3::Y];
    let up = up.into_iter().find(|u| u.dot(d).abs() < 0.9);
    up.map_or(DVec3::X, |u| (u - d * u.dot(d)).normalize())
}

pub(super) fn refused(why: &str) -> AnalysisError {
    AnalysisError::Condition(format!("it is no bar: {why}"))
}

/// The faces of both ends of a bar along `d`, against it and with it.
fn ends(solid: &Solid, skin: &Mesh, d: DVec3) -> Option<[Vec<FaceId>; 2]> {
    let mut most = vec![0.0f64; solid.faces.len()];
    let mut size = 0.0f64;
    for t in &skin.tris {
        let n = (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]);
        size = size.max(t.p[0].distance(skin.tris[0].p[0]));
        let Some(n) = n.try_normalize() else {
            continue;
        };
        let own = &mut most[t.face as usize];
        if n.dot(d).abs() > own.abs() {
            *own = n.dot(d);
        }
    }
    let mut out = [Vec::new(), Vec::new()];
    for (face, most) in most.into_iter().enumerate() {
        if most.abs() < ALONG {
            continue;
        }
        solid.faces[face].plane().filter(|_| most.abs() > CUT)?;
        out[usize::from(most > 0.0)].push(face);
    }
    // Each end lies in one plane.
    for own in &out {
        let first = solid.faces[*own.first()?].plane()?;
        let n = first.x.cross(first.y);
        let same = |f: &FaceId| {
            let p = solid.faces[*f].plane();
            p.is_some_and(|p| {
                p.x.cross(p.y).dot(n) > 1.0 - 1e-9
                    && (p.origin - first.origin).dot(n).abs() < 1e-6 * size
            })
        };
        if !own.iter().all(same) {
            return None;
        }
    }
    Some(out)
}

/// Directions of the straight edges, the longest edges first.
fn directions(solid: &Solid) -> Vec<DVec3> {
    let mut all: Vec<(f64, DVec3)> = Vec::new();
    for e in &solid.edges {
        let (a, b) = (e.eval(e.t0), e.eval(e.t1));
        let length = a.distance(b);
        let middle = e.eval(0.5 * (e.t0 + e.t1));
        if length > 1e-9 && middle.distance(0.5 * (a + b)) < 1e-9 * length {
            all.push((length, (b - a) / length));
        }
    }
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut out: Vec<DVec3> = Vec::new();
    for (_, d) in all {
        if !out.iter().any(|o| o.dot(d).abs() > 1.0 - 1e-9) {
            out.push(d);
        }
    }
    out
}

/// Where the line through `p` along `d` meets the plane of a face.
fn meets(solid: &Solid, face: FaceId, p: DVec3, d: DVec3) -> Option<DVec3> {
    let plane = solid.faces[face].plane()?;
    let n = plane.x.cross(plane.y);
    Some(p + d * ((plane.origin - p).dot(n) / d.dot(n)))
}

/// Of a line of points the first end and how far it reaches along `d`.
fn reach(skin: &Mesh, d: DVec3) -> f64 {
    let all = skin.tris.iter().flat_map(|t| t.p).map(|p| p.dot(d));
    let (low, high) = all.fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| {
        (l.min(v), h.max(v))
    });
    high - low
}

/// The straight bar of one section in `solid`; of several directions the one it is
/// longest in. `None`: it is not one.
fn straight(
    solid: &Solid,
    skin: &Mesh,
    stopped: fn() -> bool,
) -> Result<Option<BarShape>, AnalysisError> {
    let found = directions(solid).into_iter().filter_map(|d| {
        let ends = ends(solid, skin, d)?;
        Some((reach(skin, d), d, ends))
    });
    let longest = found.max_by(|a, b| a.0.total_cmp(&b.0));
    let Some((length, d, end_faces)) = longest else {
        return Ok(None);
    };
    let up = up_of(d);
    let (section, middle) = on_faces(solid, &end_faces[0], [d, up], length, stopped)?;
    let at = [0, 1].map(|end| meets(solid, end_faces[end][0], middle, d));
    let [Some(first), Some(second)] = at else {
        return Err(refused("its ends are not flat"));
    };
    if (second - first).dot(d) <= 0.0 {
        return Err(refused("its ends cross"));
    }
    let tube = tube_of(solid, &end_faces, first, d);
    Ok(Some(BarShape {
        ends: [first, second],
        run: (tube.is_some()).then(|| Run(vec![Stretch::straight(first, second)])),
        tube,
        end_faces,
        up,
        section: section.clone(),
        offset: [0.0; 2],
        notes: Vec::new(),
        way: Way {
            points: vec![first, second],
            ups: vec![up],
            sections: vec![section],
            bends: Vec::new(),
        },
        skin: skin.clone(),
    }))
}

/// The bar `solid`, cut at its ends in any way, that was made of `plain`: its axis,
/// length and section are those of `plain`, its faces its own. A face that does not run
/// along the bar belongs to the end it is nearer to.
pub fn bar_from(
    plain: &Solid,
    solid: &Solid,
    stopped: fn() -> bool,
) -> Result<BarShape, AnalysisError> {
    // However short it is, it is straight.
    let made = straight(plain, &tessellate(plain), stopped)?;
    let mut out = made.ok_or_else(|| refused("it was not made as a straight one"))?;
    let d = (out.ends[1] - out.ends[0]).normalize();
    let half = 0.5 * out.length();
    let skin = tessellate(solid);
    // The most a face looks along the bar, and where it is, with its area.
    let mut faces = vec![(0.0f64, 0.0, 0.0); solid.faces.len()];
    for t in &skin.tris {
        let across = (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]);
        let Some(n) = across.try_normalize() else {
            continue;
        };
        let middle = (t.p[0] + t.p[1] + t.p[2]) / 3.0;
        let own = &mut faces[t.face as usize];
        own.0 = own.0.max(n.dot(d).abs());
        own.1 += across.length() * (middle - out.ends[0]).dot(d);
        own.2 += across.length();
    }
    out.end_faces = [Vec::new(), Vec::new()];
    for (face, (leans, place, area)) in faces.into_iter().enumerate() {
        if leans > ALONG && area > 0.0 {
            out.end_faces[usize::from(place / area > half)].push(face);
        }
    }
    if out.end_faces.iter().any(Vec::is_empty) {
        return Err(refused("one of its ends is not there"));
    }
    // A pipe is one as long as its own sides are.
    out.tube = tube_of(solid, &out.end_faces, out.ends[0], d);
    if out.tube.is_none() {
        out.run = None;
    }
    out.skin = skin;
    Ok(out)
}

/// Finds the bar in `solid`: a straight one of one section, a run of pipe with bends, else
/// one that is bent, tapered or twisted.
pub fn bar_of(solid: &Solid, stopped: fn() -> bool) -> Result<BarShape, AnalysisError> {
    if solid.kind() != Some(BodyKind::Solid) {
        return Err(refused("the body is no solid"));
    }
    let skin = tessellate(solid);
    let even = straight(solid, &skin, stopped);
    if let Ok(Some(bar)) = &even {
        if bar.length() >= SLENDER * bar.width() {
            return Ok(bar.clone());
        }
    }
    if let Ok(None) = &even {
        if let Some(run) = run_of(solid, &skin) {
            return Ok(run);
        }
    }
    // A flat bar that is bent or tapered in its plane has one section across it, too.
    let fine = tessellate_with(solid, ROUND);
    match (way_of(solid, &fine, up_of, stopped), even) {
        (Err(AnalysisError::Stopped), _) | (_, Err(AnalysisError::Stopped)) => {
            Err(AnalysisError::Stopped)
        }
        (Ok(found), even) => {
            let points = &found.way.points;
            let long: f64 = points.windows(2).map(|w| w[0].distance(w[1])).sum();
            match even {
                Ok(Some(bar)) if bar.length() > 0.99 * long => Ok(bar),
                _ => Ok(BarShape {
                    ends: [points[0], points[points.len() - 1]],
                    end_faces: found.end_faces,
                    up: found.way.ups[0],
                    section: found.way.sections[0].clone(),
                    offset: [0.0; 2],
                    notes: found.notes,
                    way: found.way,
                    tube: None,
                    run: None,
                    skin,
                }),
            }
        }
        (Err(why), Ok(None)) => Err(why),
        (Err(_), Ok(Some(bar))) => Ok(bar),
        (Err(_), Err(why)) => Err(why),
    }
}

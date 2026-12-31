// SPDX-License-Identifier: AGPL-3.0-or-later
//! The holes and tapped holes of a part, equal ones in one row
//! (docs/design/hole-extras.md §6): those of Hole with what was chosen for
//! them, any other round opening by what its faces measure. Copies of patterns
//! count, since the holes are taken from the finished bodies.

use crate::build::Build;
use crate::doc::{
    Document, FarHead, FeatureId, FeatureKind, Hole, HoleTolerance, HoleType, LimitType,
};
use crate::hole::WALL;
use crate::naming::{FaceName, Role};
use crate::thread_tap::ThreadGeometry;
use glam::DVec3;
use kangal_kernel::brep::{BodyKind, Surface};
use kangal_kernel::measure::face_properties;
use std::f64::consts::TAU;

/// Lengths nearer than this are equal, and axes and radii that belong
/// together.
const NEAR: f64 = 1e-3;
/// An opening is a hole when this much of its round is there: rounds in the
/// corners of a pocket are not.
const ROUND: f64 = 0.75;

/// Where a hole came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoleSource {
    /// The Hole command.
    Hole,
    /// Any other round opening: drawn, or of a solid that was read.
    Opening,
}

/// Equal holes.
#[derive(Clone, Debug, PartialEq)]
pub struct HoleRow {
    pub source: HoleSource,
    pub diameter: f64,
    /// The size of the thread, empty without one.
    pub thread: String,
    pub thread_depth: Option<f64>,
    /// `None`: through.
    pub depth: Option<f64>,
    /// The recess at the mouth and at the far end, as a drawing writes them.
    pub head: String,
    /// The tolerance of the diameter.
    pub fit: String,
    /// The round faces of each hole; as many as there are holes.
    pub holes: Vec<Vec<FaceName>>,
}

impl HoleRow {
    fn same(&self, other: &HoleRow) -> bool {
        let near = |a: f64, b: f64| (a - b).abs() <= NEAR;
        let depth = |a: Option<f64>, b: Option<f64>| match (a, b) {
            (Some(a), Some(b)) => near(a, b),
            (a, b) => a.is_none() && b.is_none(),
        };
        self.source == other.source
            && near(self.diameter, other.diameter)
            && depth(self.depth, other.depth)
            && depth(self.thread_depth, other.thread_depth)
            && (&self.thread, &self.head, &self.fit) == (&other.thread, &other.head, &other.fit)
    }
}

fn mm(v: f64) -> String {
    crate::command::number_text(v, crate::command::FIELD_DECIMALS)
}

/// The heads of `hole`: `CBORE 15 x 8.6`, `CSK 17.92 x 90°`; the font of the
/// window has no signs for them.
fn heads(hole: &Hole) -> String {
    let bore = |d: f64, h: f64| format!("CBORE {} x {}", mm(d), mm(h));
    let sink = |d: f64, a: f64| format!("CSK {} x {}°", mm(d), mm(a.to_degrees()));
    let near = match hole.kind {
        HoleType::Simple => String::new(),
        HoleType::Tapered => format!("{}°", mm(hole.taper.to_degrees())),
        HoleType::Counterbored => bore(hole.head_diameter, hole.head_depth),
        HoleType::Countersunk => sink(hole.head_diameter, hole.head_angle),
        HoleType::Counterdrilled => format!(
            "{} {}",
            bore(hole.head_diameter, hole.head_depth),
            sink(hole.head_diameter, hole.head_angle)
        ),
    };
    let far = match hole.more.far {
        Some(FarHead::Bore { diameter, depth }) => bore(diameter, depth),
        Some(FarHead::Sink { diameter, angle }) => sink(diameter, angle),
        None => return near,
    };
    [near, far]
        .iter()
        .filter(|t| !t.is_empty())
        .cloned()
        .collect::<Vec<_>>()
        .join(" / ")
}

fn fit(hole: &Hole) -> String {
    match &hole.tolerance {
        Some(HoleTolerance::Class(class)) => class.clone(),
        Some(HoleTolerance::Deviations { upper, lower }) => {
            format!("{:+} / {:+}", upper, lower)
        }
        None => String::new(),
    }
}

/// A round opening: faces about one axis with one radius.
struct Opening {
    axis: DVec3,
    /// The point of the axis nearest to the origin.
    foot: DVec3,
    radius: f64,
    area: f64,
    ends: [f64; 2],
    faces: Vec<FaceName>,
}

fn openings(body: &crate::body::Body) -> Vec<Opening> {
    let solid = &body.solid;
    let mut out: Vec<Opening> = Vec::new();
    for (f, face) in solid.faces.iter().enumerate() {
        let Surface::Cylinder(c) = &face.surface else {
            continue;
        };
        if !face.reversed {
            continue;
        }
        let axis = c.frame.z;
        let foot = c.frame.origin - axis * c.frame.origin.dot(axis);
        let ends = kangal_kernel::extents::faces_along(solid, &[f], &[axis]);
        let ends = ends.map_or([0.0; 2], |(spans, _)| spans[0]);
        let area = face_properties(solid, f).map_or(0.0, |p| p.area.abs());
        let found = out.iter_mut().find(|o| {
            let ends = if o.axis.dot(axis) < 0.0 {
                [-ends[1], -ends[0]]
            } else {
                ends
            };
            o.axis.cross(axis).length() <= 1e-6
                && o.foot.distance(foot) <= NEAR
                && (o.radius - c.radius).abs() <= NEAR
                // Two holes in line with each other are two.
                && ends[0] <= o.ends[1] + NEAR
                && ends[1] >= o.ends[0] - NEAR
        });
        match found {
            Some(o) => {
                let ends = if o.axis.dot(axis) < 0.0 {
                    [-ends[1], -ends[0]]
                } else {
                    ends
                };
                o.ends = [o.ends[0].min(ends[0]), o.ends[1].max(ends[1])];
                o.area += area;
                o.faces.push(body.faces[f]);
            }
            None => out.push(Opening {
                axis,
                foot,
                radius: c.radius,
                area,
                ends,
                faces: vec![body.faces[f]],
            }),
        }
    }
    out
}

/// The feature that made a face, through the patterns that copied it.
fn maker(face: &FaceName) -> FeatureId {
    face.instance.map_or(face.feature, |i| i.of)
}

fn row_of(doc: &Document, opening: &Opening, threads: &[&ThreadGeometry]) -> Option<HoleRow> {
    let height = opening.ends[1] - opening.ends[0];
    let face = opening.faces[0];
    let tapped = threads.iter().find(|t| {
        t.tap
            && (t.support_diameter / 2.0 - opening.radius).abs() <= NEAR
            && t.direction.cross(opening.axis).length() <= 1e-6
            && (t.origin - opening.foot).cross(opening.axis).length() <= NEAR
            && (opening.ends[0] - NEAR..=opening.ends[1] + NEAR)
                .contains(&(t.origin + t.direction * t.depth / 2.0).dot(opening.axis))
    });
    let mut row = match doc.feature(maker(&face)).map(|f| &f.kind) {
        Some(FeatureKind::Hole(h)) => {
            // The walls of its recesses are no holes of their own.
            if face.role != Role::Side || face.element != WALL {
                return None;
            }
            let through = matches!(h.limit.kind, LimitType::UpToNext | LimitType::UpToLast);
            HoleRow {
                source: HoleSource::Hole,
                diameter: h.diameter,
                thread: match h.thread.threaded {
                    true => match crate::thread::own_of(doc, h) {
                        Some(i) => doc.state.hole_rules.threads[i].name.clone(),
                        None => crate::thread::name_of(&h.thread),
                    },
                    false => String::new(),
                },
                thread_depth: h.thread.threaded.then_some(h.thread.depth),
                depth: match h.limit.kind {
                    LimitType::Dimension => Some(h.limit.length),
                    _ => (!through).then_some(height),
                },
                head: heads(h),
                fit: fit(h),
                holes: Vec::new(),
            }
        }
        _ => {
            if opening.area < ROUND * TAU * opening.radius * height {
                return None;
            }
            HoleRow {
                source: HoleSource::Opening,
                diameter: 2.0 * opening.radius,
                thread: String::new(),
                thread_depth: None,
                depth: Some(height),
                head: String::new(),
                fit: String::new(),
                holes: Vec::new(),
            }
        }
    };
    if let Some(t) = tapped {
        row.thread = match t.size {
            Some(size) => size.to_owned(),
            None => format!("{} x {}", mm(t.diameter), mm(t.pitch)),
        };
        row.thread_depth = Some(t.depth);
    }
    row.holes.push(opening.faces.clone());
    Some(row)
}

/// Every hole of the finished bodies of `doc`, equal ones in one row, those of
/// Hole first, then by diameter.
pub fn hole_list(doc: &Document, built: &Build) -> Vec<HoleRow> {
    let copies = built.thread_copies.iter().map(|c| &c.geometry);
    let threads: Vec<&ThreadGeometry> = built.threads.iter().map(|t| &t.1).chain(copies).collect();
    let mut out: Vec<HoleRow> = Vec::new();
    for (id, body) in &built.bodies {
        // A body put into another one is counted there.
        let absorbed = built.absorbed.iter().any(|a| a.0 == *id);
        let Some(body) = body.as_ref().filter(|_| !absorbed) else {
            continue;
        };
        if body.solid.kind() != Some(BodyKind::Solid) {
            continue;
        }
        for opening in openings(body) {
            let Some(row) = row_of(doc, &opening, &threads) else {
                continue;
            };
            match out.iter_mut().find(|r| r.same(&row)) {
                Some(r) => r.holes.extend(row.holes),
                None => out.push(row),
            }
        }
    }
    out.sort_by(|a, b| {
        (a.source != HoleSource::Hole)
            .cmp(&(b.source != HoleSource::Hole))
            .then(a.diameter.total_cmp(&b.diameter))
    });
    out
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the grips of features stand: the circle of a shaft, a face, the wall
//! of a sheet (a pad's is in extrude/grip.rs, an edge's in
//! dress_up/corner.rs). Each asks the same code as the update, so an arrow
//! and the shape it changes agree.

use crate::body::{face_center, Body};
use crate::build::Build;
use crate::doc::{Document, FeatureId, Revolution, SmWallOnEdge};
use crate::naming::FaceName;
use crate::sheet_metal::Sheet;
use glam::DVec3;
use kangal_kernel::sheet::HeightType;

/// The middle of the box round `points`.
fn middle(points: impl IntoIterator<Item = DVec3>) -> Option<DVec3> {
    let (lo, hi) = points
        .into_iter()
        .map(|p| (p, p))
        .reduce(|(lo, hi), (p, _)| (lo.min(p), hi.max(p)))?;
    Some((lo + hi) / 2.0)
}

/// The circle the profile of a shaft or groove goes round: its centre on the
/// axis, the axis its first angle turns about, the direction of the sketch
/// from it, and the radius to the middle of the profile.
pub struct Turn {
    pub centre: DVec3,
    pub axis: DVec3,
    pub x: DVec3,
    pub radius: f64,
}

/// `shape`: a point in the middle of what it makes, for a profile that is not
/// closed.
pub fn revolution(
    doc: &Document,
    built: &Build,
    rev: &Revolution,
    editing: Option<FeatureId>,
    shape: Option<DVec3>,
) -> Option<Turn> {
    let input = built.input(doc, editing);
    let feature = editing.unwrap_or(FeatureId(0));
    let geometry = |f: FeatureId| built.body(built.home(f));
    let found = crate::profile_source::find(
        doc,
        built,
        rev.sketch,
        &rev.profile,
        input.as_deref(),
        &geometry,
    )
    .ok()?;
    let plane = found.plane;
    let (origin, dir) =
        crate::revolution::axis(doc, built, rev, &plane, feature, input.as_deref()).ok()?;
    let at = crate::extrude::closed_profile(&found)
        .ok()
        .and_then(|p| middle(p.outline(0.0)))
        .or(shape)?;
    // The profile stands on one side of the axis: the way from the axis to
    // its middle lies in the sketch plane.
    let start = plane.point(origin, 0.0);
    let axis = (plane.x * dir.x + plane.y * dir.y).try_normalize()?;
    let n = plane.normal();
    let away = at - start;
    let away = away - axis * away.dot(axis);
    let centre = at - away;
    let side = n.cross(axis);
    let radius = away.length();
    if radius < 1e-6 {
        return None;
    }
    let x = match away.dot(side) < 0.0 {
        true => -side,
        false => side,
    };
    Some(Turn {
        centre,
        axis: if rev.reversed { -axis } else { axis },
        x,
        radius,
    })
}

/// The middle of a planar or curved face and its normal there, out of the
/// material.
pub fn face(body: &Body, name: &FaceName) -> Option<(DVec3, DVec3)> {
    let i = body.resolve_face(name).ok()?;
    let face = body.solid.faces.get(i)?;
    let uv = face.surface.project(face_center(&body.solid, i));
    let normal = face.normal(uv).try_normalize()?;
    Some((face.surface.eval(uv), normal))
}

/// A wall on an edge, in the plane across the edge.
#[derive(Clone, Copy, Debug)]
pub struct WallPlace {
    /// Where the height is 0 at the middle of the edge.
    pub foot: DVec3,
    /// The direction the wall goes in.
    pub up: DVec3,
    /// Where the outer faces of the two walls meet.
    pub corner: DVec3,
    /// From the corner back along the support, the wall at an angle of 0,
    /// and the axis the angle grows about.
    pub back: DVec3,
    pub axis: DVec3,
}

/// The place of the first wall the data `wall` made, `sheet` being the sheet
/// after it.
pub fn wall_on_edge(sheet: &Sheet, wall: &SmWallOnEdge) -> Option<WallPlace> {
    let bend = sheet.new_bend()?;
    let support = sheet.part.walls.get(bend.parent)?;
    let plane = &support.plane;
    let (t, r) = (bend.thickness, bend.radius);
    let half = (bend.angle / 2.0).tan();
    let [a, b] = bend.edge_points;
    let e = (b - a).try_normalize()?;
    // Out of the wall across its edge, and to the side the bend goes to.
    let out = plane.x * e.y - plane.y * e.x;
    let positive = bend.side == kangal_kernel::sheet::BendSide::Positive;
    let (sign, inner) = match positive {
        true => (1.0, sheet.part.offset + t),
        false => (-1.0, sheet.part.offset),
    };
    let side = plane.normal() * sign;
    let corner = plane.point((a + b) / 2.0, inner) - side * t + out * ((r + t) * half);
    let up = out * bend.angle.cos() + side * bend.angle.sin();
    let above = match wall.height_type.kernel() {
        HeightType::OuterMould => 0.0,
        HeightType::InnerMould => t * half,
        HeightType::Straight => (r + t) * half,
    };
    Some(WallPlace {
        foot: corner + up * above,
        up,
        corner,
        back: -out,
        axis: (-out).cross(side),
    })
}

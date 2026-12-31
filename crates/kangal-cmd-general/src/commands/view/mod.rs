// SPDX-License-Identifier: AGPL-3.0-or-later
//! The commands of the view that have a dialog or wait for a pick
//! (docs/design/view-display.md). None of them changes the part.

mod look_at;
mod named;
mod picture;
mod section;
mod settings;
mod turn_about;

pub use look_at::LookAt;
pub use named::NamedViews;
pub use picture::PictureSize;
pub use section::SectionDialog;
pub use settings::SettingsDialog;
pub use turn_about::TurnAbout;

use crate::command::{Cx, Field, FieldValue, SelItem};
use crate::naming::SubRef;
use crate::transformation::{item_geometry, Geometry};
use glam::DVec3;

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

/// The box about everything the document builds; `None` for an empty one.
fn extent(cx: &Cx) -> Option<(DVec3, DVec3)> {
    (cx.build.shapes.iter())
        .filter_map(|s| s.mesh.bounds())
        .reduce(|(a, b), (lo, hi)| (a.min(lo), b.max(hi)))
}

fn middle((lo, hi): (DVec3, DVec3)) -> DVec3 {
    (lo + hi) / 2.0
}

/// The point a picked item is looked at: where it was clicked, else its
/// middle.
fn point_of(cx: &Cx, item: &SelItem) -> Option<DVec3> {
    if cx.pick_at.is_some() {
        return cx.pick_at;
    }
    if let SelItem::Feature(id) = item {
        if let Some(bounds) = cx.build.shape(*id).and_then(|s| s.mesh.bounds()) {
            return Some(middle(bounds));
        }
    }
    if let SelItem::Sub { feature, name } = item {
        let shape = cx.build.shape(*feature)?;
        return match shape.resolve(name).ok()? {
            SubRef::Vertex(v) => shape.solid.vertices.get(v).copied(),
            SubRef::Edge(e) => {
                let e = shape.solid.edges.get(e)?;
                Some(e.eval((e.t0 + e.t1) / 2.0))
            }
            SubRef::Face(f) => (shape.mesh.tris.iter())
                .filter(|t| t.face as usize == f)
                .map(|t| {
                    let [a, b, c] = t.p;
                    (a.min(b).min(c), a.max(b).max(c))
                })
                .reduce(|(a, b), (lo, hi)| (a.min(lo), b.max(hi)))
                .map(middle),
        };
    }
    match item_geometry(cx, item)? {
        Geometry::Plane(p) => Some(p.origin),
        Geometry::Line { origin, .. } | Geometry::Axis { origin, .. } => Some(origin),
        Geometry::Point(p) => Some(p),
        Geometry::Other => None,
    }
}

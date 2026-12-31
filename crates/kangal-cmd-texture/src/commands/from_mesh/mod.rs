// SPDX-License-Identifier: AGPL-3.0-or-later
//! The commands on a mesh of the part, such as a scan
//! (docs/design/mesh-fit.md): Fit to Mesh, Align Mesh, Mesh Deviation, Patch from
//! Mesh, Curve on Mesh, Pull to Mesh.

mod align;
mod align_fit;
mod curve;
mod deviation;
mod fit;
mod patch;
mod pull;

pub use align::AlignMesh;
pub use curve::CurveOnMesh;
pub use deviation::MeshDeviation;
pub use fit::FitToMesh;
pub use patch::PatchFromMesh;
pub use pull::PullToMesh;

use crate::command::{Cx, Field, FieldValue, Pick, SelItem, Unit};
use crate::doc::FeatureId;
use crate::mesh_tools::fit::Skin;
use crate::mesh_tools::{skin, MeshInput};
use std::sync::Arc;

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

fn slot(key: &'static str, filled: Option<Pick>, active: bool) -> Field {
    row(key, FieldValue::Slot { filled, active })
}

fn reading(value: f64, unit: Unit) -> FieldValue {
    FieldValue::Reading {
        value,
        unit,
        approx: true,
    }
}

/// The mesh a command works on, made ready for picking regions of it.
struct Scan {
    id: FeatureId,
    mesh: MeshInput,
    skin: Option<Arc<Skin>>,
}

impl Scan {
    fn new((id, mesh): (FeatureId, MeshInput)) -> Scan {
        Scan {
            id,
            skin: skin(&mesh).map(Arc::new),
            mesh,
        }
    }

    fn is_of(&self, mesh: &(FeatureId, MeshInput)) -> bool {
        self.id == mesh.0 && self.mesh.same(&mesh.1)
    }

    /// The name of the mesh in the tree.
    fn name(&self, cx: &Cx) -> String {
        (cx.doc.feature(self.id)).map_or(String::new(), |f| f.name.clone())
    }
}

/// The feature a click stands for, and the mesh it is.
fn mesh_at(cx: &Cx, item: &SelItem) -> Option<(FeatureId, MeshInput)> {
    let id = match item {
        SelItem::Feature(id) | SelItem::Sub { feature: id, .. } => *id,
        _ => return None,
    };
    Some((id, MeshInput::of(&cx.doc, &cx.build, id)?))
}

/// The one mesh of the part, or the one that is selected.
fn mesh_to_begin(cx: &Cx) -> Option<(FeatureId, MeshInput)> {
    if let Some(own) = cx.selection.iter().find_map(|i| mesh_at(cx, i)) {
        return Some(own);
    }
    let mut all = (cx.build.shapes.iter())
        .filter(|s| s.is_mesh())
        .filter_map(|s| mesh_at(cx, &SelItem::Feature(s.feature)));
    let first = all.next()?;
    all.next().is_none().then_some(first)
}

/// A colour for `value` between -1 (blue) and 1 (red), green around 0.
fn colour(value: f64) -> [u8; 3] {
    const ENDS: [([f64; 3], f64); 5] = [
        ([30.0, 60.0, 190.0], -1.0),
        ([90.0, 180.0, 230.0], -0.5),
        ([110.0, 190.0, 110.0], 0.0),
        ([245.0, 200.0, 70.0], 0.5),
        ([200.0, 35.0, 30.0], 1.0),
    ];
    let v = value.clamp(-1.0, 1.0);
    for w in ENDS.windows(2) {
        let ((a, from), (b, to)) = (w[0], w[1]);
        if v <= to {
            let s = (v - from) / (to - from);
            return std::array::from_fn(|k| (a[k] + s * (b[k] - a[k])).round() as u8);
        }
    }
    [200, 35, 30]
}

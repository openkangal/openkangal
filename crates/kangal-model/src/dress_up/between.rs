// SPDX-License-Identifier: AGPL-3.0-or-later
//! The edges between two features ([`Between`]).

use crate::body::Body;
use crate::doc::{Between, FeatureId};
use crate::naming::FaceName;
use kangal_kernel::brep::{EdgeId, FaceId};

/// Did `feature` make the face, itself or as the pattern that copied it?
fn made(name: &FaceName, feature: FeatureId) -> bool {
    name.feature == feature || name.instance.is_some_and(|i| i.of == feature)
}

/// Is `feature` a maker of face `f`? A face of two solids that lie flush has
/// several.
fn owns(body: &Body, feature: FeatureId, f: FaceId) -> bool {
    let also = body.merged.iter().filter(|(g, _)| *g == f).map(|(_, n)| n);
    let own = body.faces.get(f);
    own.into_iter().chain(also).any(|n| made(n, feature))
}

/// Has `feature` a face in the skin of `body`?
pub fn has_faces(body: &Body, feature: FeatureId) -> bool {
    (0..body.faces.len()).any(|f| owns(body, feature, f))
}

/// The edges between the two features, in the order of the solid. An edge of
/// a face both made is no border between them.
pub fn edges(body: &Body, pair: &Between) -> Vec<EdgeId> {
    let sides = |f: FaceId| (owns(body, pair.one, f), owns(body, pair.other, f));
    let all = 0..body.solid.edges.len();
    all.filter(|&e| {
        !body.solid.edges[e].seam
            && matches!(
                body.solid.edge_faces(e).as_slice(),
                &[f, g] if matches!(
                    (sides(f), sides(g)),
                    ((true, false), (false, true)) | ((false, true), (true, false))
                )
            )
    })
    .collect()
}

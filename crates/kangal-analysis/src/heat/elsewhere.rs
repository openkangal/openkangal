// SPDX-License-Identifier: AGPL-3.0-or-later
//! Temperatures computed for other bodies, such as those of the assembly a
//! part belongs to, read at the nodes of a body
//! (docs/design/design-loop.md, "Results that travel").

use crate::{AnalysisError, Meshed};
use glam::DVec3;
use kangal_field::ElementSearch;

/// How far outside the other bodies a node may lie, in sizes of their
/// elements: as in [`super::warming`].
const REACH: f64 = 0.5;

/// The values at the nodes of all the meshes of `from`, one after the other,
/// read at the nodes of `to`. `place` says where a point of `to` lies among
/// the bodies of `from`. A node outside all of them takes the value of the
/// nearest point when it is near enough, else all is refused.
pub fn values_from(
    from: &[&Meshed],
    values: &[f64],
    to: &Meshed,
    place: &dyn Fn(DVec3) -> DVec3,
) -> Result<Vec<f64>, AnalysisError> {
    const LACKING: AnalysisError = AnalysisError::BadInput("the values of the other bodies");
    let nodes: usize = from.iter().map(|m| m.nodes()).sum();
    if values.len() != nodes || from.is_empty() {
        return Err(LACKING);
    }
    let mut bodies = Vec::new();
    let mut rest = values;
    for m in from {
        let (own, others) = rest.split_at(m.nodes());
        rest = others;
        let search = ElementSearch::new(&m.mesh)
            .map_err(|e| AnalysisError::Condition(format!("the mesh of the other bodies: {e}")))?;
        let size = (m.volume() / m.elements().max(1) as f64).cbrt();
        bodies.push((search, own, REACH * size));
    }
    let mut farthest: f64 = 0.0;
    let mut outside = 0;
    let mut out = Vec::with_capacity(to.nodes());
    for node in to.places() {
        let p = place(node).to_array();
        let found = bodies.iter().filter_map(|(search, own, reach)| {
            let at = search.locate(p)?;
            Some((at.distance, at, search, own, *reach))
        });
        let Some((away, at, search, own, reach)) = found.min_by(|a, b| a.0.total_cmp(&b.0)) else {
            return Err(LACKING);
        };
        if away > reach {
            outside += 1;
            farthest = farthest.max(away);
        }
        let weighed = search.weights(&at).map(|(n, w)| own[n as usize] * w);
        out.push(weighed.sum::<f64>());
    }
    match outside {
        0 => Ok(out),
        n => Err(AnalysisError::Condition(format!(
            "{n} of {} nodes lie outside the bodies the values come from, up to {farthest:.3} mm",
            to.nodes()
        ))),
    }
}

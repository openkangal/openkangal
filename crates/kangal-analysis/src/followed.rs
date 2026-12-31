// SPDX-License-Identifier: AGPL-3.0-or-later
//! The mesh of a design brought onto a changed one: the elements stay and their nodes
//! move (docs/design/mesh-follow.md). First the vertices, then the edges, the faces with
//! their edges held, and the inside with all of the outside held.

mod outside;

use crate::same_shape::SameShape;
use crate::{AnalysisError, Meshed};
use kangal_field::check_shapes;
use kangal_field::follow::{carried, FollowFault};
use kangal_field::vec3::V3;
use kangal_field::Mesh;
use kangal_geom::brep::Solid;
use kangal_volmesh::quality::{angles, element_quality, ElementQuality};
use kangal_volmesh::quality_limits::{Grade, QualityLimits};
use kangal_volmesh::quality_report::elements_graded;
use std::collections::BTreeMap;

/// The smallest part of a change that is tried as one step.
const LEAST_STEP: f64 = 1.0 / 16.0;

/// A mesh that went along.
#[derive(Clone, Debug)]
pub struct Followed {
    pub meshed: Meshed,
    /// The quality of its worst element over that of the worst one before.
    pub kept: f64,
}

fn refuse(why: impl Into<String>) -> AnalysisError {
    AnalysisError::Condition(why.into())
}

fn fault(why: FollowFault) -> AnalysisError {
    match why {
        FollowFault::Stopped => AnalysisError::Stopped,
        why => refuse(why.to_string()),
    }
}

/// The least shape and the least scaled Jacobian.
fn worst(all: &[ElementQuality]) -> [f64; 2] {
    let shape = all.iter().map(|q| q.shape);
    let bent = all.iter().filter_map(|q| q.scaled_jacobian);
    [
        shape.fold(f64::INFINITY, f64::min),
        bent.fold(f64::INFINITY, f64::min),
    ]
}

/// The worst element after a change over the one before; the poorer of both measures.
fn kept(before: [f64; 2], after: [f64; 2]) -> f64 {
    let part = |k: usize| match before[k].is_finite() {
        true => after[k] / before[k],
        // No element has this measure.
        false => 1.0,
    };
    part(0).min(part(1))
}

fn errors(all: &[ElementQuality]) -> usize {
    let limits = QualityLimits::default();
    let bad = elements_graded(all, &limits, None, Grade::Error);
    bad.into_iter().filter(|b| *b).count()
}

/// Is every element turned the right way out, bent ones too?
fn is_sound(all: &[ElementQuality]) -> bool {
    let good = |q: &ElementQuality| {
        q.corner_jacobian > 0.0 && q.scaled_jacobian.is_none_or(|j| j > 0.0) && q.volume > 0.0
    };
    all.iter().all(good)
}

impl Meshed {
    /// This mesh of `from` brought onto `to`, a design with the `same` faces. Refused, so
    /// that a new one has to be made, when an element turns over also in small steps, or
    /// when the worst one keeps less than `least` of the quality of the worst one here.
    pub fn followed(
        &self,
        from: &Solid,
        to: &Solid,
        same: &SameShape,
        least: f64,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Followed, AnalysisError> {
        if let Some(why) = self.rough() {
            return Err(refuse(format!("the first mesh is not exact: {why}")));
        }
        let judged = |mesh: &Mesh| element_quality(mesh).map_err(|e| refuse(e.to_string()));
        let first = judged(&self.mesh)?;
        let goal = outside::places(self, [from, to], same, stopped)?;
        let start = &self.mesh.nodes;
        let mut now = (*self.mesh).clone();
        let mut last = first.clone();
        let (mut done, mut step) = (0.0, 1.0);
        while done < 1.0 {
            let part = f64::min(done + step, 1.0);
            let way = |(x, goal): (&V3, &Option<V3>)| -> Option<V3> {
                let goal = goal.as_ref()?;
                // The last step ends at the place itself.
                Some(match part < 1.0 {
                    true => std::array::from_fn(|k| x[k] + part * (goal[k] - x[k])),
                    false => *goal,
                })
            };
            let given: Vec<Option<V3>> = start.iter().zip(&goal).map(way).collect();
            match carried(&now, &given, stopped) {
                Ok(places) => {
                    let before = std::mem::replace(&mut now.nodes, places);
                    let own = check_shapes(&now).ok().and_then(|()| judged(&now).ok());
                    if let Some(own) = own.filter(|own| is_sound(own)) {
                        (done, last) = (part, own);
                        continue;
                    }
                    now.nodes = before;
                }
                Err(FollowFault::Stopped) => return Err(AnalysisError::Stopped),
                Err(why) if step <= LEAST_STEP => return Err(fault(why)),
                Err(_) => {}
            }
            step *= 0.5;
            if step < LEAST_STEP {
                return Err(refuse("an element would turn over"));
            }
        }
        let kept = kept(worst(&first), worst(&last));
        if !(kept >= least) {
            let percent = |x: f64| (100.0 * x).round();
            return Err(refuse(format!(
                "its worst element would keep {} % of its quality, less than {} %",
                percent(kept),
                percent(least)
            )));
        }
        let bad = errors(&last);
        if bad > errors(&first) {
            return Err(refuse(format!("{bad} elements would be too poor")));
        }
        for sets in [&mut now.node_sets, &mut now.element_sets] {
            *sets = renamed(std::mem::take(sets), same);
        }
        now.side_sets = renamed(std::mem::take(&mut now.side_sets), same);
        let mut stats = self.stats().clone();
        let (low, high, radius, below) = angles(&now);
        stats.min_dihedral = low;
        stats.max_dihedral = high;
        stats.max_radius_edge = radius;
        stats.below_10_deg = below;
        stats.seconds = [0.0; 5];
        Ok(Followed {
            meshed: Meshed::from_parts(now, stats, Vec::new()),
            kept,
        })
    }
}

/// The sets of faces and edges under the numbers they have in the other design.
fn renamed<T>(sets: BTreeMap<String, T>, same: &SameShape) -> BTreeMap<String, T> {
    let number = |name: &str, of: &str| name.strip_prefix(of)?.parse::<usize>().ok();
    let own = |(name, set): (String, T)| {
        let face = number(&name, "face:").and_then(|f| same.faces.get(f));
        let edge = number(&name, "edge:").and_then(|e| same.edges.get(e));
        let name = match (face, edge) {
            (Some(f), _) => format!("face:{f}"),
            (_, Some((e, _))) => format!("edge:{e}"),
            _ => name,
        };
        (name, set)
    };
    sets.into_iter().map(own).collect()
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! What later features of the part take away from the plies: holes, pockets,
//! trimmed edges (docs/design/composites.md, "Cut after curing").

use super::build::Laid;
use crate::body::Body;
use crate::build::Build;
use crate::doc::{Document, FeatureId};
use glam::DVec3;
use kangal_kernel::boolean::Asked;
use kangal_layup::flat::{Cloth, Pattern};
use kangal_layup::net::Net;
use kangal_layup::sample::Sample;
use kangal_layup::skin::Spot;
use kangal_layup::LayupError;
use std::sync::Arc;

/// Places looked at along an edge of the finished part.
const ALONG: usize = 9;

/// The part as it is finished, when features come after the layup.
#[derive(Clone, Debug)]
pub struct After {
    /// Of these features, in their order.
    pub names: Vec<String>,
    pub body: Arc<Body>,
}

/// The features after layup `me` that work on its body; `None`: there is none,
/// or the layup makes no solid that could be cut.
pub fn after(doc: &Document, built: &Build, me: FeatureId, solid: bool) -> Option<After> {
    if !solid {
        return None;
    }
    let home = built.home(me);
    let later = doc.state.features.iter().skip_while(|f| f.id != me).skip(1);
    let own = later.filter(|f| f.id != home && built.home(f.id) == home);
    let names: Vec<String> = own.map(|f| f.name.clone()).collect();
    if names.is_empty() {
        return None;
    }
    let body = built.body(home)?;
    Some(After { names, body })
}

fn not_charted() -> LayupError {
    LayupError::Body("the faces of the finished part cannot be read".into())
}

impl After {
    /// Places of the skin over or under the edges of the finished part.
    fn edges(&self, laid: &Laid) -> Vec<DVec3> {
        let along = |e: &kangal_kernel::brep::Edge| {
            let share = |k: usize| k as f64 / (ALONG - 1) as f64;
            let at = |k: usize| e.eval(e.t0 + (e.t1 - e.t0) * share(k));
            (0..ALONG).map(at).collect::<Vec<DVec3>>()
        };
        let all = self.body.solid.edges.iter().flat_map(along);
        all.map(|p| laid.skin.at(p, None).point).collect()
    }

    /// The cloth of ply `n` that is still on the part; `None`: nothing is.
    pub fn cloth(
        &self,
        laid: &Laid,
        n: usize,
        net: &Net,
        pattern: &Pattern,
    ) -> Result<Option<Cloth>, LayupError> {
        let asked = Asked::new(&self.body.solid).ok_or_else(not_charted)?;
        let there = |p: DVec3| {
            let spot = laid.skin.at(p, None);
            let Some(middle) = laid.middle(n, &spot) else {
                return Ok(true);
            };
            let place = spot.point + spot.normal * middle;
            Ok(asked.contains(place).unwrap_or(true))
        };
        net.cloth_left(pattern, &self.edges(laid), &there)
    }

    /// Takes the layers out of a sample that are no longer there; what lies
    /// above keeps its height.
    pub fn thin(&self, sample: &mut Sample) -> Result<(), LayupError> {
        let asked = Asked::new(&self.body.solid).ok_or_else(not_charted)?;
        let Spot { point, normal, .. } = sample.spot;
        let there = |z: [f64; 2]| asked.contains(point + normal * (0.5 * (z[0] + z[1])));
        sample.layers.retain(|l| there(l.z).unwrap_or(true));
        Ok(())
    }
}

impl Laid {
    /// The height above the skin on which ply `n` lies at a place: that of the
    /// plies below it, the slanted edges of cores among them.
    pub fn below(&self, n: usize, spot: &Spot) -> f64 {
        let mut under = self.with(&[]);
        under.plies = &self.plies[..n];
        under.sample(spot.point).map_or(0.0, |s| s.thickness())
    }

    /// The height of the middle of ply `n` above the skin; `None`: it is not
    /// there, as a core at the foot of its slanted edge.
    pub fn middle(&self, n: usize, spot: &Spot) -> Option<f64> {
        let sample = self.with(&[]).sample(spot.point).ok()?;
        let own = sample.layers.iter().find(|l| l.ply == n)?;
        Some(0.5 * (own.z[0] + own.z[1]))
    }
}

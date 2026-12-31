// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies an analysis is computed on in a simpler shape than they are drawn
//! in (docs/design/small-detail.md, "For an analysis alone"): without small
//! detail, or as a plain box or bar of the same mass. The part never changes.

use super::Analysis;
use crate::doc::FeatureId;
use crate::naming::FaceName;
use crate::product::{ComponentId, LinkKind};
use serde::{Deserialize, Serialize};

/// The plain body that stands in place of one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StandIn {
    Box,
    Cylinder,
}

/// How a body is made simpler.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Simpler {
    /// The components from the analysed product down to the part; empty when
    /// a part is analysed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub component: Vec<ComponentId>,
    /// The body in its part.
    pub body: FeatureId,
    /// The faces taken away, step by step: those of a step go together, and a
    /// later one is of what the steps before it left.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub away: Vec<Vec<FaceName>>,
    /// Up to which size its detail was looked for, mm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub below: Option<f64>,
    /// A plain body in its place; `away` then does not count.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stand_in: Option<StandIn>,
}

impl Simpler {
    /// The body as it is drawn.
    pub fn none(component: Vec<ComponentId>, body: FeatureId) -> Simpler {
        Simpler {
            component,
            body,
            away: Vec::new(),
            below: None,
            stand_in: None,
        }
    }

    /// The id its solid is shown under.
    pub fn shown(&self) -> FeatureId {
        super::shown_id(&self.component, self.body)
    }

    /// Does it change nothing?
    pub fn is_empty(&self) -> bool {
        self.stand_in.is_none() && self.away.iter().all(Vec::is_empty)
    }
}

impl Analysis {
    /// How the solid shown under `shown` is made simpler.
    pub fn simpler_of(&self, shown: FeatureId) -> Option<&Simpler> {
        self.simpler.iter().find(|s| s.shown() == shown)
    }

    /// Computes with a body as `how` says; one that changes nothing takes the
    /// entry of the body away.
    pub fn make_simpler(&mut self, how: Simpler) {
        self.simpler.retain(|s| s.shown() != how.shown());
        if !how.is_empty() {
            self.simpler.push(how);
        }
    }

    pub(super) fn simpler_holds(&self) -> bool {
        let of_part = |l: &crate::product::Link| l.kind == LinkKind::Part;
        let is_part = self.document.as_ref().is_some_and(of_part);
        self.simpler.iter().enumerate().all(|(i, s)| {
            let is_double = self.simpler[..i].iter().any(|o| o.shown() == s.shown());
            // Only a product has components.
            let is_size = s.below.is_none_or(|v| v.is_finite() && v > 0.0);
            !is_double && is_size && !(is_part && !s.component.is_empty())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::naming::Role;
    use crate::sketch::ElementId;

    #[test]
    fn a_body_has_one_entry_and_none_when_it_is_as_drawn() {
        let mut a = Analysis::new();
        let face = FaceName::new(FeatureId(7), Role::Side, ElementId(3), 0);
        let mut how = Simpler::none(vec![4], FeatureId(7));
        how.away.push(vec![face]);
        a.make_simpler(how.clone());
        how.stand_in = Some(StandIn::Box);
        a.make_simpler(how.clone());
        assert_eq!(a.simpler, [how.clone()]);
        assert_eq!(a.simpler_of(how.shown()), Some(&how));
        assert!(a.simpler_holds());
        a.simpler.push(how.clone());
        assert!(!a.simpler_holds());
        a.simpler.pop();
        a.simpler[0].below = Some(0.0);
        assert!(!a.simpler_holds());
        a.make_simpler(Simpler::none(vec![4], FeatureId(7)));
        assert!(a.simpler.is_empty());
        let text = serde_json::to_string(&a).unwrap();
        assert!(!text.contains("simpler"));
    }
}

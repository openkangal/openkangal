// SPDX-License-Identifier: AGPL-3.0-or-later
//! How warm the parts of a joint are where it stands, for their strengths
//! (docs/design/fastening.md, "Warm joints").

use crate::analysis::{ItemId, Load, SolvedBody};
use crate::analysis_brought::Travels;
use crate::analysis_fields::Fields;
use crate::engines::Job;
use glam::DVec3;
use kangal_kernel::transform::Transform;
use std::ops::Range;
use std::sync::Arc;

/// Of a joint with more places than this only so many are looked at, evenly
/// spread.
const PLACES: usize = 60;

/// The temperatures of another study.
struct Field {
    fields: Arc<Fields>,
    /// K at each of its nodes.
    kelvin: Vec<f64>,
    /// Whose nodes they are; empty: of all.
    bodies: Vec<SolvedBody>,
}

/// The temperatures a study brings to its joints.
pub(super) struct Warm {
    /// K, where no field says more.
    even: f64,
    fields: Vec<Field>,
    /// From here to where the field of another analysis is.
    brought: Vec<(Field, Transform)>,
}

impl Field {
    fn new(fields: &Arc<Fields>, kelvin: Vec<f64>, bodies: Vec<SolvedBody>) -> Option<Field> {
        let same = kelvin.len() == fields.skin.nodes.len() && !kelvin.is_empty();
        same.then(|| Field {
            fields: fields.clone(),
            kelvin,
            bodies,
        })
    }

    /// The nodes of `body`; all of them when it is not told or not known.
    fn nodes(&self, body: Option<ItemId>) -> Range<usize> {
        let count = self.kelvin.len();
        let own = self.bodies.iter().find(|b| Some(b.body) == body);
        own.map_or(0..count, |b| b.nodes[0]..b.nodes[1].min(count))
    }

    /// K at the node nearest to `at`.
    fn nearest(&self, body: Option<ItemId>, at: DVec3) -> Option<f64> {
        let nodes = &self.fields.skin.nodes;
        let away = |i: &usize| nodes[*i].distance_squared(at);
        let known = self.nodes(body).filter(|i| self.kelvin[*i].is_finite());
        let found = known.min_by(|a, b| away(a).total_cmp(&away(b)))?;
        Some(self.kelvin[found])
    }
}

impl Warm {
    pub(super) fn of(job: &Job) -> Warm {
        let rises = job.study.loads.iter().filter_map(|l| match l.what {
            Load::Temperature(rise) => Some(rise),
            _ => None,
        });
        // What cannot be read has stopped the study before.
        let fed =
            job.warmth().ok().flatten().and_then(|(fed, kelvin)| {
                Field::new(&fed.fields, kelvin, fed.solution.bodies.clone())
            });
        let brought = job.brought.iter().filter_map(|b| {
            let warm = b.what == Travels::Temperature;
            let own = warm.then(|| Field::new(&b.fields, b.values.clone(), Vec::new()));
            Some((own.flatten()?, b.place))
        });
        Warm {
            even: job.stands_at() + rises.sum::<f64>(),
            fields: fed.into_iter().collect(),
            brought: brought.collect(),
        }
    }

    /// The highest temperature of `body` at `places`, K; `None`: of whatever
    /// body is there.
    pub(super) fn at(&self, body: Option<ItemId>, places: &[DVec3]) -> f64 {
        let step = places.len().div_ceil(PLACES).max(1);
        let mut hottest: Option<f64> = None;
        for at in places.iter().step_by(step).chain(places.last()) {
            let own = self.fields.iter().filter_map(|f| f.nearest(body, *at));
            let there = |(f, place): &(Field, Transform)| f.nearest(body, place.point(*at));
            for k in own.chain(self.brought.iter().filter_map(there)) {
                hottest = Some(hottest.map_or(k, |h| h.max(k)));
            }
        }
        hottest.unwrap_or(self.even)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis_fields::Skin;

    /// Two bodies that touch at x = 10, one hot and one cold.
    #[test]
    fn a_joint_takes_the_heat_of_each_of_its_parts() {
        let nodes = [0.0, 10.0, 10.0, 20.0].map(|x| DVec3::new(x, 0.0, 0.0));
        let fields = Arc::new(Fields {
            skin: Arc::new(Skin {
                nodes: nodes.to_vec(),
                ..Skin::default()
            }),
            ..Fields::default()
        });
        let [hot, cold] = [1, 2];
        let of = |body, nodes| SolvedBody {
            body,
            nodes,
            skin: [0; 2],
        };
        let kelvin = vec![700.0, 600.0, 400.0, 300.0];
        let bodies = vec![of(hot, [0, 2]), of(cold, [2, 4])];
        let field = Field::new(&fields, kelvin, bodies).unwrap();
        assert!(Field::new(&fields, vec![300.0], Vec::new()).is_none());
        let warm = Warm {
            even: 293.15,
            fields: vec![field],
            brought: Vec::new(),
        };
        let at = [DVec3::new(9.0, 1.0, 0.0)];
        let of = |body, at: &[DVec3]| warm.at(Some(body), at);
        assert_eq!((of(hot, &at), of(cold, &at)), (600.0, 400.0));
        // The hottest place of a long joint counts.
        assert_eq!(of(hot, &[at[0], DVec3::ZERO]), 700.0);
        // Whatever is there.
        assert_eq!(warm.at(None, &[DVec3::new(19.0, 0.0, 0.0)]), 300.0);
        let still = Warm {
            fields: Vec::new(),
            ..warm
        };
        assert_eq!(still.at(Some(hot), &at), 293.15);
    }
}

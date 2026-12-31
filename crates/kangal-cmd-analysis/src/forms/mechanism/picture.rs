// SPDX-License-Identifier: AGPL-3.0-or-later
//! The parts on their way, for the pictures: the triangles they are drawn
//! with, moved as a whole from moment to moment.

use super::setting::Asked;
use crate::analysis::{FieldValues, SolvedBody, MECHANISM};
use crate::analysis_fields::{Fields, Skin, Step};
use crate::engines::BodyOf;
use glam::DVec3;
use kangal_motion::{Moment, Outcome};
use std::collections::HashMap;
use std::sync::Arc;

/// So many places over all moments together are kept at most: 170 MB.
const MOST_PLACES: usize = 3_000_000;
/// But so many moments at least.
const LEAST_MOMENTS: usize = 12;

/// The solids with the group of the mechanism each belongs to, if any.
pub(super) struct Drawn {
    skin: Skin,
    pub(super) bodies: Vec<SolvedBody>,
    /// Up to which node, and the group of these nodes.
    groups: Vec<(usize, Option<usize>)>,
}

impl Drawn {
    pub(super) fn of(asked: &Asked, solids: &[BodyOf]) -> Drawn {
        let mut skin = Skin::default();
        let (mut bodies, mut groups) = (Vec::new(), Vec::new());
        for b in solids {
            let first = [skin.nodes.len(), skin.triangles.len()];
            let mut known: HashMap<[u64; 3], u32> = HashMap::new();
            let mut tris: Vec<_> = b.solid.mesh.tris.iter().collect();
            tris.sort_by_key(|t| t.face);
            for t in tris {
                let corners = t.p.map(|p| {
                    *known
                        .entry(p.to_array().map(f64::to_bits))
                        .or_insert_with(|| {
                            skin.nodes.push(p);
                            skin.nodes.len() as u32 - 1
                        })
                });
                skin.triangles.push(corners);
                skin.faces.push(t.face);
            }
            bodies.extend(b.id.map(|body| SolvedBody {
                body,
                nodes: [first[0], skin.nodes.len()],
                skin: [first[1], skin.triangles.len()],
            }));
            let group = asked.now.members.get(&b.solid.feature).copied();
            groups.push((skin.nodes.len(), group));
        }
        Drawn {
            skin,
            bodies,
            groups,
        }
    }

    /// How far each node is from where it is drawn, and how fast it goes.
    fn step(&self, asked: &Asked, m: &Moment) -> Step {
        let mut displacement = Vec::with_capacity(self.skin.nodes.len());
        let mut speed = Vec::with_capacity(self.skin.nodes.len());
        let mut nodes = self.skin.nodes.iter();
        for (end, group) in &self.groups {
            let own = nodes.by_ref().take(end - displacement.len());
            match group.filter(|g| !asked.model.bodies[*g].fixed) {
                None => {
                    let count = own.count();
                    displacement.extend(std::iter::repeat_n(DVec3::ZERO, count));
                    speed.extend(std::iter::repeat_n(DVec3::ZERO, count));
                }
                Some(g) => {
                    let (place, fast) = (&m.places[g], &m.speeds[g]);
                    let centre = asked.model.bodies[g].centre;
                    for p in own {
                        let arm = place.direction(*p - centre);
                        displacement.push(place.at + arm - *p);
                        speed.push(fast.along + fast.turning.cross(arm));
                    }
                }
            }
        }
        Step {
            at: m.time,
            displacement,
            forms: vec![FieldValues::directed(MECHANISM.fields[0], speed)],
            ..Step::default()
        }
    }

    /// The pictures: every moment, or fewer evenly spread when the parts
    /// have many triangles.
    pub(super) fn fields(self, asked: &Asked, ran: &Outcome) -> Fields {
        let every = ran.every();
        let kept = shown(every.len(), self.skin.nodes.len());
        let steps = kept.into_iter().map(|k| self.step(asked, every[k]));
        let steps = steps.collect();
        Fields {
            skin: Arc::new(self.skin),
            steps,
        }
    }
}

/// Which of `moments` are drawn when each has `nodes` places.
fn shown(moments: usize, nodes: usize) -> Vec<usize> {
    let most = (MOST_PLACES / nodes.max(1)).max(LEAST_MOMENTS);
    if moments <= most {
        return (0..moments).collect();
    }
    let last = moments - 1;
    (0..most)
        .map(|k| (k * last + (most - 1) / 2) / (most - 1))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_triangles_leave_fewer_moments_with_both_ends() {
        assert_eq!(shown(5, 100), [0, 1, 2, 3, 4]);
        let few = shown(201, 10_000_000);
        assert_eq!(few.len(), LEAST_MOMENTS);
        assert_eq!((few[0], few[LEAST_MOMENTS - 1]), (0, 200));
        assert!(few.windows(2).all(|w| w[0] < w[1]));
    }
}

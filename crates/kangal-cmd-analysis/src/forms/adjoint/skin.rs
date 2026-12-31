// SPDX-License-Identifier: AGPL-3.0-or-later
//! The skin the pictures of the study show: which body and which side each
//! node is of, and the change of the result there.

use crate::analysis::SolvedBody;
use crate::analysis_fields::Skin;
use crate::engines::BodyOf;
use glam::DVec3;
use kangal_analysis::AnalysisError;
use kangal_field::{Sensitivity, SensitivityMap};
use kangal_kernel::parallel;

pub(super) struct OnSkin<'a> {
    pub(super) skin: &'a Skin,
    /// The place of its body among those of the study, of each triangle.
    pub(super) body: Vec<u32>,
    /// Of each node; zero where triangles look all ways.
    outward: Vec<DVec3>,
    /// The body of each node.
    of_node: Vec<u32>,
}

impl<'a> OnSkin<'a> {
    /// `solved` says which triangles are of which body; empty: there is one.
    pub(super) fn new(
        skin: &'a Skin,
        solved: &[SolvedBody],
        bodies: &[BodyOf],
    ) -> Result<OnSkin<'a>, AnalysisError> {
        const BROKEN: AnalysisError = AnalysisError::BadInput("the surface of the study it is of");
        let count = skin.nodes.len() as u32;
        if skin.triangles.iter().flatten().any(|n| *n >= count) {
            return Err(BROKEN);
        }
        let mut body = vec![0; skin.triangles.len()];
        for s in solved {
            let place = bodies.iter().position(|b| b.id == Some(s.body));
            let own = body.get_mut(s.skin[0]..s.skin[1]);
            own.ok_or(BROKEN)?.fill(place.ok_or(BROKEN)? as u32);
        }
        let mut out = OnSkin {
            skin,
            body,
            outward: vec![DVec3::ZERO; skin.nodes.len()],
            of_node: vec![0; skin.nodes.len()],
        };
        for t in 0..skin.triangles.len() {
            let area = out.area(t);
            for n in skin.triangles[t] {
                out.outward[n as usize] += area;
                out.of_node[n as usize] = out.body[t];
            }
        }
        for v in &mut out.outward {
            *v = v.normalize_or_zero();
        }
        Ok(out)
    }

    fn corners(&self, t: usize) -> [DVec3; 3] {
        self.skin.triangles[t].map(|n| self.skin.nodes[n as usize])
    }

    /// Out of the body, as long as the area, mm².
    pub(super) fn area(&self, t: usize) -> DVec3 {
        let [a, b, c] = self.corners(t);
        0.5 * (b - a).cross(c - a)
    }

    pub(super) fn middle(&self, t: usize) -> DVec3 {
        self.corners(t).into_iter().sum::<DVec3>() / 3.0
    }

    /// Six times the volume below triangle `t`, mm³.
    pub(super) fn below(&self, t: usize) -> f64 {
        let [a, b, c] = self.corners(t);
        a.dot(b.cross(c))
    }

    /// The face triangle `t` lies on, when that is known.
    pub(super) fn face(&self, t: usize) -> Option<(u32, u32)> {
        Some((self.body[t], *self.skin.faces.get(t)?))
    }

    /// The diagonal of the box around it, mm.
    pub(super) fn size(&self) -> f64 {
        let (lo, hi) = self.skin.bounds();
        (hi - lo).length()
    }

    /// The change of the result for 1 mm outward at each node, as a hump of
    /// `radius` mm; 0 on faces that are held.
    pub(super) fn raised(&self, change: &Sensitivity, radius: f64) -> Vec<f64> {
        // A node on the rim of a held face is of its neighbour, too.
        let mut free = vec![false; self.skin.nodes.len()];
        for t in 0..self.skin.triangles.len() {
            if !self.face(t).is_some_and(|f| change.held.contains(&f)) {
                for n in self.skin.triangles[t] {
                    free[n as usize] = true;
                }
            }
        }
        let map = SensitivityMap::new(change);
        parallel::map(self.skin.nodes.len(), |n| match free[n] {
            true => {
                let at = self.skin.nodes[n].to_array();
                map.raised(self.of_node[n], at, self.outward[n].to_array(), radius)
            }
            false => 0.0,
        })
    }

    /// How alike the surface answers over the hump at each node, percent: what
    /// `raised` is of what it would be if nothing cancelled.
    pub(super) fn alike(&self, change: &Sensitivity, radius: f64, raised: &[f64]) -> Vec<f64> {
        let mut sizes = change.clone();
        sizes.raw.iter_mut().for_each(|v| *v = v.abs());
        let whole = self.raised(&sizes, radius);
        let both = raised.iter().zip(whole);
        both.map(|(v, whole)| match whole > 0.0 {
            true => (100.0 * v.abs() / whole).min(100.0),
            false => 0.0,
        })
        .collect()
    }

    pub(super) fn outward(&self, n: usize) -> DVec3 {
        self.outward[n]
    }

    pub(super) fn body_of_node(&self, n: usize) -> usize {
        self.of_node[n] as usize
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! The heat of a field in the elements of the bodies, as a study of heat
//! takes it (docs/design/electro.md, "Into a study of heat").

use crate::heat::{heat_from_losses, HeatSource, Losses};
use crate::{AnalysisError, Meshed};
use kangal_field::{ElementBlock, ElementType, Mesh};

/// The elements that make heat, without the others.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct KeptLosses {
    pub nodes: Vec<[f64; 3]>,
    pub tets: Vec<[u32; 4]>,
    /// The number of the body each element is in.
    pub body: Vec<u32>,
    /// W/mm³, by element.
    pub density: Vec<f64>,
}

impl KeptLosses {
    /// `elements`: corners, body and density of each, of a mesh with `nodes`.
    pub fn of(
        nodes: &[[f64; 3]],
        elements: impl Iterator<Item = ([u32; 4], u32, f64)>,
    ) -> KeptLosses {
        let mut place = vec![u32::MAX; nodes.len()];
        let mut out = KeptLosses::default();
        for (corners, body, density) in elements.filter(|(_, _, d)| *d > 0.0) {
            let own = corners.map(|v| {
                let v = v as usize;
                if place[v] == u32::MAX {
                    place[v] = out.nodes.len() as u32;
                    out.nodes.push(nodes[v]);
                }
                place[v]
            });
            out.tets.push(own);
            out.body.push(body);
            out.density.push(density);
        }
        out
    }

    /// Do the lists belong together? They may come from a file.
    pub fn is_sound(&self) -> bool {
        let count = self.nodes.len() as u32;
        self.body.len() == self.tets.len()
            && self.density.len() == self.tets.len()
            && self.tets.iter().flatten().all(|v| *v < count)
            && self.density.iter().all(|d| *d >= 0.0 && d.is_finite())
            && self.nodes.iter().flatten().all(|v| v.is_finite())
    }

    /// The heat at the nodes of the bodies meshed as `on`.
    pub fn as_source(&self, name: &str, on: &[&Meshed]) -> Result<HeatSource, AnalysisError> {
        let mesh = Mesh {
            nodes: self.nodes.clone(),
            blocks: vec![ElementBlock {
                ty: ElementType::Tet4,
                conn: self.tets.as_flattened().to_vec(),
            }],
            ..Mesh::default()
        };
        let body: Vec<Option<usize>> = self.body.iter().map(|b| Some(*b as usize)).collect();
        let losses = Losses {
            mesh: &mesh,
            density: &self.density,
            body: &body,
        };
        heat_from_losses(name, &losses, on)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_makes_heat_is_kept() {
        let nodes = [
            [0.0; 3],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
        ];
        let elements = [([0, 1, 2, 3], 0, 0.0), ([1, 4, 2, 3], 1, 2e-3)];
        let kept = KeptLosses::of(&nodes, elements.into_iter());
        assert_eq!((kept.nodes.len(), kept.body.as_slice()), (4, &[1][..]));
        assert_eq!(kept.nodes[1], nodes[4]);
        assert!(kept.is_sound());
        let mut other = kept.clone();
        other.tets[0][3] = 9;
        assert!(!other.is_sound());
    }
}

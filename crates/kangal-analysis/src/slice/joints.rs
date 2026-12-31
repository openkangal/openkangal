// SPDX-License-Identifier: AGPL-3.0-or-later
//! What passes between two bodies of a slice that hold on to each other.

use super::section::line;
use super::Section;
use crate::structure::{BodyFace, Joint, JointResult, JointState};
use kangal_fe::flat::FlatSolution;
use kangal_field::flat::{side_place, SIDE_NODES};
use kangal_field::larger;
use std::collections::BTreeMap;

type Side = (u32, u8);

impl Section {
    /// The sides two bodies share: that of the one and that of the other.
    fn shared(&self) -> Vec<[Side; 2]> {
        let mut at: BTreeMap<[u32; 2], Vec<Side>> = BTreeMap::new();
        for (t, own) in (0u32..).zip(&self.mesh.triangles) {
            for (k, [a, b, _]) in (0u8..).zip(SIDE_NODES) {
                let ends = [own[a].min(own[b]), own[a].max(own[b])];
                at.entry(ends).or_default().push((t, k));
            }
        }
        let body = |s: &Side| self.mesh.bodies[s.0 as usize];
        let two = at
            .into_values()
            .filter_map(|s| <[Side; 2]>::try_from(s).ok());
        two.filter(|[a, b]| body(a) != body(b)).collect()
    }

    /// Do any two bodies share nodes?
    pub(super) fn touching(&self) -> bool {
        !self.shared().is_empty()
    }
}

/// The force the second side of `joint` puts on the first, from the stresses
/// of the first beside it.
pub(super) fn joint_result(section: &Section, r: &FlatSolution, joint: &Joint) -> JointResult {
    let on = |faces: &[BodyFace]| -> Vec<Side> {
        let own = faces
            .iter()
            .filter_map(|f| section.mesh.sides.get(&line(*f)));
        own.flatten().copied().collect()
    };
    let [first, second] = joint.kind.sides().map(on);
    let mut parts: Vec<([f64; 2], [f64; 2], f64)> = Vec::new();
    let mut pressure = 0.0;
    for [a, b] in section.shared() {
        let own = match (first.contains(&a), second.contains(&b)) {
            (true, true) => a,
            _ if first.contains(&b) && second.contains(&a) => b,
            _ => continue,
        };
        let (t, k) = (own.0 as usize, usize::from(own.1));
        let nodes =
            SIDE_NODES[k].map(|n| section.mesh.nodes[section.mesh.triangles[t][n] as usize]);
        // Three places by Simpson's rule: at the ends and in the middle, where
        // the stresses are.
        for (n, (s, w)) in [(0.0, 1.0), (1.0, 1.0), (0.5, 4.0)].into_iter().enumerate() {
            let p = side_place(&nodes, s, w / 6.0);
            let depth = (section.extent).depth(section.mesh.bodies[t] as usize, p.place[0]);
            let [x, y, _, xy] = r.stress[t][SIDE_NODES[k][n]];
            let pull = [
                x * p.normal[0] + xy * p.normal[1],
                xy * p.normal[0] + y * p.normal[1],
            ];
            let size = p.normal[0].hypot(p.normal[1]);
            let across = (pull[0] * p.normal[0] + pull[1] * p.normal[1]) / (size * size);
            pressure = larger(pressure, -across);
            parts.push((p.place, pull.map(|f| f * depth), size * depth));
        }
    }
    let area: f64 = parts.iter().map(|p| p.2).sum();
    let round = section.is_round();
    let mut at = [0.0; 2];
    if area > 0.0 {
        at = [0, 1].map(|k| parts.iter().map(|p| p.0[k] * p.2).sum::<f64>() / area);
    }
    if round {
        at[0] = 0.0;
    }
    let (mut force, mut moment) = ([0.0; 2], 0.0);
    for (p, f, _) in &parts {
        force[1] += f[1];
        if !round {
            force[0] += f[0];
            moment += (p[0] - at[0]) * f[1] - (p[1] - at[1]) * f[0];
        }
    }
    let f = &section.frame;
    JointResult {
        force: f.x * force[0] + f.y * force[1],
        moment: f.z * moment,
        at: section.place(at),
        area,
        pressure,
        gap: 0.0,
        tension: None,
        state: match area > 0.0 {
            true => JointState::Holding,
            false => JointState::Open,
        },
    }
}

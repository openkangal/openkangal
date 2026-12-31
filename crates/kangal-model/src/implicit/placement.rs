// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the cells of a TPMS or lattice fill stand (docs/design/
//! general-options.md, "Generative Texture"): turned about the part's X, Y
//! and Z axes, in this order, and moved. The angles and the shift are
//! parameters of the feature, there once one of them was set; the update
//! gives the expression the rotation and the grading line in the cells' own
//! axes as derived parameters ([`PLACED`]).

use super::{p, Grade, ImplicitBody, Param};
use glam::{DQuat, DVec3};
use serde_json::{json, Value};

/// The parameters of a placement: angles in radians, lengths in mm.
pub const PLACEMENT: [&str; 6] = ["TurnX", "TurnY", "TurnZ", "ShiftX", "ShiftY", "ShiftZ"];

/// The parameters derived from them: the rotation, its inverse, the shift
/// back, and the grading direction and start point in the cells' axes.
pub(super) const PLACED: [&str; 17] = [
    "@qx", "@qy", "@qz", "@qw", "@bx", "@by", "@bz", "@bw", "@mx", "@my", "@mz", "@cdx", "@cdy",
    "@cdz", "@cox", "@coy", "@coz",
];

impl ImplicitBody {
    /// Are the cells turned or moved (or were they once: the parameters
    /// stay, a formula may name them)?
    pub fn is_placed(&self) -> bool {
        self.param(PLACEMENT[0]).is_some()
    }

    /// Sets the placement parameter `name`, making all six when the
    /// feature has none, and writes the expression again.
    pub fn set_placement(&mut self, name: &str, value: f64) {
        if !PLACEMENT.contains(&name) {
            return;
        }
        if !self.is_placed() {
            if value == 0.0 {
                return;
            }
            self.params.extend(PLACEMENT.map(|n| Param {
                name: n.to_string(),
                value: 0.0,
            }));
        }
        self.set_param(name, value);
        self.regenerate();
    }

    /// Where the cells stand, as the beams of a lattice take it.
    pub(super) fn stands(&self) -> kangal_implicit::lattice::Place {
        kangal_implicit::lattice::Place {
            turn: self.turn(),
            shift: self.shift(),
        }
    }

    fn turn(&self) -> DQuat {
        let [x, y, z] = [0, 1, 2].map(|i| self.param(PLACEMENT[i]).unwrap_or(0.0));
        // Exact for no turn at all, so an unplaced fill keeps its bits.
        if [x, y, z] == [0.0; 3] {
            return DQuat::IDENTITY;
        }
        DQuat::from_rotation_z(z) * DQuat::from_rotation_y(y) * DQuat::from_rotation_x(x)
    }

    fn shift(&self) -> DVec3 {
        DVec3::from([3, 4, 5].map(|i| self.param(PLACEMENT[i]).unwrap_or(0.0)))
    }

    /// The values of [`PLACED`], with the grading direction and start in
    /// the part's axes.
    pub(super) fn placed(&self, dir: DVec3, start: DVec3) -> [f64; 17] {
        let (q, m) = (self.turn(), self.shift());
        let back = q.inverse();
        let d = back * dir;
        let o = back * (start - m);
        [
            q.x, q.y, q.z, q.w, back.x, back.y, back.z, back.w, -m.x, -m.y, -m.z, d.x, d.y, d.z,
            o.x, o.y, o.z,
        ]
    }

    /// The names of the grading direction and start point the cells of a
    /// graded TPMS read, in their own axes.
    pub(super) fn cell_line(&self) -> [&'static str; 6] {
        if self.is_placed() {
            [11, 12, 13, 14, 15, 16].map(|i| PLACED[i])
        } else {
            [0, 1, 2, 3, 4, 5].map(|i| super::DERIVED[i])
        }
    }

    /// Turns and moves the last node (the cells).
    pub(super) fn place(&self, nodes: &mut Vec<Value>) {
        if !self.is_placed() {
            return;
        }
        let quat = [0, 1, 2, 3].map(|i| p(PLACED[i]));
        nodes.push(json!({"op": "rotate@1", "a": nodes.len() - 1, "quat": quat}));
        let by = [3, 4, 5].map(|i| p(PLACEMENT[i]));
        nodes.push(json!({"op": "translate@1", "a": nodes.len() - 1, "by": by}));
    }

    /// The graded value `at` (a node in the part's axes) as the cells read
    /// it, in their own: moved and turned back.
    pub(super) fn unplace(&self, nodes: &mut Vec<Value>, at: usize) -> usize {
        if !self.is_placed() || self.grading.thickness == Grade::Constant {
            return at;
        }
        let by = [8, 9, 10].map(|i| p(PLACED[i]));
        nodes.push(json!({"op": "translate@1", "a": at, "by": by}));
        let quat = [4, 5, 6, 7].map(|i| p(PLACED[i]));
        nodes.push(json!({"op": "rotate@1", "a": nodes.len() - 1, "quat": quat}));
        nodes.len() - 1
    }
}

#[cfg(test)]
mod tests {
    use super::super::{ImplicitBody, Lattice, Tpms, DERIVED};
    use super::*;
    use crate::implicit::Grading;
    use kangal_implicit::{Graph, Tape};

    /// The filling of `b` alone (the input a ball of 100 mm), read with a
    /// grading along Z from -20 over 40 mm.
    fn tape(b: &ImplicitBody) -> Tape {
        let (dir, start) = (DVec3::Z, DVec3::new(0.0, 0.0, -20.0));
        let derived = [0.0, 0.0, 1.0, start.x, start.y, start.z, 40.0];
        let placed = b.placed(dir, start);
        let find = |names: &[&str], values: &[f64], n: &str| {
            names.iter().position(|x| *x == n).map(|i| values[i])
        };
        let params = |n: &str| {
            b.param(n)
                .or_else(|| find(&DERIVED, &derived, n))
                .or_else(|| find(&PLACED, &placed, n))
        };
        let graph = b.graph.replace(
            r#""name":"in0","op":"leaf@1""#,
            r#""op":"sphere@1","radius":100.0"#,
        );
        let none = |_: &str| None;
        let (g, root) = Graph::from_json_with_params(&graph, &none, &params)
            .unwrap_or_else(|e| panic!("{e}: {graph}"));
        Tape::new(&g, root).unwrap()
    }

    #[test]
    fn a_placed_fill_is_the_fill_seen_from_its_own_axes() {
        let fills = [
            ImplicitBody::tpms_fill(Tpms::Iwp, None, 9.0, 1.0, 0.0),
            ImplicitBody::lattice_fill(Lattice::Bcc, None, 9.0, 1.0, 0.5, 0.0),
        ];
        for plain in fills {
            let mut placed = plain.clone();
            placed.set_placement("TurnZ", 0.4);
            placed.set_placement("TurnX", -0.7);
            placed.set_placement("ShiftY", 2.5);
            let (a, b) = (tape(&plain), tape(&placed));
            for i in 0..200 {
                let t = i as f64;
                let q = DVec3::new((t * 0.7).sin(), (t * 1.3).cos(), (t * 0.31).sin()) * 25.0;
                let turned = DQuat::from_rotation_z(0.4) * DQuat::from_rotation_x(-0.7) * q
                    + DVec3::new(0.0, 2.5, 0.0);
                assert!((a.eval(q) - b.eval(turned)).abs() < 1e-9);
            }
        }
    }

    /// The wall still grows along the part's Z, not along the turned cells.
    #[test]
    fn a_grading_stays_in_the_part_when_the_cells_turn() {
        let mut b = ImplicitBody::lattice_fill(Lattice::Cubic, None, 10.0, 0.5, 0.0, 0.0);
        b.set_grading(Grading {
            thickness: Grade::Linear,
            ..Grading::default()
        });
        b.set_param("RadiusEnd", 1.5);
        b.set_placement("TurnX", std::f64::consts::FRAC_PI_2);
        let t = tape(&b);
        // On the axis of a strut along Z the value is minus the radius.
        for (z, r) in [(-20.0, 0.5), (0.0, 1.0), (20.0, 1.5)] {
            let v = t.eval(DVec3::new(0.0, 0.0, z));
            assert!((v + r).abs() < 1e-9, "at {z}: {v}");
        }
    }

    #[test]
    fn nothing_changes_until_a_placement_is_set() {
        let plain = ImplicitBody::tpms_fill(Tpms::Gyroid, None, 9.0, 1.0, 1.0);
        let mut same = plain.clone();
        same.set_placement("TurnX", 0.0);
        assert_eq!(plain, same);
    }
}

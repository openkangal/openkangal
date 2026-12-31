// SPDX-License-Identifier: AGPL-3.0-or-later
//! The two ways to solve the equations give the same.

use super::equations::Equations;
use super::gauge::Metal;
use super::ready::Lead;
use super::{MagneticMaterial, MagneticModel};
use crate::{ElectroError, ElectroMesh, Outside, RoundEdge, SolveOptions};
use kangal_field::edge::EdgeOrder;
use kangal_field::generate::box_tet4;
use kangal_linsolve::Analysis;

#[test]
fn iterations_led_by_the_edges_end_where_the_factor_does() {
    let steps = [0.0, 1.0, 2.0, 4.0];
    let made = box_tet4(&steps, &steps, &steps);
    let tets: Vec<[u32; 4]> = (made.blocks[0].conn.chunks(4))
        .map(|c| [c[0], c[1], c[2], c[3]])
        .collect();
    let mesh = ElectroMesh {
        nodes: made.nodes.clone(),
        region: (0..tets.len()).map(|t| u32::from(t % 3 == 0)).collect(),
        tets,
        outer: Vec::new(),
    };
    let model = MagneticModel {
        mesh: &mesh,
        materials: vec![MagneticMaterial::EMPTY, MagneticMaterial::straight(400.0)],
        windings: Vec::new(),
        outside: Outside {
            round: RoundEdge::Across,
            ..Outside::open(4.0)
        },
    };
    let equations = Equations::new(&model, EdgeOrder::Second, Metal::default()).unwrap();
    let a = equations.slope(&vec![0.0; equations.space.size()]).unwrap();
    let side: Vec<f64> = (0..a.nrows).map(|i| ((i * 7) % 11) as f64 - 5.0).collect();
    let bytes = Analysis::of(&a).unwrap().bytes();
    let solve = |memory: usize| {
        let options = SolveOptions {
            memory,
            ..SolveOptions::default()
        };
        let lead = Lead::new(&a, equations.are_edges(), &options)?.unwrap();
        assert_eq!(matches!(lead, Lead::Whole(_)), memory >= bytes);
        lead.solve(equations.joined(&a), std::slice::from_ref(&side), &options)
    };
    let (whole, led) = (solve(bytes).unwrap(), solve(bytes - 1).unwrap());
    let size = whole[0].iter().fold(0.0f64, |m, v| m.max(v.abs()));
    for (w, l) in whole[0].iter().zip(&led[0]) {
        assert!((w - l).abs() < 1e-5 * size, "{w} {l}");
    }
    assert_eq!(solve(0).err(), Some(ElectroError::TooLarge));
}

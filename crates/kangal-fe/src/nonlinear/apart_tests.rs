// SPDX-License-Identifier: AGPL-3.0-or-later
//! A metal that does not flow is an elastic body; once it flows nothing is left
//! of what its points keep of their own.

use super::super::test_parts::*;
use super::super::{Hardening, Law, Study};
use super::*;

/// A bar one element thick, held at an end and pushed across at the other.
fn sag(law: Law, large: bool) -> f64 {
    let mesh = block([120.0, 20.0, 10.0], [15, 2, 1], true, straight);
    let mut problem = empty();
    (0..3).for_each(|k| hold(&mut problem, &mesh, "x0", k, 0.0));
    force_on(&mut problem, &mesh, "x1", [0.0, 0.0, -100.0]);
    let model = one(mesh, problem);
    let mut study = Study::new(&model, vec![law]);
    study.large = large;
    watch_node(&mut study, [120.0, 0.0, 0.0]);
    let out = compute(&study);
    -out.history.last().unwrap().watched[0][2]
}

/// `F L^3 / 3 E I`. The elements share their whole change of volume no more: then
/// this bar went 1.4 times as far.
#[test]
fn a_thin_bar_of_metal_bends_as_an_elastic_one() {
    let hand = 100.0 * 120f64.powi(3) / (3.0 * YOUNG * 20.0 * 1000.0 / 12.0);
    for large in [false, true] {
        let elastic = sag(steel(), large);
        let metal = sag(metal(Hardening::ideal(YIELD)), large);
        println!("large {large}: elastic {elastic}, metal {metal}, by hand {hand}");
        close(elastic, hand, 0.03, "elastic");
        // With small displacements both are the same sum over the points.
        close(metal, elastic, if large { 1e-3 } else { 1e-6 }, "metal");
    }
}

/// What the flow sets free is booked as its work, all of it.
#[test]
fn flow_takes_the_own_part_and_books_it() {
    let mesh = block([10.0; 3], [1; 3], true, straight);
    let solid = Solid::new(0, &mesh, metal(Hardening::ideal(YIELD))).unwrap();
    let count = solid.points(0).len();
    let ratios: Vec<f64> = (0..count).map(|p| 1.0 + 1e-3 * p as f64).collect();
    let mut memory = vec![Memory::NEW; count];
    let before = solid.apart(0, &ratios, &memory).unwrap();
    assert_eq!(before.left(), 1.0);
    let sum: f64 = (0..count).map(|p| before.mean(p)).sum();
    assert!(sum.abs() < 1e-9 * solid.law.bulk(), "{sum}");
    memory.iter_mut().for_each(|m| m.gathered = 0.01);
    solid.settle(&before, &mut memory);
    let after = solid.apart(0, &ratios, &memory).unwrap();
    // Nine times the strain of first yield, 240 / 3 G = 0.00099.
    assert!(after.left() < 0.01, "{}", after.left());
    for (p, m) in memory.iter().enumerate() {
        let gone = before.energy(p) - after.energy(p);
        assert!((m.work - gone).abs() <= 1e-12 * before.energy(count - 1));
    }
    // Elastic bodies and linear elements know nothing of it.
    let elastic = Solid::new(0, &mesh, steel()).unwrap();
    assert!(elastic.apart(0, &ratios, &memory).is_none());
    let four = block([10.0; 3], [1; 3], false, straight);
    let four = Solid::new(0, &four, metal(Hardening::ideal(YIELD))).unwrap();
    assert!(four.apart(0, &[1.0], &memory[..1]).is_none());
}

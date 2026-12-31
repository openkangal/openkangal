// SPDX-License-Identifier: AGPL-3.0-or-later

use super::{LaidShell, OnCell, Weakest};
use crate::thin::Wall;
use glam::DVec3;
use kangal_composite::failure::{Criterion, Mode};
use kangal_composite::{typical::typical, Layer, Stack, Surroundings};

fn on(stack: Stack) -> OnCell {
    OnCell {
        plies: (0..stack.layers.len()).map(|n| 10 + n).collect(),
        stack,
        up: DVec3::Z,
        zero: DVec3::X,
    }
}

fn shell(normal: DVec3, stack: Stack, around: Surroundings) -> LaidShell {
    LaidShell::new(&[(normal, on(stack))], &typical(), &around).unwrap()
}

fn least(all: &[Weakest]) -> Weakest {
    let by = |a: &&Weakest, b: &&Weakest| a.reserve.factor.total_cmp(&b.reserve.factor);
    *all.iter().min_by(by).unwrap()
}

#[test]
fn a_pulled_layer_holds_its_strength_over_its_stress() {
    let s = shell(DVec3::Z, Stack::of(0, &[0.0]), Surroundings::default());
    // One layer of 181 GPa stretched by 0.1 % and free to get narrower.
    let strains = [1e-3, -0.28e-3, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    let found = s.cells[0]
        .at(&strains, 0.0, None, Criterion::LargestStress)
        .unwrap();
    let weakest = least(&found);
    assert_eq!(weakest.ply, Some(10));
    assert_eq!(weakest.reserve.mode, Mode::FibrePull);
    let wanted = typical()[0].strength.unwrap().pull1 / 181.0;
    assert!((weakest.reserve.factor / wanted - 1.0).abs() < 1e-9);
}

/// The same state of the same plies, on an element that looks along the plies
/// and on one that looks against them.
#[test]
fn the_side_an_element_looks_to_changes_nothing() {
    // A fabric among them, which Puck's criterion is not made for.
    let layers = [(0, 30.0), (0, 0.0), (2, 10.0), (0, 90.0)];
    let stack = Stack::new(layers.map(|(m, a)| Layer::new(m, a)).to_vec());
    let cold = Surroundings {
        warmer: -100.0,
        moisture: 0.0,
        shrunk: false,
    };
    let above = shell(DVec3::Z, stack.clone(), cold);
    let below = shell(-DVec3::Z, stack, cold);
    // The first axis stays, the second and the normal turn round.
    let turn = [1.0, 1.0, -1.0, -1.0, -1.0, 1.0, -1.0, 1.0];
    let whole = [8e-4, -3e-4, 5e-4, 4e-4, 2e-4, -3e-4, 1e-4, 2e-4];
    let start = [-1e-4, -2e-4, 1e-4, 1e-5, -2e-5, 3e-5, 0.0, 0.0];
    let turned = |s: [f64; 8]| -> [f64; 8] { std::array::from_fn(|i| s[i] * turn[i]) };
    let of = |s: &LaidShell, whole, start| {
        let all = s.cells[0].at(&whole, 1.0, Some((start, 1.0)), Criterion::Puck);
        least(&all.unwrap())
    };
    let (a, b) = (
        of(&above, whole, start),
        of(&below, turned(whole), turned(start)),
    );
    assert_eq!(a.ply, b.ply);
    let (x, y) = (a.reserve.factor, b.reserve.factor);
    assert!(x > 0.0 && x.is_finite());
    assert!((x / y - 1.0).abs() < 1e-6, "{x} and {y}");
}

#[test]
fn the_plies_lie_beside_the_element() {
    for (normal, side) in [(DVec3::Z, 1.0), (-DVec3::Z, -1.0)] {
        let s = shell(normal, Stack::of(0, &[0.0, 90.0]), Surroundings::default());
        let Wall::Laid { layers, of, heat } = s.wall() else {
            panic!("plies are laid");
        };
        // Two layers of 0.125 mm.
        assert_eq!(layers[0].offset, side * 0.125);
        assert_eq!(of, [(0, DVec3::X)]);
        assert_eq!(heat[0].len(), 2);
    }
}

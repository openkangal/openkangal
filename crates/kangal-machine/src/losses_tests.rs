// SPDX-License-Identifier: AGPL-3.0-or-later
//! Iron in a field that is the same everywhere and swings as a sine: the
//! currents take `pi² d² f² B² / (6 rho gamma)`, the rest goes with `f B²`.
use super::*;
use crate::drawing::tests::{asked, iron, machine};
use crate::field::{Filling, Region};
use crate::{Outline, Plan};

pub(crate) const M270: Sheets = Sheets {
    at_50_hz: 2.7,
    thickness: 0.35,
    resistivity: 5.2e-4,
    density: 7650.0,
    filled: 0.97,
    cut: None,
};

/// A ring of iron in another, both round the axis.
pub(crate) fn rings() -> Field {
    let ring = |a, b| {
        vec![Region {
            outline: Outline::ring(a, b, 120),
            filling: Filling::iron(iron()),
        }]
    };
    Field::new(Plan {
        inner: ring(8.0, 24.0),
        outer: ring(26.0, 35.0),
        gap: [24.0, 26.0],
        inner_turns: true,
        sectors: 1,
        opposite: false,
        start: [0.0; 2],
        outside: 40.0,
        size: 4.0,
        off: 2e-2,
        along_gap: None,
    })
    .unwrap()
}

/// The potential of a flux density that is everywhere the same: `b` V·s/mm² in the iron, so
/// `filled` times that over the stack, as the field tells it.
pub(crate) fn even(field: &Field, b: P) -> Vec<f64> {
    let b = b.map(|v| M270.filled * v);
    let mut out = vec![0.0; field.unknowns];
    for half in &field.halves {
        for (p, own) in half.mesh.mesh.nodes.iter().zip(&half.unknown) {
            if let Some((u, sign)) = own {
                out[*u as usize] = sign * (b[0] * p[1] - b[1] * p[0]);
            }
        }
    }
    out
}

/// `count` moments of half a period; `size`: T along both axes, `later`: how
/// much later the second one comes, rad.
fn moments(field: &Field, count: usize, size: P, later: f64) -> Vec<State> {
    let at = |i: usize| {
        let turn = PI * i as f64 / count as f64;
        let now = [size[0] * turn.cos(), size[1] * (turn - later).cos()];
        State {
            angle: 0.0,
            currents: [0.0; PHASES],
            potential: even(field, now.map(|b| b * TESLA)),
            lowest: 0.0,
            energy: 0.0,
        }
    };
    (0..count).map(at).collect()
}

/// W for each kg of iron, not of the stack, at `hertz` on one side; each triangle alike.
pub(crate) fn per_kilogram(field: &Field, found: &IronLosses, turns: bool, hertz: f64) -> f64 {
    let mass = M270.filled * M270.density * 1e-9;
    let of = |own: [f64; 2]| (own[0] * hertz + own[1] * hertz * hertz) / mass;
    let area: f64 = field
        .triangle_areas()
        .iter()
        .enumerate()
        .filter(|(t, _)| field.is_turning(*t) == turns && field.region_of(*t).is_some())
        .map(|(_, a)| a)
        .sum();
    let side = if turns { found.turning } else { found.standing };
    let mean = of(side) / area;
    for (t, own) in found.by_triangle.iter().enumerate() {
        if field.is_turning(t) == turns && field.region_of(t).is_some() {
            assert!((of(*own) - mean).abs() < 1e-9 * mean, "{t}: {own:?} {mean}");
        }
    }
    mean
}

fn near(is: f64, wanted: f64) {
    assert!((is / wanted - 1.0).abs() < 1e-6, "{is} for {wanted}");
}

#[test]
fn a_named_grade_has_its_loss_at_50_hz() {
    for (tesla, hertz, all) in [
        (1.5, 50.0, 2.7),
        (1.0, 50.0, 1.2),
        (1.5, 100.0, 5.969_865_5),
        (1.0, 400.0, 16.691_658_9),
    ] {
        near(M270.of_sine(tesla, hertz), all);
    }
    assert!(M270.fits());
    // The classical part, π² d² f² B² / (6 ρ γ).
    let currents = M270.currents() * 0.5 * (TAU * 50.0 * 1.5e-6).powi(2);
    near(currents / 7650e-9, 0.284_932_7);
    let thick = Sheets {
        thickness: 2.0,
        ..M270
    };
    assert!(!thick.fits());
}

/// The steps between `n` moments see `(sin x / x)²` of the currents,
/// `x = pi / (2 n)`.
#[test]
fn iron_that_stands_in_a_field_that_swings() {
    let field = rings();
    let of = |count, size, later, hertz| {
        let states = moments(&field, count, size, later);
        per_kilogram(&field, &in_iron(&field, &states, &M270), false, hertz)
    };
    near(of(6, [1.5, 0.0], 0.0, 50.0), 2.693_549_5);
    near(of(12, [1.5, 0.0], 0.0, 50.0), 2.698_376_3);
    near(of(24, [1.5, 0.0], 0.0, 50.0), 2.699_593_4);
    // 8.586906 and 0.9943015 of 8.104753.
    near(of(12, [0.0, 1.0], 0.0, 400.0), 16.645_473_5);
    // A slanted one is as strong as its size, one that turns has it twice.
    near(of(12, [0.9, 1.2], 0.0, 50.0), 2.698_376_3);
    near(of(12, [1.5, 1.5], 0.5 * PI, 50.0), 2.0 * 2.698_376_3);
}

/// On the side that turns only the currents count. Of twelve moments of a sine
/// the eleven steps between them are taken: 1.0816125 of the whole.
#[test]
fn iron_that_turns_has_the_currents_alone() {
    let field = rings();
    let states = moments(&field, 12, [1.5, 0.0], 0.0);
    let found = in_iron(&field, &states, &M270);
    assert_eq!(found.turning[0], 0.0);
    let own = per_kilogram(&field, &found, true, 50.0);
    near(own, 1.081_612_498 * 0.284_932_7);
}

/// Twelve slots with twenty conductors each: 80 of a phase, one after the other.
/// By hand: a slot of 76.576 mm² less 6e-5 of it for its straight sides, its
/// middle 32.681 mm from the axis, coils over one slot: 26.879 mm at each end.
#[test]
fn a_winding_has_the_resistance_of_its_wire() {
    let m = Machine::new(&machine(12, 10), &asked(5)).unwrap();
    let copper = Copper {
        resistivity: 1.72e-5,
        filled: 0.45,
        around_end: None,
        paths: 1,
    };
    let near = |is: f64, wanted: f64| assert!((is / wanted - 1.0).abs() < 2e-4, "{is} {wanted}");
    near(copper.end(&m), 26.8788);
    near(copper.resistance(&m, 50.0), 0.061_397);
    let given = Copper {
        around_end: Some(30.0),
        paths: 2,
        ..copper
    };
    // 1.72e-5 · 80 · 80 mm over 76.576 · 0.45 / 20 mm², twice beside each other.
    near(given.resistance(&m, 50.0), 0.015_972_2);
}

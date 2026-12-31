// SPDX-License-Identifier: AGPL-3.0-or-later
//! What holds for every laminate.

use crate::properties::polar;
use crate::test_materials::{close, foam, thin_carbon};
use crate::turn::{strain_to_layer, stress_to_laminate, stress_to_layer};
use crate::{CompositeError, Laminate, Layer, Loads, Place, Response, Stack, Surroundings};

const AROUND: Surroundings = Surroundings {
    warmer: -150.0,
    moisture: 0.004,
    shrunk: false,
};

fn loads() -> Loads {
    Loads {
        forces: [120.0, -45.0, 30.0],
        moments: [2.0, 1.5, -0.7],
    }
}

fn skew() -> Stack {
    Stack::of(0, &[0.0, 30.0, -60.0, 45.0, 90.0, 10.0])
}

fn laminate(stack: &Stack) -> Laminate {
    Laminate::new(stack, &[thin_carbon(), foam()]).unwrap()
}

fn parts(r: &Response) -> [[f64; 3]; 2] {
    [r.strain, r.curvature]
}

#[test]
fn stresses_of_the_layers_add_up_to_the_loads() {
    let l = laminate(&skew());
    let r = l.response(&loads(), &AROUND).unwrap();
    let states = l.states(&r, &AROUND);
    let mut sums = [[0.0; 3]; 2];
    // Simpson over each layer is exact for stresses times z.
    for s in &states {
        let t = l.layers()[s.layer].thickness();
        let weight = if s.place == Place::Middle { 4.0 } else { 1.0 } * t / 6.0;
        for (i, stress) in s.stress_in_laminate(&l).into_iter().enumerate() {
            sums[0][i] += weight * stress;
            sums[1][i] += weight * stress * s.z;
        }
    }
    for i in 0..3 {
        close(sums[0][i], loads().forces[i], 1e-9);
        close(sums[1][i], loads().moments[i], 1e-9);
    }
}

#[test]
fn turned_laminate_under_turned_loads_does_the_same() {
    let by = 37.0f64;
    let own = laminate(&skew()).response(&loads(), &AROUND).unwrap();
    let turned_loads = Loads {
        forces: stress_to_laminate(loads().forces, by.to_radians()),
        moments: stress_to_laminate(loads().moments, by.to_radians()),
    };
    let turned = laminate(&skew().turned(by));
    let there = turned.response(&turned_loads, &AROUND).unwrap();
    for (own, there) in parts(&own).into_iter().zip(parts(&there)) {
        let back = strain_to_layer(there, by.to_radians());
        for i in 0..3 {
            close(back[i], own[i], 1e-9);
        }
    }
}

#[test]
fn seen_from_the_other_side_it_is_the_same() {
    let own = laminate(&skew()).response(&loads(), &AROUND).unwrap();
    // Turned over about x: y and z change sign.
    let ([fx, fy, fxy], [mx, my, mxy]) = (loads().forces, loads().moments);
    let over = Loads {
        forces: [fx, fy, -fxy],
        moments: [-mx, -my, mxy],
    };
    let there = laminate(&skew().flipped())
        .response(&over, &AROUND)
        .unwrap();
    for (i, sign) in [1.0, 1.0, -1.0].into_iter().enumerate() {
        close(there.strain[i], sign * own.strain[i], 1e-9);
        close(there.curvature[i], -sign * own.curvature[i], 1e-9);
    }
}

#[test]
fn power_does_not_depend_on_the_axes() {
    let (stress, strain) = ([10.0, -4.0, 7.0], [1e-3, 2e-3, -5e-4]);
    let power = |s: [f64; 3], e: [f64; 3]| -> f64 { s.iter().zip(&e).map(|(s, e)| s * e).sum() };
    let own = power(stress, strain);
    for a in [0.3, 1.2, -2.0] {
        close(
            power(stress_to_layer(stress, a), strain_to_layer(strain, a)),
            own,
            1e-12,
        );
    }
}

#[test]
fn symmetric_laminates_do_not_warp() {
    let l = laminate(&Stack::of(0, &[45.0, 0.0, -45.0, 90.0]).mirrored(false));
    let r = l.response(&Loads::default(), &AROUND).unwrap();
    assert!(r.curvature.iter().all(|k| k.abs() < 1e-12), "{r:?}");
    assert!(r.rise(300.0, 200.0) < 1e-7);
}

/// Two crossed layers of equal thickness, by hand from the balance: the
/// curvature of a bimetal in plane stress, equal and opposite along both axes.
#[test]
fn crossed_layers_bend_into_a_saddle() {
    let l = laminate(&Stack::of(0, &[0.0, 90.0]));
    let cooled = Surroundings {
        warmer: -100.0,
        moisture: 0.0,
        shrunk: false,
    };
    let r = l.response(&Loads::default(), &cooled).unwrap();
    close(r.curvature[0], -r.curvature[1], 1e-9);
    assert!(r.curvature[2].abs() < 1e-12);
    // Middle to edges, half of L² k / 8 up and half down.
    let k = r.curvature[0].abs();
    close(r.rise(200.0, 200.0), 2.0 * k * 200.0 * 200.0 / 8.0, 1e-9);
    // The strain energy is smallest: no other curvature leaves less stress.
    let energy = |by: f64| -> f64 {
        let other = Response {
            curvature: r.curvature.map(|k| k * by),
            ..r
        };
        let states = l.states(&other, &cooled);
        let own = |s: &crate::LayerState| {
            let e = l.layers()[s.layer].material.lamina.strain_of(s.stress);
            let weight = if s.place == Place::Middle { 4.0 } else { 1.0 };
            weight * (0..3).map(|i| s.stress[i] * e[i]).sum::<f64>()
        };
        states.iter().map(own).sum()
    };
    assert!(energy(1.0) < energy(1.01) && energy(1.0) < energy(0.99));
}

#[test]
fn layers_at_60_degrees_are_even_in_the_plane() {
    let points = polar(&Stack::of(0, &[0.0, 60.0, -60.0]), &[thin_carbon()], 12).unwrap();
    let first = points[0].plane;
    assert_eq!(points.len(), 12);
    // Coupled with bending, so only a symmetric one is even as a whole.
    let points = polar(
        &Stack::of(0, &[0.0, 60.0, -60.0]).mirrored(false),
        &[thin_carbon()],
        12,
    )
    .unwrap();
    for p in &points {
        close(p.plane.ex, points[0].plane.ex, 1e-9);
        close(p.plane.gxy, p.plane.ex / (2.0 * (1.0 + p.plane.nuxy)), 1e-9);
    }
    assert!(points[0].plane.ex > first.ex);
    assert!((points[0].bending.ex / points[3].bending.ex - 1.0).abs() > 0.1);
}

#[test]
fn polar_of_one_layer_is_the_layer() {
    let points = polar(&Stack::of(0, &[30.0]), &[thin_carbon()], 12).unwrap();
    close(points[1].plane.ex, 181_000.0, 1e-9);
    close(points[4].plane.ex, 10_300.0, 1e-9);
    close(points[1].bending.ex, 181_000.0, 1e-9);
}

#[test]
fn refusals_name_the_layer() {
    let made = |stack: Stack| Laminate::new(&stack, &[thin_carbon()]);
    assert_eq!(made(Stack::default()), Err(CompositeError::Empty));
    let wrong = made(Stack::of(3, &[0.0])).unwrap_err();
    assert_eq!(
        wrong,
        CompositeError::UnknownMaterial {
            layer: 0,
            material: 3
        }
    );
    let thin = Stack::new(vec![Layer::new(0, 0.0), Layer::new(0, 0.0).thick(0.0)]);
    assert_eq!(made(thin), Err(CompositeError::Thickness { layer: 1 }));
    let mut soft = thin_carbon();
    soft.lamina.nu12 = 5.0;
    assert!(matches!(
        Laminate::new(&Stack::of(0, &[0.0]), &[soft]),
        Err(CompositeError::Elasticity(_))
    ));
}

#[test]
fn the_section_says_the_same_as_the_laminate() {
    let l = laminate(&skew());
    let turned = vec![0.1; 6];
    let section = l.section(0.2, &turned, &AROUND);
    assert_eq!(section.len(), 6);
    close(section[1].angle, 0.3 + 30f64.to_radians(), 1e-12);
    close(section[0].free[1], -150.0 * 22.5e-6 + 0.004 * 0.6, 1e-12);
    let sum: f64 = section.iter().map(|s| s.thickness).sum();
    close(sum, l.thickness(), 1e-12);
}

#[test]
fn a_library_wood_becomes_a_layer() {
    let library = kangal_matdata::builtin::materials();
    let wood = library
        .iter()
        .find(|m| m.elasticity.as_ref().is_some_and(|e| !e.is_isotropic()))
        .expect("the library has woods");
    let own = lamina_of(wood);
    assert!(own.e1 > 5.0 * own.e2, "{own:?}");
    let steel = library
        .iter()
        .find(|m| m.elasticity.as_ref().is_some_and(|e| e.is_isotropic()))
        .unwrap();
    let (e, nu) = steel.isotropic_at(293.15).unwrap();
    let own = lamina_of(steel);
    close(own.e1, e, 1e-9);
    close(own.nu12, nu, 1e-9);
    close(own.g13, 0.5 * e / (1.0 + nu), 1e-9);
}

fn lamina_of(m: &kangal_matdata::Material) -> crate::Lamina {
    crate::Lamina::of(m, 293.15).unwrap()
}

// SPDX-License-Identifier: AGPL-3.0-or-later

use super::{layers, states, Lying};
use glam::DVec3;
use kangal_composite::{Kind, Lamina, Laminate, Layer, Loads, PlyMaterial, Stack, Surroundings};
use kangal_shell::grid::{grid, Cells};
use kangal_shell::{Model, TURN_X, TURN_Y, TURN_Z, X, Y, Z};

fn carbon() -> PlyMaterial {
    let mut own = Lamina::new(181e3, 10.3e3, 0.28, 7.17e3).with_heat(0.02e-6, 22.5e-6);
    own.g13 = 7.17e3;
    own.g23 = 3.8e3;
    let mut m = PlyMaterial::new("Carbon", Kind::OneDirection, 0.25, own);
    m.density = 1.6e-6;
    m
}

/// Not symmetric and not balanced: no term is zero.
fn uneven() -> Laminate {
    let mut own: Vec<Layer> = [30.0, 0.0, -45.0, 90.0].map(|a| Layer::new(0, a)).to_vec();
    own.push(Layer::new(1, 10.0));
    let glass = Lamina::new(24e3, 24e3, 0.12, 3.8e3).with_heat(15e-6, 15e-6);
    let glass = PlyMaterial::new("Glass", Kind::Fabric, 0.3, glass);
    Laminate::new(&Stack::new(own), &[carbon(), glass]).unwrap()
}

const COLD: Surroundings = Surroundings {
    warmer: -100.0,
    moisture: 0.0,
    shrunk: false,
};

/// Equal up to rounding, against the largest of its kind.
fn near(is: f64, wanted: f64, scale: f64) {
    assert!((is - wanted).abs() < 1e-10 * scale, "{is} is not {wanted}");
}

/// Two programs that share no line: the layers of the shell and the theory of
/// the laminate.
#[test]
fn both_theories_have_the_same_stiffness() {
    let l = uneven();
    let shell = layers(&l, &Lying::default(), &COLD);
    let stiffness = shell.stiffness().unwrap();
    let own = l.stiffness();
    let t = l.thickness();
    for j in 0..6 {
        let mut unit = [0.0; 8];
        unit[j] = 1.0;
        let is = stiffness.forces(&unit);
        let k = j % 3;
        for i in 0..3 {
            let (above, below) = if j < 3 {
                (own.a, own.b)
            } else {
                (own.b, own.d)
            };
            let scale = own.a[0][0] * if j < 3 { 1.0 } else { t };
            near(is[i], above[i][k], scale);
            near(is[3 + i], below[i][k], scale * t);
        }
    }
    let free = l.free_loads(&COLD);
    let held = shell.free_forces();
    for i in 0..6 {
        near(held[i], free[i], free[0].abs().max(free[1].abs()));
    }
}

#[test]
fn both_theories_have_the_same_stresses() {
    let l = uneven();
    let loads = Loads {
        forces: [120.0, -30.0, 15.0],
        moments: [4.0, 9.0, -2.0],
    };
    let r = l.response(&loads, &COLD).unwrap();
    let mut strains = [0.0; 8];
    strains[..3].copy_from_slice(&r.strain);
    strains[3..6].copy_from_slice(&r.curvature);
    let shell = layers(&l, &Lying::default(), &COLD);
    let found = states(&l, &shell, &strains, 1.0);
    let own = l.states(&r, &COLD);
    assert_eq!(found.len(), own.len());
    let scale = own.iter().fold(0.0f64, |m, s| m.max(s.stress[0].abs()));
    for (is, wanted) in found.iter().zip(&own) {
        assert_eq!((is.layer, is.place), (wanted.layer, wanted.place));
        for i in 0..3 {
            near(is.stress[i], wanted.stress[i], scale);
            near(is.strain[i], wanted.strain[i], 1.0);
        }
        assert_eq!(is.shear, [0.0; 2]);
    }
}

/// An element that lies turned under the laminate, and fibres that draping has
/// turned by as much, give what the turned laminate gives.
#[test]
fn turned_elements_and_fibres() {
    let l = uneven();
    let by = 0.3f64;
    let turned = [by; 5];
    let rosette = Lying {
        rosette: by,
        ..Lying::default()
    };
    let fibres = Lying {
        turned: &turned,
        ..Lying::default()
    };
    let one = layers(&l, &rosette, &COLD);
    let other = layers(&l, &fibres, &COLD);
    assert_eq!(one, other);
    for (own, was) in one.layers.iter().zip(l.layers()) {
        near(own.angle, was.angle.to_radians() + by, 1.0);
    }
}

/// Four plies of 0.25 mm with 1600 kg/m³: a square metre weighs 1.6 kg, so a
/// square millimetre 1.6e-9 t. Statics would never show a wrong unit.
#[test]
fn a_shell_weighs_its_laminate_in_tonnes() {
    let l = Laminate::new(&Stack::of(0, &[0.0; 4]), &[carbon()]).unwrap();
    let mass = layers(&l, &Lying::default(), &Surroundings::default()).masses()[0];
    near(mass, 1.6e-9, 1.6e-9);
}

/// A strip of 100 by 10 by 1 mm with all fibres along it, clamped at one end:
/// `1.8751² / 2π √(E1 t² / (12 ρ L⁴))` is 171.81 Hz.
#[test]
fn a_carbon_strip_swings_as_fast_as_it_should() {
    let l = Laminate::new(&Stack::of(0, &[0.0; 4]), &[carbon()]).unwrap();
    let mut m = Model::default();
    let own = layers(&l, &Lying::default(), &Surroundings::default());
    m.layers.push(own);
    let at = |s: f64, t: f64| DVec3::new(100.0 * s, 10.0 * t, 0.0);
    grid(&mut m, [40, 4], Cells::Quads, 0, |_| DVec3::X, at).unwrap();
    m.hold_where(|p| p.x == 0.0, &[X, Y, Z, TURN_X, TURN_Y, TURN_Z]);
    let first = m.vibrate(1, &|| false).unwrap().modes[0].frequency;
    println!("{first} Hz, by hand 171.81");
    assert!((first / 171.81 - 1.0).abs() < 0.02, "{first}");
}

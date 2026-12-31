// SPDX-License-Identifier: AGPL-3.0-or-later

use crate::failure::sandwich::{wrinkling_stress, WrinklingRule};
use crate::failure::Mode;
use crate::test_materials::{close, foam, thin_carbon};
use crate::{Core, Laminate, Layer, Loads, Stack, Surroundings};

/// "On Wrinkling in Sandwich Panels with an Orthotropic Core", example 1.
#[test]
fn published_wrinkling_stresses() {
    close(wrinkling_stress(0.909, 210e3, 4.0, 1.905), 106.32, 3e-4);
    close(wrinkling_stress(0.825, 210e3, 4.0, 1.905), 96.49, 3e-4);
}

fn panel(cell: Option<f64>) -> Laminate {
    let mut core = foam();
    core.core = Some(Core { e3: 70.0, cell });
    let faces = [0.0, 90.0, 0.0, 90.0].map(|a| Layer::new(0, a));
    let mut layers = faces.to_vec();
    layers.push(Layer::new(1, 0.0));
    layers.extend(faces.iter().rev());
    Laminate::new(&Stack::new(layers), &[thin_carbon(), core]).unwrap()
}

#[test]
fn faces_under_pressure_wrinkle() {
    let l = panel(None);
    let none = Surroundings::default();
    let r = l.response(&Loads::forces(-100.0, 0.0, 0.0), &none).unwrap();
    let e = l.sandwich(&r, WrinklingRule::THEORY).unwrap().unwrap();
    assert_eq!(e.mode, Mode::FaceWrinkles);
    // Both faces of 0.5 mm carry nearly all: 100 MPa. A cross ply face has the
    // mean of both moduli, nearly.
    let limit = wrinkling_stress(0.825, 0.5 * (181e3 + 10.3e3), 70.0, 70.0 / 2.6);
    close(e.value, 100.0 / limit, 2e-2);
    let half = l.sandwich(&r, WrinklingRule::ALLOWANCE).unwrap().unwrap();
    close(half.value, e.value * 0.825 / 0.5, 1e-9);
    // Pulled along x, a face is pushed across it by its contraction alone.
    let r = l.response(&Loads::forces(100.0, 0.0, 0.0), &none).unwrap();
    let pulled = l.sandwich(&r, WrinklingRule::THEORY).unwrap();
    assert!(pulled.is_none_or(|p| p.value < 0.1 * e.value));
}

/// An even face is as strong in every direction, whatever way it is pushed.
#[test]
fn an_even_face_has_no_weak_direction() {
    let own = crate::Lamina::even(70e3, 0.33);
    let metal = crate::PlyMaterial::new("Aluminium", crate::Kind::Even, 0.5, own);
    let mut core = foam();
    core.core = Some(Core {
        e3: 70.0,
        cell: None,
    });
    let layers = [0, 1, 0].map(|m| Layer::new(m, 0.0)).to_vec();
    let l = Laminate::new(&Stack::new(layers), &[metal, core]).unwrap();
    let none = Surroundings::default();
    let of = |f: Loads| {
        let r = l.response(&f, &none).unwrap();
        let e = l.sandwich(&r, WrinklingRule::THEORY).unwrap().unwrap();
        e.value
    };
    let along = of(Loads::forces(-100.0, 0.0, 0.0));
    close(of(Loads::forces(-50.0, -50.0, 50.0)), along, 1e-3);
    let limit = wrinkling_stress(0.825, 70e3, 70.0, 70.0 / 2.6);
    close(along, 100.0 / limit, 2e-2);
}

#[test]
fn wide_cells_let_the_faces_dimple() {
    let none = Surroundings::default();
    let l = panel(Some(80.0));
    let r = l.response(&Loads::forces(-100.0, 0.0, 0.0), &none).unwrap();
    let e = l.sandwich(&r, WrinklingRule::THEORY).unwrap().unwrap();
    assert_eq!(e.mode, Mode::FaceDimples);
}

/// NASA CR-1457, equations 2.1-4 and 2.3-11, for even faces of 0.5 mm on a
/// core of `c`: 2 E / (1 - nu²) (t / s)² and h² G / c.
#[test]
fn dimples_and_crimping_follow_the_handbook() {
    let of = |cell: Option<f64>, soft: f64| {
        let own = crate::Lamina::even(70e3, 0.33);
        let metal = crate::PlyMaterial::new("Aluminium", crate::Kind::Even, 0.5, own);
        let mut core = foam();
        // Stiff through the thickness, so that no face wrinkles first.
        core.core = Some(Core { e3: 1e9, cell });
        (core.lamina.g13, core.lamina.g23) = (soft, soft);
        let c = core.thickness;
        let layers = [0, 1, 0].map(|m| Layer::new(m, 0.0)).to_vec();
        let l = Laminate::new(&Stack::new(layers), &[metal, core]).unwrap();
        let none = Surroundings::default();
        let r = l.response(&Loads::forces(-100.0, 0.0, 0.0), &none);
        let e = l.sandwich(&r.unwrap(), WrinklingRule::THEORY);
        (e.unwrap().unwrap(), c)
    };
    let (dimples, _) = of(Some(80.0), 27.0);
    assert_eq!(dimples.mode, Mode::FaceDimples);
    let limit = 2.0 * 70e3 / (1.0 - 0.33 * 0.33) * (0.5_f64 / 80.0).powi(2);
    // The core carries 2 % of the force.
    close(dimples.value, 100.0 / limit, 3e-2);
    let (crimps, c) = of(None, 1.0);
    assert_eq!(crimps.mode, Mode::CoreCrimps);
    close(crimps.value, 100.0 * c / (c + 0.5).powi(2), 1e-6);
}

#[test]
fn a_bent_panel_wrinkles_on_the_pushed_side_as_much_as_from_the_other_side() {
    let l = panel(None);
    let none = Surroundings::default();
    let of = |m: f64| {
        let r = l.response(&Loads::moments(m, 0.0, 0.0), &none).unwrap();
        l.sandwich(&r, WrinklingRule::THEORY).unwrap().unwrap()
    };
    close(of(500.0).value, of(-500.0).value, 1e-9);
    assert_eq!(of(500.0).mode, Mode::FaceWrinkles);
}

#[test]
fn without_a_core_there_is_nothing_to_judge() {
    let l = Laminate::new(&Stack::of(0, &[0.0]), &[thin_carbon()]).unwrap();
    let none = Surroundings::default();
    let r = l.response(&Loads::forces(-1.0, 0.0, 0.0), &none).unwrap();
    assert_eq!(l.sandwich(&r, WrinklingRule::THEORY).unwrap(), None);
}

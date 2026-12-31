// SPDX-License-Identifier: AGPL-3.0-or-later
//! A box of 100 by 50 with walls of 2 mm, against the formulas by hand.

use crate::test_materials::close;
use crate::{Kind, Lamina, Laminate, PlyMaterial, Stack};

fn walls(lamina: Lamina, angle: f64) -> Laminate {
    let own = PlyMaterial::new("Wall", Kind::OneDirection, 2.0, lamina);
    Laminate::new(&Stack::of(0, &[angle]), &[own]).unwrap()
}

#[test]
fn an_even_box_is_that_of_the_books() {
    let metal = Lamina::new(70e3, 70e3, 70e3 / 54e3 - 1.0, 27e3);
    let own = walls(metal, 0.0).boxed(100.0, 50.0).unwrap();
    let k = own.stiffness;
    close(k[0][0], 4.2e7, 1e-9);
    // About y, the strain growing over the height of 50.
    close(k[1][1], 2.041_666_666_666_667e10, 1e-9);
    close(k[2][2], 5.833_333_333_333_333e10, 1e-9);
    close(k[3][3], 1.8e10, 1e-9);
    assert!(k[0][3].abs() < 1e-3 && k[0][1].abs() < 1e-3);
    // Below the 5.4e6 of the two webs alone.
    close(own.shear[1], 3.614_75e6, 1e-5);
}

#[test]
fn slanted_plies_couple_pull_and_twist() {
    let ply = Lamina::new(140e3, 10e3, 0.3, 5e3);
    let own = walls(ply, 20.0).boxed(100.0, 50.0).unwrap();
    let k = own.stiffness;
    close(k[0][0], 5.541_200_28e7, 1e-7);
    close(k[1][1], 1.074_121_45e10, 1e-7);
    close(k[2][2], 3.068_918_44e10, 1e-7);
    close(k[3][3], 1.023_130_30e10, 1e-7);
    close(k[0][3].abs(), 5.838_355_44e8, 1e-7);
    // Free to twist it gives way more than twice as far.
    let [pull, twist] = own.free().unwrap();
    close(pull, 2.209_621_28e7, 1e-7);
    close(twist, 4.079_857_02e9, 1e-7);
}

#[test]
fn thick_walls_are_refused() {
    let ply = Lamina::new(140e3, 10e3, 0.3, 5e3);
    assert!(walls(ply, 0.0).boxed(100.0, 15.0).is_err());
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! A core of 200 by 100 by 20 with edges at 30 degrees.

use crate::area::Area;
use crate::error::LayupError;
use crate::rosette::Rosette;
use crate::sample::Laid;
use crate::skin::Skin;
use crate::solid::{solid, Body};
use crate::test_skins::{close, plate, rectangle, skin, v};
use crate::zones::LaidPly;
use glam::DVec3;
use kangal_composite::{Kind, Lamina, Layer, PlyMaterial};
use kangal_kernel::measure::solid_properties;

const DIRECTION: Rosette = Rosette::Direction(DVec3::X);

fn materials() -> [PlyMaterial; 2] {
    let ply = Lamina::new(140e3, 10e3, 0.3, 5e3);
    [
        PlyMaterial::new("Skin", Kind::OneDirection, 0.5, ply),
        PlyMaterial::new("Core", Kind::Core, 20.0, Lamina::even(70.0, 0.3)),
    ]
}

fn with<R>(s: &Skin, plies: &[LaidPly], read: impl FnOnce(&Laid) -> R) -> R {
    read(&Laid {
        skin: s,
        plies,
        materials: &materials(),
        rosette: &DIRECTION,
        cloths: &[],
        thicker_by_shear: false,
        slant: 30.0,
    })
}

fn volume(b: &Body) -> f64 {
    solid_properties(&b.solid).unwrap().volume
}

fn ply(material: usize, area: &Area) -> LaidPly {
    LaidPly {
        layer: Layer::new(material, 0.0),
        area: area.clone(),
    }
}

#[test]
fn a_core_alone_is_a_block_with_slanted_sides() {
    let s = skin(&plate(300.0, 200.0));
    let core = [ply(1, &rectangle(&s, [50.0, 250.0], [50.0, 150.0]))];
    let own = with(&s, &core, solid).unwrap();
    let wanted = 224_153.903;
    close(volume(&own), wanted, 1e-6 * wanted);
}

#[test]
fn it_is_as_high_as_its_edge_is_far() {
    let s = skin(&plate(300.0, 200.0));
    let whole = Area::whole(&s, 0.01).unwrap();
    let core = rectangle(&s, [50.0, 250.0], [50.0, 150.0]);
    let plies = [ply(0, &whole), ply(1, &core), ply(0, &whole)];
    let high = |x: f64| with(&s, &plies, |l| l.sample(v(x, 100.0, 0.0)).unwrap());
    close(high(150.0).thickness(), 21.0, 1e-9);
    close(
        high(60.0).thickness(),
        1.0 + 10.0 * 30f64.to_radians().tan(),
        1e-9,
    );
    // Where next to nothing is left of it, it is one skin.
    assert_eq!(high(51.0).layers.len(), 2);
    // The skins of 0.5 lie on the slant as well: the block begins before the
    // core by as much as the upper one needs.
    let own = with(&s, &plies, solid).unwrap();
    let before = 0.5 * 15f64.to_radians().tan();
    let k = 20.0 / 30f64.to_radians().tan();
    let (a, b) = (200.0 + 2.0 * before, 100.0 + 2.0 * before);
    let block = 20.0 * (a * b - (a + b) * k + 4.0 / 3.0 * k * k);
    let wanted = 60_000.0 + block;
    close(volume(&own), wanted, 1e-6 * wanted);
    // The faces seen from above: the plate, four slants and the top.
    assert_eq!(own.top.len(), 6);
}

#[test]
fn what_cannot_be_made_says_why() {
    let s = skin(&plate(300.0, 200.0));
    let whole = Area::whole(&s, 0.01).unwrap();
    let narrow = [ply(1, &rectangle(&s, [50.0, 250.0], [90.0, 110.0]))];
    assert!(with(&s, &narrow, solid).is_err());
    // A ply that ends on the slant.
    let core = rectangle(&s, [50.0, 250.0], [50.0, 150.0]);
    let half = rectangle(&s, [10.0, 100.0], [10.0, 190.0]);
    let plies = [ply(0, &whole), ply(1, &core), ply(0, &half)];
    assert!(matches!(with(&s, &plies, solid), Err(LayupError::Value(_))));
}

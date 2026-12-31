// SPDX-License-Identifier: AGPL-3.0-or-later
//! Materials of the tests, and how close numbers are.

use crate::{Core, Kind, Lamina, PlyMaterial, Strength};

/// Carbon in epoxy with the values of the course ME 451 (METU), layers of 5 mm
/// as there. The strengths between the layers are examples.
pub fn carbon() -> PlyMaterial {
    let lamina = Lamina::new(181_000.0, 10_300.0, 0.28, 7_170.0)
        .with_heat(0.02e-6, 22.5e-6)
        .with_moisture(0.0, 0.6);
    let mut m = PlyMaterial::new("Carbon", Kind::OneDirection, 5.0, lamina);
    m.density = 1.6e-6;
    m.strength = Some(Strength {
        pull1: 1500.0,
        push1: 1500.0,
        pull2: 40.0,
        push2: 246.0,
        shear12: 68.0,
        between: Some([68.0, 50.0]),
    });
    m
}

pub fn thin_carbon() -> PlyMaterial {
    PlyMaterial {
        thickness: 0.125,
        ..carbon()
    }
}

/// An example of a fabric.
pub fn fabric() -> PlyMaterial {
    let mut m = PlyMaterial::new(
        "Fabric",
        Kind::Fabric,
        0.25,
        Lamina::new(60_000.0, 60_000.0, 0.05, 4_000.0),
    );
    m.strength = Some(Strength {
        pull1: 600.0,
        push1: 500.0,
        pull2: 600.0,
        push2: 500.0,
        shear12: 80.0,
        between: None,
    });
    m
}

/// An example of a foam.
pub fn foam() -> PlyMaterial {
    let mut m = PlyMaterial::new("Foam", Kind::Core, 20.0, Lamina::even(70.0, 0.3));
    m.core = Some(Core {
        e3: 70.0,
        cell: None,
    });
    m.strength = Some(Strength {
        pull1: 1.9,
        push1: 0.9,
        pull2: 1.9,
        push2: 0.9,
        shear12: 0.8,
        between: Some([0.8, 0.8]),
    });
    m
}

#[track_caller]
pub fn close(is: f64, wanted: f64, part: f64) {
    assert!(
        (is - wanted).abs() <= part * wanted.abs().max(1e-300),
        "{is} is not {wanted}"
    );
}

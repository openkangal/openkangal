// SPDX-License-Identifier: AGPL-3.0-or-later
//! A few layers to start with, before the values of the supplier are known.
//!
//! Each names where its values come from and which of them no readable source
//! was found for (docs/design/composites.md, "Sources"). None of them is an
//! allowable for a part that has to hold.

use crate::material::{Core, Kind, Lamina, PlyMaterial, Strength};

fn strength(pull: [f64; 2], push: [f64; 2], shear12: f64, between: [f64; 2]) -> Option<Strength> {
    Some(Strength {
        pull1: pull[0],
        push1: push[0],
        pull2: pull[1],
        push2: push[1],
        shear12,
        between: Some(between),
    })
}

/// Carbon and glass with fibres one way, a carbon fabric, a foam.
pub fn typical() -> Vec<PlyMaterial> {
    vec![carbon(), glass(), fabric(), foam()]
}

fn carbon() -> PlyMaterial {
    let mut m = PlyMaterial::new(
        "Carbon epoxy, one direction (typical)",
        Kind::OneDirection,
        0.125,
        Lamina::new(181e3, 10.3e3, 0.28, 7.17e3).with_heat(0.02e-6, 22.5e-6),
    );
    m.density = 1.6e-6;
    m.strength = strength([1500.0, 40.0], [1500.0, 246.0], 68.0, [68.0, 40.0]);
    m.source = "T300/5208. Moduli and strengths: A. Tabiei, table of composite material \
                properties; Poisson's ratio and expansion: S. Dag, ME 451, METU. To be checked: \
                density, thickness; between the layers the strengths in the layer are taken"
        .into();
    m
}

fn glass() -> PlyMaterial {
    let mut m = PlyMaterial::new(
        "Glass epoxy, one direction (typical)",
        Kind::OneDirection,
        0.125,
        Lamina::new(38.6e3, 8.27e3, 0.26, 4.14e3).with_heat(8.6e-6, 22.1e-6),
    );
    m.density = 1.8e-6;
    m.strength = strength([1062.0, 31.0], [610.0, 118.0], 72.0, [72.0, 31.0]);
    m.source = "Scotchply 1002. Moduli: A. Tafreshi 2018, doi 10.1111/ffe.12835, table 1; \
                strengths: A. Tabiei, table of composite material properties. To be checked: \
                expansion, density, thickness; between the layers the strengths in the layer \
                are taken"
        .into();
    m
}

/// Means of the tests at 24 °C, dry. The report prints the shear modulus as
/// 0.004 TPa only.
fn fabric() -> PlyMaterial {
    let g = 4e3;
    let own = Lamina {
        g23: g,
        ..Lamina::new(56e3, 55e3, 0.042, g)
    };
    let mut m = PlyMaterial::new(
        "Carbon epoxy, plain weave (typical)",
        Kind::Fabric,
        0.218,
        own.with_heat(3e-6, 3e-6),
    );
    m.density = 1.5e-6;
    m.strength = strength([918.0, 775.0], [709.0, 703.0], 133.0, [59.9, 59.9]);
    m.shear_limits = [25.0, 40.0];
    m.source = "Toray T700SC-12K-50C/#2510, means at 24 °C, dry: AGATE-WP3.3-033051-134 (2002), \
                p. 32; shear modulus to one digit. To be checked: shear moduli through the layer \
                (taken as that in it), expansion, shear of the cloth"
        .into();
    m
}

fn foam() -> PlyMaterial {
    let g = 19.0;
    let own = Lamina {
        g23: g,
        ..Lamina::new(70.0, 70.0, 0.3, g)
    };
    let mut m = PlyMaterial::new(
        "Foam core, 52 kg/m³ (typical)",
        Kind::Core,
        10.0,
        own.with_heat(33e-6, 33e-6),
    );
    m.density = 5.2e-8;
    m.strength = strength([1.9, 1.9], [0.9, 0.9], 0.8, [0.8, 0.8]);
    m.core = Some(Core {
        e3: 70.0,
        cell: None,
    });
    m.source = "ROHACELL 51 IG: Evonik, technical information of January 2014; expansion: data \
                sheet of Rohacell 51 at lookpolymers.com. To be checked: Poisson's ratio"
        .into();
    m
}

#[cfg(test)]
mod tests {
    #[test]
    fn typical_layers_are_possible_and_say_where_they_come_from() {
        for m in super::typical() {
            m.check().unwrap();
            assert!(m.density > 0.0 && m.strength.is_some(), "{}", m.name);
            assert!(m.source.contains("To be checked"), "{}", m.name);
            // No layer is stiffer in shear through it than along it.
            assert!(m.lamina.g23 <= m.lamina.g12, "{}", m.name);
        }
    }
}

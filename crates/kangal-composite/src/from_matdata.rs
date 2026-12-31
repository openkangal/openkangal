// SPDX-License-Identifier: AGPL-3.0-or-later
//! The values of a layer from a material of the library, whose first axis is
//! that of the fibres and whose third one goes through the layer.

use crate::error::CompositeError;
use crate::material::{Kind, Lamina, PlyMaterial, Strength};
use crate::matrix::inverse;
use kangal_matdata::{Material, Property};

/// Per kelvin, from the strain between the temperatures 1 K apart.
fn expansion(material: &Material, kelvin: f64) -> [f64; 2] {
    match material.thermal_strain_at(kelvin + 1.0, kelvin) {
        Ok([along, across, _]) => [along, across],
        Err(_) => [0.0; 2],
    }
}

impl Lamina {
    /// At a temperature in kelvin. Expansion that is not given is zero: whether
    /// it is needed is a question of the study.
    pub fn of(material: &Material, kelvin: f64) -> Result<Lamina, CompositeError> {
        let refused = || CompositeError::Elasticity(material.name.clone());
        let d = material.stiffness_at(kelvin).map_err(|_| refused())?;
        let normal = [0, 1, 2].map(|i| [d[i][0], d[i][1], d[i][2]]);
        let soft = inverse(&normal).ok_or_else(refused)?;
        Ok(Lamina {
            e1: 1.0 / soft[0][0],
            e2: 1.0 / soft[1][1],
            nu12: -soft[1][0] / soft[0][0],
            g12: d[5][5],
            g13: d[4][4],
            g23: d[3][3],
            heat: expansion(material, kelvin),
            moisture: [0.0; 2],
            shrink: [0.0; 2],
        })
    }
}

impl Strength {
    /// The strengths of `material` in the plane of the layer; `None` unless
    /// all five are given. Between the layers they count when both planes
    /// through it have one.
    pub fn of(material: &Material, kelvin: f64) -> Option<Strength> {
        let own = material.strength_along_at(kelvin).ok()?;
        let [through2, through1, in_layer] = own.shear;
        Some(Strength {
            pull1: own.pull[0]?,
            push1: own.push[0]?,
            pull2: own.pull[1]?,
            push2: own.push[1]?,
            shear12: in_layer?,
            between: through1.zip(through2).map(|(one, two)| [one, two]),
        })
    }
}

impl PlyMaterial {
    /// A layer of a library material, with its strengths by direction when it
    /// has all that a layer needs.
    pub fn of(
        material: &Material,
        kind: Kind,
        thickness: f64,
        kelvin: f64,
    ) -> Result<PlyMaterial, CompositeError> {
        let lamina = Lamina::of(material, kelvin)?;
        let mut own = PlyMaterial::new(&material.name, kind, thickness, lamina);
        own.density = material.density_at(kelvin).unwrap_or(0.0);
        own.strength = Strength::of(material, kelvin);
        own.source = format!("Material library: {}", material.name);
        let open = material.to_check().contains(&Property::StrengthByDirection);
        own.source += match own.strength {
            None => ". No strengths by direction",
            Some(_) if open => ". To be checked: strengths",
            Some(_) => "",
        };
        own.check()?;
        Ok(own)
    }
}

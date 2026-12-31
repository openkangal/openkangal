// SPDX-License-Identifier: AGPL-3.0-or-later
//! The things a material can tell (docs/design/material-data.md).

use serde::{Deserialize, Serialize};

/// One row per property: variant and label.
macro_rules! properties {
    ($($(#[$doc:meta])* $property:ident $label:literal;)*) => {
        /// One thing a material can tell.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum Property { $($(#[$doc])* $property,)* }

        const COUNT: usize = [$($label,)*].len();

        impl Property {
            pub const ALL: [Property; COUNT] = [$(Property::$property,)*];

            pub fn label(self) -> &'static str {
                match self { $(Property::$property => $label,)* }
            }
        }
    };
}

properties! {
    Density "Density";
    Elasticity "Elasticity";
    Expansion "Thermal expansion";
    YieldStrength "Yield strength";
    TensileStrength "Tensile strength";
    CompressiveStrength "Compressive strength";
    /// Of wood, fibres and prints, along the material axes.
    StrengthByDirection "Strength by direction";
    Conductivity "Thermal conductivity";
    HeatCapacity "Heat capacity";
    SnCurve "S-N curve";
    StressStrain "Stress-strain curve";
    Damping "Damping";
    /// The plastic strain at which it breaks; it holds for one size of element.
    BreakingStrain "Breaking strain";
    /// The share of the hardening that moves the yield surface.
    KinematicShare "Kinematic share of hardening";
    /// How much more metal carries when it is strained fast.
    FastFlow "Strength at speed";
    /// Of rubber: Neo-Hooke, Mooney-Rivlin, Yeoh or Ogden.
    Rubber "Rubber constants";
    /// A Prony series of the shear stress.
    Relaxation "Relaxation";
    /// A law that ordinary values do not tell, with numbers of its own.
    SpecialLaw "Special law";
    /// The plastic strain at break where the stress pulls, shears or presses.
    BreakingByState "Breaking by the state of stress";
    MeanSensitivity "Mean stress sensitivity";
    /// Coffin-Manson.
    StrainLife "Strain life";
    /// Ramberg-Osgood of the settled cycle.
    CyclicCurve "Cyclic stress-strain curve";
    /// Tests, or the master curve made from them.
    CreepRupture "Creep rupture";
    /// Norton, with the time exponent of the first part.
    CreepRate "Creep rate";
    Emissivity "Emissivity";
    MeltingTemperature "Melting temperature";
    /// Taken up between the start and the end of melting.
    LatentHeat "Latent heat of melting";
    ServiceTemperature "Highest service temperature";
    /// Against an electric current.
    Resistivity "Electrical resistivity";
    /// How much more charge plates hold with it than with nothing between.
    Permittivity "Relative permittivity";
    /// What an insulator loses in an alternating field, over what swings.
    LossTangent "Dielectric loss tangent";
    /// The field at which a current breaks through.
    DielectricStrength "Dielectric strength";
    /// The slope of the flux density over that of empty space; of a magnet the
    /// one on which it goes back.
    Permeability "Relative permeability";
    /// The B-H curve of soft iron.
    Magnetization "B-H curve";
    /// The flux density a magnet keeps by itself.
    Remanence "Remanence";
    /// The field against a magnet at which it is lost.
    Coercivity "Coercivity";
    /// The gas constant of one kilogram: the density follows pressure and
    /// temperature.
    GasConstant "Gas constant";
    /// A value or table, or the law of Sutherland.
    Viscosity "Viscosity";
    /// Of a plastic as it is moulded, over shear rate and temperature.
    MeltFlow "Flow of the melt";
    /// Of a plastic, over pressure and temperature.
    MeltVolume "Volume over pressure and temperature";
    FractureToughness "Fracture toughness";
    /// Of a crack under repeated load, after Paris and Walker.
    CrackGrowth "Crack growth";
    Hardness "Hardness";
    Friction "Friction";
    Machinability "Machinability";
    /// The least inside radius of a bend over the thickness of the sheet.
    LeastBend "Least bend radius";
    Processes "Manufacturing processes";
}

impl Property {
    /// Does the property usually change with the temperature of a study, so
    /// that one value for all of them is worth a word?
    pub(crate) fn varies_with_heat(self) -> bool {
        !matches!(
            self,
            Property::CreepRupture
                | Property::CreepRate
                | Property::SpecialLaw
                | Property::BreakingByState
                | Property::MeltingTemperature
                | Property::LatentHeat
                | Property::ServiceTemperature
                | Property::GasConstant
                | Property::MeltFlow
                | Property::MeltVolume
                | Property::Hardness
                | Property::Friction
                | Property::Machinability
                | Property::LeastBend
                | Property::Processes
        )
    }
}

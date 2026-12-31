// SPDX-License-Identifier: AGPL-3.0-or-later
//! The single values of a material one by one, as an editor, a comparison and
//! a file of rows address them (docs/design/material-data.md, "Slots").

use crate::damping::Damping;
use crate::elastic::{Elasticity, Orthotropic};
use crate::expansion::Expansion;
use crate::material::Material;
use crate::property::Property;
use crate::unit::{Dimension, Unit};
use crate::value::{Directional, Quality, Value};
use std::fmt;

/// How a property is given: which of its slots there are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Form {
    /// Given or not by itself, whatever the others are.
    Part,
    /// One value, or Young's modulus and Poisson's ratio: the same in every
    /// direction.
    Same,
    /// Values along the three material axes.
    Axes,
    Ratio,
    LossFactor,
    Rayleigh,
}

/// One row per slot: variant, text in files, label, property, form, place
/// among the values of the property, usual unit.
macro_rules! slots {
    ($($slot:ident $code:literal $label:literal $property:ident $form:ident $at:literal $unit:ident;)*) => {
        /// A place for one value.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Slot { $($slot,)* }

        impl Slot {
            pub const ALL: &'static [Slot] = &[$(Slot::$slot,)*];

            /// Its name in files.
            pub fn code(self) -> &'static str {
                match self { $(Slot::$slot => $code,)* }
            }

            pub fn label(self) -> &'static str {
                match self { $(Slot::$slot => $label,)* }
            }

            pub fn property(self) -> Property {
                match self { $(Slot::$slot => Property::$property,)* }
            }

            fn place(self) -> (Form, usize) {
                match self { $(Slot::$slot => (Form::$form, $at),)* }
            }

            /// The unit it is shown in when nothing is given.
            pub fn usual_unit(self) -> Unit {
                match self { $(Slot::$slot => Unit::$unit,)* }
            }
        }
    };
}

slots! {
    Density "density" "Density" Density Part 0 KgPerM3;
    Young "young" "Young's modulus" Elasticity Same 0 MPa;
    Poisson "poisson" "Poisson's ratio" Elasticity Same 1 One;
    YoungX "young_x" "Young's modulus, x" Elasticity Axes 0 MPa;
    YoungY "young_y" "Young's modulus, y" Elasticity Axes 1 MPa;
    YoungZ "young_z" "Young's modulus, z" Elasticity Axes 2 MPa;
    PoissonYz "poisson_yz" "Poisson's ratio, yz" Elasticity Axes 3 One;
    PoissonXz "poisson_xz" "Poisson's ratio, xz" Elasticity Axes 4 One;
    PoissonXy "poisson_xy" "Poisson's ratio, xy" Elasticity Axes 5 One;
    ShearYz "shear_yz" "Shear modulus, yz" Elasticity Axes 6 MPa;
    ShearXz "shear_xz" "Shear modulus, xz" Elasticity Axes 7 MPa;
    ShearXy "shear_xy" "Shear modulus, xy" Elasticity Axes 8 MPa;
    Yield "yield" "Yield strength" YieldStrength Part 0 MPa;
    Tensile "tensile" "Tensile strength" TensileStrength Part 0 MPa;
    Compressive "compressive" "Compressive strength" CompressiveStrength Part 0 MPa;
    TensileX "tensile_x" "Tensile strength, x" StrengthByDirection Part 0 MPa;
    TensileY "tensile_y" "Tensile strength, y" StrengthByDirection Part 1 MPa;
    TensileZ "tensile_z" "Tensile strength, z" StrengthByDirection Part 2 MPa;
    CompressiveX "compressive_x" "Compressive strength, x" StrengthByDirection Part 3 MPa;
    CompressiveY "compressive_y" "Compressive strength, y" StrengthByDirection Part 4 MPa;
    CompressiveZ "compressive_z" "Compressive strength, z" StrengthByDirection Part 5 MPa;
    ShearStrengthYz "shear_strength_yz" "Shear strength, yz" StrengthByDirection Part 6 MPa;
    ShearStrengthXz "shear_strength_xz" "Shear strength, xz" StrengthByDirection Part 7 MPa;
    ShearStrengthXy "shear_strength_xy" "Shear strength, xy" StrengthByDirection Part 8 MPa;
    Expansion "expansion" "Thermal expansion" Expansion Same 0 MicroPerK;
    ExpansionX "expansion_x" "Thermal expansion, x" Expansion Axes 0 MicroPerK;
    ExpansionY "expansion_y" "Thermal expansion, y" Expansion Axes 1 MicroPerK;
    ExpansionZ "expansion_z" "Thermal expansion, z" Expansion Axes 2 MicroPerK;
    Conductivity "conductivity" "Thermal conductivity" Conductivity Same 0 WPerMK;
    ConductivityX "conductivity_x" "Thermal conductivity, x" Conductivity Axes 0 WPerMK;
    ConductivityY "conductivity_y" "Thermal conductivity, y" Conductivity Axes 1 WPerMK;
    ConductivityZ "conductivity_z" "Thermal conductivity, z" Conductivity Axes 2 WPerMK;
    HeatCapacity "heat_capacity" "Heat capacity" HeatCapacity Part 0 JPerKgK;
    DampingRatio "damping_ratio" "Damping ratio" Damping Ratio 0 One;
    LossFactor "loss_factor" "Loss factor" Damping LossFactor 0 One;
    DampingMass "damping_mass" "Damping by mass" Damping Rayleigh 0 PerSecond;
    DampingStiffness "damping_stiffness" "Damping by stiffness" Damping Rayleigh 1 Second;
    BreakingStrain "breaking_strain" "Breaking strain (plastic, true)" BreakingStrain Part 0 Percent;
    KinematicShare "kinematic_share" "Kinematic share of hardening" KinematicShare Part 0 One;
    FastReference "fast_reference" "Strength at speed, power law: speed that doubles it" FastFlow Part 0 PerSecond;
    FastExponent "fast_exponent" "Strength at speed, power law: exponent" FastFlow Part 1 One;
    FastFactor "fast_factor" "Strength at speed, logarithm: factor" FastFlow Part 2 One;
    FastFrom "fast_from" "Strength at speed, logarithm: speed of the test" FastFlow Part 3 PerSecond;
    RubberC10 "rubber_c10" "Rubber, C10" Rubber Part 0 MPa;
    RubberC01 "rubber_c01" "Rubber, C01" Rubber Part 1 MPa;
    RubberBulk "rubber_bulk" "Rubber, bulk modulus" Rubber Part 2 MPa;
    RubberC20 "rubber_c20" "Rubber, C20" Rubber Part 3 MPa;
    RubberC30 "rubber_c30" "Rubber, C30" Rubber Part 4 MPa;
    RubberM1 "rubber_m1" "Rubber, Ogden m1" Rubber Part 5 MPa;
    RubberA1 "rubber_a1" "Rubber, Ogden a1" Rubber Part 6 One;
    RubberM2 "rubber_m2" "Rubber, Ogden m2" Rubber Part 7 MPa;
    RubberA2 "rubber_a2" "Rubber, Ogden a2" Rubber Part 8 One;
    RubberM3 "rubber_m3" "Rubber, Ogden m3" Rubber Part 9 MPa;
    RubberA3 "rubber_a3" "Rubber, Ogden a3" Rubber Part 10 One;
    RubberSoftRatio "rubber_soft_ratio" "Rubber, softens on the first pull: r" Rubber Part 11 One;
    RubberSoftEnergy "rubber_soft_energy" "Rubber, softens over the energy" Rubber Part 12 MPa;
    RubberSoftShare "rubber_soft_share" "Rubber, softens over a share of the largest energy" Rubber Part 13 One;
    CordStiffness "cord_stiffness" "Cords, stiffness k1" Rubber Part 14 MPa;
    CordGrowth "cord_growth" "Cords, growth k2" Rubber Part 15 One;
    CordX "cord_x" "Cords, direction x" Rubber Part 16 One;
    CordY "cord_y" "Cords, direction y" Rubber Part 17 One;
    CordZ "cord_z" "Cords, direction z" Rubber Part 18 One;
    RelaxShare1 "relax_share1" "Relaxation, share 1" Relaxation Part 0 One;
    RelaxTime1 "relax_time1" "Relaxation, time 1" Relaxation Part 1 Second;
    RelaxShare2 "relax_share2" "Relaxation, share 2" Relaxation Part 2 One;
    RelaxTime2 "relax_time2" "Relaxation, time 2" Relaxation Part 3 Second;
    RelaxShare3 "relax_share3" "Relaxation, share 3" Relaxation Part 4 One;
    RelaxTime3 "relax_time3" "Relaxation, time 3" Relaxation Part 5 Second;
    RelaxShare4 "relax_share4" "Relaxation, share 4" Relaxation Part 6 One;
    RelaxTime4 "relax_time4" "Relaxation, time 4" Relaxation Part 7 Second;
    RelaxShare5 "relax_share5" "Relaxation, share 5" Relaxation Part 8 One;
    RelaxTime5 "relax_time5" "Relaxation, time 5" Relaxation Part 9 Second;
    RelaxShare6 "relax_share6" "Relaxation, share 6" Relaxation Part 10 One;
    RelaxTime6 "relax_time6" "Relaxation, time 6" Relaxation Part 11 Second;
    RelaxShift1 "relax_shift1" "Relaxation over temperature, C1" Relaxation Part 12 One;
    RelaxShift2 "relax_shift2" "Relaxation over temperature, C2" Relaxation Part 13 Kelvin;
    RelaxShiftFrom "relax_shift_from" "Relaxation, temperature of its times" Relaxation Part 14 DegreeC;
    RelaxShiftEnergy "relax_shift_energy" "Relaxation over temperature, activation energy" Relaxation Part 15 KJPerMol;
    MeanSensitivity "mean_sensitivity" "Mean stress sensitivity" MeanSensitivity Part 0 One;
    FatigueStrength "fatigue_strength" "Fatigue strength coefficient" StrainLife Part 0 MPa;
    FatigueStrengthExponent "fatigue_strength_exponent" "Fatigue strength exponent" StrainLife Part 1 One;
    FatigueDuctility "fatigue_ductility" "Fatigue ductility coefficient" StrainLife Part 2 One;
    FatigueDuctilityExponent "fatigue_ductility_exponent" "Fatigue ductility exponent" StrainLife Part 3 One;
    CyclicStrength "cyclic_strength" "Cyclic strength coefficient" CyclicCurve Part 0 MPa;
    CyclicExponent "cyclic_exponent" "Cyclic hardening exponent" CyclicCurve Part 1 One;
    CreepFactor "creep_factor" "Creep rate, ln A (MPa, h)" CreepRate Part 0 One;
    CreepStressExponent "creep_stress_exponent" "Creep rate, stress exponent" CreepRate Part 1 One;
    CreepActivation "creep_activation" "Creep rate, activation energy" CreepRate Part 2 KJPerMol;
    CreepTimeExponent "creep_time_exponent" "Creep rate, time exponent" CreepRate Part 3 One;
    Emissivity "emissivity" "Emissivity" Emissivity Part 0 One;
    MeltingTemperature "melting_temperature" "Melting temperature" MeltingTemperature Part 0 DegreeC;
    MeltingEnd "melting_end" "Melting temperature, end" MeltingTemperature Part 1 DegreeC;
    LatentHeat "latent_heat" "Latent heat of melting" LatentHeat Part 0 JPerKg;
    ServiceTemperature "service_temperature" "Highest service temperature" ServiceTemperature Part 0 DegreeC;
    Resistivity "resistivity" "Electrical resistivity" Resistivity Part 0 OhmMm2PerM;
    Permittivity "relative_permittivity" "Relative permittivity" Permittivity Part 0 One;
    LossTangent "dielectric_loss_tangent" "Dielectric loss tangent" LossTangent Part 0 One;
    DielectricStrength "dielectric_strength" "Dielectric strength" DielectricStrength Part 0 KVPerMm;
    Permeability "relative_permeability" "Relative permeability" Permeability Part 0 One;
    Remanence "remanence" "Remanence" Remanence Part 0 Tesla;
    Coercivity "coercivity" "Coercivity of the polarization" Coercivity Part 0 KAPerM;
    GasConstant "gas_constant" "Gas constant" GasConstant Part 0 JPerKgK;
    Viscosity "viscosity" "Viscosity" Viscosity Part 0 PaS;
    SutherlandViscosity "sutherland_viscosity" "Sutherland, viscosity" Viscosity Part 1 PaS;
    SutherlandReference "sutherland_reference" "Sutherland, reference temperature" Viscosity Part 2 Kelvin;
    SutherlandConstant "sutherland_constant" "Sutherland, constant" Viscosity Part 3 Kelvin;
    MeltExponent "melt_exponent" "Melt, exponent n" MeltFlow Part 0 One;
    MeltLimit "melt_limit" "Melt, stress at which it thins" MeltFlow Part 1 Pa;
    MeltViscosity "melt_viscosity" "Melt, viscosity at rest, D1" MeltFlow Part 2 PaS;
    MeltReference "melt_reference" "Melt, reference temperature, D2" MeltFlow Part 3 Kelvin;
    MeltByPressure "melt_by_pressure" "Melt, reference over pressure, D3" MeltFlow Part 4 KPerMPa;
    MeltFall "melt_fall" "Melt, A1" MeltFlow Part 5 One;
    MeltSpan "melt_span" "Melt, A2" MeltFlow Part 6 Kelvin;
    MeltFreezes "melt_freezes" "Melt, stops flowing at" MeltFlow Part 7 DegreeC;
    MeltConductivity "melt_conductivity" "Melt, thermal conductivity" MeltFlow Part 8 WPerMK;
    MeltCapacity "melt_capacity" "Melt, heat capacity by volume" MeltFlow Part 9 JPerCm3K;
    TaitMelt1 "tait_b1m" "Tait, b1m" MeltVolume Part 0 Cm3PerG;
    TaitMelt2 "tait_b2m" "Tait, b2m" MeltVolume Part 1 Cm3PerGK;
    TaitMelt3 "tait_b3m" "Tait, b3m" MeltVolume Part 2 MPa;
    TaitMelt4 "tait_b4m" "Tait, b4m" MeltVolume Part 3 PerK;
    TaitSolid1 "tait_b1s" "Tait, b1s" MeltVolume Part 4 Cm3PerG;
    TaitSolid2 "tait_b2s" "Tait, b2s" MeltVolume Part 5 Cm3PerGK;
    TaitSolid3 "tait_b3s" "Tait, b3s" MeltVolume Part 6 MPa;
    TaitSolid4 "tait_b4s" "Tait, b4s" MeltVolume Part 7 PerK;
    Tait5 "tait_b5" "Tait, b5" MeltVolume Part 8 Kelvin;
    Tait6 "tait_b6" "Tait, b6" MeltVolume Part 9 KPerMPa;
    Tait7 "tait_b7" "Tait, b7" MeltVolume Part 10 Cm3PerG;
    Tait8 "tait_b8" "Tait, b8" MeltVolume Part 11 PerK;
    Tait9 "tait_b9" "Tait, b9" MeltVolume Part 12 PerMPa;
    FractureToughness "fracture_toughness" "Fracture toughness" FractureToughness Part 0 MPaSqrtM;
    CrackGrowthFactor "crack_growth_factor" "Crack growth, C (m, MPa.m^0.5)" CrackGrowth Part 0 One;
    CrackGrowthExponent "crack_growth_exponent" "Crack growth, exponent" CrackGrowth Part 1 One;
    CrackRatioWeight "crack_ratio_weight" "Crack growth, weight of the load ratio" CrackGrowth Part 2 One;
    CrackThreshold "crack_threshold" "Crack growth, threshold" CrackGrowth Part 3 MPaSqrtM;
    CrackLeastThreshold "crack_least_threshold" "Crack growth, threshold at load ratios from 0.5" CrackGrowth Part 4 MPaSqrtM;
    HardnessBrinell "hardness_brinell" "Hardness, Brinell" Hardness Part 0 One;
    HardnessVickers "hardness_vickers" "Hardness, Vickers" Hardness Part 1 One;
    HardnessRockwellC "hardness_rockwell_c" "Hardness, Rockwell C" Hardness Part 2 One;
    HardnessShoreD "hardness_shore_d" "Hardness, Shore D" Hardness Part 3 One;
    Machinability "machinability" "Machinability" Machinability Part 0 Percent;
    LeastBend "least_bend" "Least bend radius over the thickness, 90\u{b0}" LeastBend Part 0 One;
}

/// Why a slot does not take a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotError {
    WrongUnit,
    /// Poisson's ratio says nothing without Young's modulus.
    NeedsYoung,
    /// Of values that belong together one cannot go alone.
    BelongsTogether,
}

impl fmt::Display for SlotError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            SlotError::WrongUnit => "the unit does not fit the value",
            SlotError::NeedsYoung => "Young's modulus is needed first",
            SlotError::BelongsTogether => "the value belongs to others and cannot go alone",
        })
    }
}

/// Poisson's ratio taken with a Young's modulus that came alone.
fn assumed_poisson() -> Value {
    Value::constant(0.3, Unit::One).sourced(Quality::Example, "Assumed, to be checked")
}

impl Slot {
    pub fn dimension(self) -> Dimension {
        self.usual_unit().dimension()
    }

    /// Reads the name a file or a user gives it: its code or its label.
    pub fn parse(text: &str) -> Option<Slot> {
        let text = text.trim().to_lowercase();
        let named = |s: &&Slot| s.code() == text || s.label().to_lowercase() == text;
        Slot::ALL.iter().find(named).copied()
    }
}

impl Material {
    fn form(&self, property: Property) -> Option<Form> {
        if property == Property::Damping {
            return self.damping.as_ref().map(|d| match d {
                Damping::Ratio(_) => Form::Ratio,
                Damping::LossFactor(_) => Form::LossFactor,
                Damping::Rayleigh { .. } => Form::Rayleigh,
            });
        }
        self.has(property)
            .then(|| match self.is_directional(property) {
                true => Form::Axes,
                false => Form::Same,
            })
    }

    /// The slots an editor shows for this material: of a property given along
    /// the axes those of the axes, else the one for every direction.
    pub fn slots(&self) -> Vec<Slot> {
        let shown = |s: &&Slot| match s.place().0 {
            Form::Same => self.form(s.property()) != Some(Form::Axes),
            Form::Axes => self.form(s.property()) == Some(Form::Axes),
            Form::Part | Form::Ratio | Form::LossFactor | Form::Rayleigh => true,
        };
        Slot::ALL.iter().filter(shown).copied().collect()
    }

    pub fn slot(&self, slot: Slot) -> Option<&Value> {
        let (form, at) = slot.place();
        if form == Form::Part {
            return self.parts(slot.property()).get(at)?.as_ref();
        }
        if self.form(slot.property()) != Some(form) {
            return None;
        }
        self.values(slot.property()).get(at).copied()
    }

    /// Gives `slot` a value, or takes it away. A value for a direction makes
    /// the property one along the axes, the others as they were.
    pub fn set_slot(&mut self, slot: Slot, value: Option<Value>) -> Result<(), SlotError> {
        let (form, at) = slot.place();
        let property = slot.property();
        if value
            .as_ref()
            .is_some_and(|v| v.unit.dimension() != slot.dimension())
        {
            return Err(SlotError::WrongUnit);
        }
        if form == Form::Part {
            if let Some(part) = self.parts_mut(property).into_iter().nth(at) {
                *part = value;
            }
            return Ok(());
        }
        let Some(value) = value else {
            return self.clear_slot(slot);
        };
        if self.form(property) != Some(form) {
            self.make_form(slot, &value)?;
        }
        if let Some(v) = self.values_mut(property).into_iter().nth(at) {
            *v = value;
        }
        Ok(())
    }

    fn clear_slot(&mut self, slot: Slot) -> Result<(), SlotError> {
        if self.slot(slot).is_none() {
            return Ok(());
        }
        // Young's modulus takes Poisson's ratio with it; an axis or one part
        // of a pair alone leaves nothing that means something.
        if slot.place().1 > 0 {
            return Err(SlotError::BelongsTogether);
        }
        self.clear(slot.property());
        Ok(())
    }

    /// Brings the property of `slot` into the form that has it; `value` fills
    /// what is not known yet.
    fn make_form(&mut self, slot: Slot, value: &Value) -> Result<(), SlotError> {
        let value = value.clone();
        match slot.property() {
            Property::Elasticity => {
                if !self.has(Property::Elasticity) {
                    if slot.dimension() != Dimension::Stress {
                        return Err(SlotError::NeedsYoung);
                    }
                    self.elasticity = Some(Elasticity::Isotropic {
                        young: value,
                        poisson: assumed_poisson(),
                    });
                }
                self.set_directional(Property::Elasticity, slot.place().0 == Form::Axes);
            }
            Property::Expansion => {
                self.expansion
                    .get_or_insert_with(|| Expansion::from_room(value));
                self.set_directional(Property::Expansion, slot.place().0 == Form::Axes);
            }
            Property::Conductivity => {
                self.conductivity.get_or_insert(Directional::Same(value));
                self.set_directional(Property::Conductivity, slot.place().0 == Form::Axes);
            }
            Property::Damping => {
                self.damping = Some(match slot.place().0 {
                    Form::LossFactor => Damping::LossFactor(value),
                    Form::Rayleigh => Damping::Rayleigh {
                        mass: Value::constant(0.0, Unit::PerSecond),
                        stiffness: Value::constant(0.0, Unit::Second),
                    },
                    _ => Damping::Ratio(value),
                });
            }
            _ => {}
        }
        Ok(())
    }

    /// Gives `property` along the axes, starting from the same value for
    /// each, or for every direction, from the value along x.
    pub fn set_directional(&mut self, property: Property, axes: bool) {
        if self.is_directional(property) == axes {
            return;
        }
        match property {
            Property::Elasticity => {
                self.elasticity = self.elasticity.take().map(|e| match axes {
                    true => orthotropic(e),
                    false => isotropic(e),
                });
            }
            Property::Expansion => {
                if let Some(e) = &mut self.expansion {
                    e.alpha = turned(&e.alpha, axes);
                }
            }
            Property::Conductivity => {
                self.conductivity = self.conductivity.take().map(|c| turned(&c, axes));
            }
            _ => {}
        }
    }
}

fn turned(v: &Directional, axes: bool) -> Directional {
    let first = v.values()[0].clone();
    match axes {
        true => Directional::Axes(Box::new([first.clone(), first.clone(), first])),
        false => Directional::Same(first),
    }
}

/// The shear moduli are those of the isotropic material at room temperature.
fn orthotropic(e: Elasticity) -> Elasticity {
    let shear = e.isotropic_at(crate::ROOM_TEMPERATURE).ok();
    let Elasticity::Isotropic { young, poisson } = e else {
        return e;
    };
    let shear = shear.map_or(0.0, |(e, nu)| e / (2.0 * (1.0 + nu)));
    let shear = Value::constant(shear, Unit::MPa).sourced(young.quality, &young.source);
    Elasticity::Orthotropic(Box::new(Orthotropic {
        young: [young.clone(), young.clone(), young],
        poisson: [poisson.clone(), poisson.clone(), poisson],
        shear: [shear.clone(), shear.clone(), shear],
    }))
}

fn isotropic(e: Elasticity) -> Elasticity {
    match e {
        Elasticity::Orthotropic(o) => {
            let ([young, ..], [.., poisson]) = (o.young, o.poisson);
            Elasticity::Isotropic { young, poisson }
        }
        same => same,
    }
}

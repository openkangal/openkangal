// SPDX-License-Identifier: AGPL-3.0-or-later
//! The laws of a material as plain numbers at a temperature: strain life,
//! cyclic curve, creep rate, rubber, shares (docs/design/material-data.md,
//! "Laws").

use crate::error::{DataError, PropertyError};
use crate::evaluate::given;
use crate::material::{Family, Material};
use crate::property::Property;
use crate::slot::Slot;
use crate::unit::Dimension;
use crate::value::Value;

/// J/(mol K).
const GAS: f64 = 8.314_462_618;

type Result<T> = std::result::Result<T, PropertyError>;

/// Coffin-Manson: `strength / E (2N)^strength_exponent +
/// ductility (2N)^ductility_exponent`, a strain amplitude over N cycles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StrainLifeAt {
    /// MPa.
    pub strength: f64,
    /// Below zero.
    pub strength_exponent: f64,
    pub ductility: f64,
    /// Below zero.
    pub ductility_exponent: f64,
}

/// `strain = s / E + (s / strength)^(1 / exponent)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CyclicCurveAt {
    /// MPa.
    pub strength: f64,
    pub exponent: f64,
    /// Not given, but derived from the strain life.
    pub derived: bool,
}

/// `strain = exp(log_factor) s^n exp(-Q / (R T)) t^p`, s in MPa, t in hours.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CreepRateAt {
    pub log_factor: f64,
    /// n.
    pub stress_exponent: f64,
    /// Q in J/mol.
    pub activation: f64,
    /// p.
    pub time_exponent: f64,
}

/// Rubber constants in MPa; those that are not given are 0.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RubberAt {
    pub c10: f64,
    pub c01: f64,
    pub c20: f64,
    pub c30: f64,
    /// `[m, a]` of each pair after Ogden: `m / a (l1^a + l2^a + l3^a - 3)`.
    pub ogden: Vec<[f64; 2]>,
    /// `None`: the material keeps its volume.
    pub bulk: Option<f64>,
    /// Softens on the first pull: r, k in MPa and b, so that the stress is
    /// `1 - erf((Wm - W) / (k + b Wm)) / r` of its own where the energy W is
    /// below its largest value Wm.
    pub softens: Option<[f64; 3]>,
    pub cords: Option<CordsAt>,
}

/// Cords in rubber: `stiffness / (2 growth) (exp(growth (I - 1)^2) - 1)` while
/// the square I of the stretch along them is above 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CordsAt {
    /// MPa.
    pub stiffness: f64,
    pub growth: f64,
    /// Of the length 1, on the axes of the part.
    pub along: [f64; 3],
}

impl RubberAt {
    /// The shear modulus without strain.
    pub fn shear(&self) -> f64 {
        2.0 * (self.c10 + self.c01) + 0.5 * self.ogden.iter().map(|[m, a]| m * a).sum::<f64>()
    }
}

/// How many times its slow yield stress a metal carries at a speed of the
/// plastic strain, 1/s.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FastFlowAt {
    /// `1 + (speed / reference)^(1 / exponent)`.
    Power { reference: f64, exponent: f64 },
    /// `1 + factor ln(speed / from)`, and 1 below `from`.
    Log { factor: f64, from: f64 },
}

/// How the stress dies away.
#[derive(Clone, Debug, PartialEq)]
pub struct RelaxationAt {
    /// `[share of the stress at once, time in s]`.
    pub branches: Vec<[f64; 2]>,
}

impl RelaxationAt {
    /// How stiff it is while it swings with `omega`, rad/s, over its stiffness
    /// at once: what gives the energy back, and what loses it.
    pub fn swinging(&self, omega: f64) -> [f64; 2] {
        let mut out = [1.0, 0.0];
        for [share, time] in &self.branches {
            let x = omega * time;
            out[0] -= share / (1.0 + x * x);
            out[1] += share * x / (1.0 + x * x);
        }
        out
    }
}

/// The pairs of `m` and `a` after Ogden.
const OGDEN: [[Slot; 2]; 3] = [
    [Slot::RubberM1, Slot::RubberA1],
    [Slot::RubberM2, Slot::RubberA2],
    [Slot::RubberM3, Slot::RubberA3],
];
/// The shares and times of a relaxation.
const RELAXATION: [[Slot; 2]; 6] = [
    [Slot::RelaxShare1, Slot::RelaxTime1],
    [Slot::RelaxShare2, Slot::RelaxTime2],
    [Slot::RelaxShare3, Slot::RelaxTime3],
    [Slot::RelaxShare4, Slot::RelaxTime4],
    [Slot::RelaxShare5, Slot::RelaxTime5],
    [Slot::RelaxShare6, Slot::RelaxTime6],
];

impl Material {
    /// The value of `slot` for a property that needs it: what is missing is
    /// named when others of the property are there.
    pub(crate) fn part(&self, slot: Slot) -> std::result::Result<&Value, DataError> {
        self.slot(slot).ok_or(match self.has(slot.property()) {
            true => DataError::PartMissing(slot.label()),
            false => DataError::NotGiven,
        })
    }

    pub(crate) fn positive_part(&self, slot: Slot, t: f64) -> Result<f64> {
        self.part(slot)
            .and_then(|v| v.positive_at(t, slot.dimension()))
            .map_err(|e| e.of(slot.property()))
    }

    /// An exponent below zero.
    fn falling_part(&self, slot: Slot, t: f64) -> Result<f64> {
        let v = self.part(slot).and_then(|v| v.at(t, Dimension::Ratio));
        let v = v.and_then(|v| match v < 0.0 {
            true => Ok(v),
            false => Err(DataError::NotFalling(v)),
        });
        v.map_err(|e| e.of(slot.property()))
    }

    /// A number above zero up to 1.
    pub(crate) fn share_part(&self, slot: Slot, t: f64) -> Result<f64> {
        let v = self.positive_part(slot, t)?;
        match v <= 1.0 {
            true => Ok(v),
            false => Err(DataError::AboveOne(v).of(slot.property())),
        }
    }

    pub fn strain_life_at(&self, t: f64) -> Result<StrainLifeAt> {
        Ok(StrainLifeAt {
            strength: self.positive_part(Slot::FatigueStrength, t)?,
            strength_exponent: self.falling_part(Slot::FatigueStrengthExponent, t)?,
            ductility: self.positive_part(Slot::FatigueDuctility, t)?,
            ductility_exponent: self.falling_part(Slot::FatigueDuctilityExponent, t)?,
        })
    }

    /// The cyclic curve given, else the one the strain life implies: the
    /// elastic and the plastic part of both agree when
    /// `n' = b / c` and `K' = strength / ductility^n'`.
    pub fn cyclic_curve_at(&self, t: f64) -> Result<CyclicCurveAt> {
        if self.has(Property::CyclicCurve) {
            return Ok(CyclicCurveAt {
                strength: self.positive_part(Slot::CyclicStrength, t)?,
                exponent: self.share_part(Slot::CyclicExponent, t)?,
                derived: false,
            });
        }
        let life = self.strain_life_at(t).map_err(|e| match e.error {
            DataError::NotGiven => e.error.of(Property::CyclicCurve),
            _ => e,
        })?;
        let exponent = life.strength_exponent / life.ductility_exponent;
        if exponent > 1.0 {
            return Err(DataError::AboveOne(exponent).of(Property::CyclicCurve));
        }
        Ok(CyclicCurveAt {
            strength: life.strength / life.ductility.powf(exponent),
            exponent,
            derived: true,
        })
    }

    /// The creep law; `t` only matters where its constants are tables.
    pub fn creep_rate_at(&self, t: f64) -> Result<CreepRateAt> {
        let factor = self
            .part(Slot::CreepFactor)
            .and_then(|v| v.at(t, Dimension::Ratio))
            .map_err(|e| e.of(Property::CreepRate))?;
        Ok(CreepRateAt {
            log_factor: factor,
            stress_exponent: self.positive_part(Slot::CreepStressExponent, t)?,
            // From the mJ of the interfaces.
            activation: self.positive_part(Slot::CreepActivation, t)? * 1e-3,
            time_exponent: match self.slot(Slot::CreepTimeExponent) {
                Some(_) => self.share_part(Slot::CreepTimeExponent, t)?,
                None => 1.0,
            },
        })
    }

    pub fn rubber_at(&self, t: f64) -> Result<RubberAt> {
        let number = |slot: Slot| match self.slot(slot) {
            Some(v) => v
                .at(t, slot.dimension())
                .map_err(|e| e.of(Property::Rubber)),
            None => Ok(0.0),
        };
        // One half of a pair names the other.
        let pairs = OGDEN
            .into_iter()
            .filter(|pair| pair.iter().any(|s| self.slot(*s).is_some()));
        let ogden = pairs
            .map(|[m, a]| {
                let of = |slot: Slot| {
                    self.part(slot)
                        .and_then(|v| v.at(t, slot.dimension()))
                        .map_err(|e| e.of(Property::Rubber))
                };
                match of(a)? {
                    0.0 => Err(DataError::NotPositive(0.0).of(Property::Rubber)),
                    exponent => Ok([of(m)?, exponent]),
                }
            })
            .collect::<Result<Vec<_>>>()?;
        if ogden.is_empty() {
            self.part(Slot::RubberC10)
                .map_err(|e| e.of(Property::Rubber))?;
        }
        let out = RubberAt {
            c10: number(Slot::RubberC10)?,
            c01: number(Slot::RubberC01)?,
            c20: number(Slot::RubberC20)?,
            c30: number(Slot::RubberC30)?,
            ogden,
            bulk: match self.rubber.bulk {
                Some(_) => Some(self.positive_part(Slot::RubberBulk, t)?),
                None => None,
            },
            softens: self.softening_at(t)?,
            cords: self.cords_at(t)?,
        };
        // A single constant may be below zero, the whole may not.
        let shear = out.shear();
        match shear > 0.0 {
            true => Ok(out),
            false => Err(DataError::NotPositive(shear).of(Property::Rubber)),
        }
    }

    fn softening_at(&self, t: f64) -> Result<Option<[f64; 3]>> {
        let own = &self.rubber;
        if [&own.soft_ratio, &own.soft_energy, &own.soft_share]
            .iter()
            .all(|v| v.is_none())
        {
            return Ok(None);
        }
        let ratio = self.positive_part(Slot::RubberSoftRatio, t)?;
        if ratio <= 1.0 {
            // It would push where it was pulled.
            return Err(DataError::BadArgument(ratio).of(Property::Rubber));
        }
        let share = self.not_below_zero(Slot::RubberSoftShare, t)?;
        let energy = self.positive_part(Slot::RubberSoftEnergy, t)?;
        Ok(Some([ratio, energy, share]))
    }

    fn cords_at(&self, t: f64) -> Result<Option<CordsAt>> {
        let own = &self.rubber;
        let direction = [&own.cord_x, &own.cord_y, &own.cord_z];
        let others = [&own.cord_stiffness, &own.cord_growth];
        if direction.iter().chain(&others).all(|v| v.is_none()) {
            return Ok(None);
        }
        let stiffness = self.positive_part(Slot::CordStiffness, t)?;
        let growth = self.not_below_zero(Slot::CordGrowth, t)?;
        let of = |slot: Slot| match self.slot(slot) {
            Some(v) => (v.at(t, Dimension::Ratio)).map_err(|e| e.of(Property::Rubber)),
            None => Ok(0.0),
        };
        let a = [of(Slot::CordX)?, of(Slot::CordY)?, of(Slot::CordZ)?];
        let length = a.iter().map(|v| v * v).sum::<f64>().sqrt();
        if !(length > 0.0) {
            return Err(DataError::PartMissing(Slot::CordX.label()).of(Property::Rubber));
        }
        Ok(Some(CordsAt {
            stiffness,
            growth,
            along: a.map(|v| v / length),
        }))
    }

    /// 0 when it is not given.
    fn not_below_zero(&self, slot: Slot, t: f64) -> Result<f64> {
        let Some(v) = self.slot(slot) else {
            return Ok(0.0);
        };
        let v = v.at(t, slot.dimension()).and_then(|v| match v >= 0.0 {
            true => Ok(v),
            false => Err(DataError::Negative(v)),
        });
        v.map_err(|e| e.of(slot.property()))
    }

    /// How many times as long everything takes at `t` as at the temperature
    /// its times are given for.
    fn slower_at(&self, t: f64) -> Result<f64> {
        const WLF: [Slot; 2] = [Slot::RelaxShift1, Slot::RelaxShift2];
        let wlf = WLF.iter().any(|s| self.slot(*s).is_some());
        let energy = self.slot(Slot::RelaxShiftEnergy).is_some();
        if !wlf && !energy {
            return Ok(1.0);
        }
        let from = self.positive_part(Slot::RelaxShiftFrom, t)?;
        if energy && (t < from || !wlf) {
            // From the mJ of the interfaces.
            let energy = self.positive_part(Slot::RelaxShiftEnergy, t)? * 1e-3;
            return Ok((energy / GAS * (1.0 / t - 1.0 / from)).exp());
        }
        if t < from {
            // The formula runs away below the temperature it is made for.
            return Err(DataError::OutsideTable {
                at: t,
                min: from,
                max: f64::INFINITY,
            }
            .of(Property::Relaxation));
        }
        let c1 = self.positive_part(Slot::RelaxShift1, t)?;
        let c2 = self.positive_part(Slot::RelaxShift2, t)?;
        Ok(10f64.powf(-c1 * (t - from) / (c2 + t - from)))
    }

    /// How the stress dies away at `t`.
    pub fn relaxation_at(&self, t: f64) -> Result<RelaxationAt> {
        let given = RELAXATION
            .into_iter()
            .filter(|pair| pair.iter().any(|s| self.slot(*s).is_some()));
        let branches = given
            .map(|[share, time]| Ok([self.positive_part(share, t)?, self.positive_part(time, t)?]))
            .collect::<Result<Vec<_>>>()?;
        let slower = self.slower_at(t)?;
        let branches: Vec<[f64; 2]> = (branches.into_iter())
            .map(|[share, time]| [share, slower * time])
            .collect();
        let whole: f64 = branches.iter().map(|b| b[0]).sum();
        match branches.is_empty() {
            true => Err(DataError::NotGiven.of(Property::Relaxation)),
            false if whole >= 1.0 => Err(DataError::AboveOne(whole).of(Property::Relaxation)),
            false => Ok(RelaxationAt { branches }),
        }
    }

    fn share(&self, value: &Option<Value>, property: Property, t: f64) -> Result<f64> {
        let v = given(value, property)?;
        v.share_at(t).map_err(|e| e.of(property))
    }

    /// How it carries more when it flows fast.
    pub fn fast_flow_at(&self, t: f64) -> Result<FastFlowAt> {
        let own = &self.fast_flow;
        let power = own.reference.is_some() || own.exponent.is_some();
        let log = own.factor.is_some() || own.from.is_some();
        match (power, log) {
            (true, true) => Err(DataError::TwoLaws.of(Property::FastFlow)),
            (true, false) => Ok(FastFlowAt::Power {
                reference: self.positive_part(Slot::FastReference, t)?,
                exponent: self.positive_part(Slot::FastExponent, t)?,
            }),
            _ => Ok(FastFlowAt::Log {
                factor: self.positive_part(Slot::FastFactor, t)?,
                from: match own.from {
                    Some(_) => self.positive_part(Slot::FastFrom, t)?,
                    None => 1.0,
                },
            }),
        }
    }

    /// The true plastic strain at which it breaks.
    pub fn breaking_strain_at(&self, t: f64) -> Result<f64> {
        self.positive_part(Slot::BreakingStrain, t)
    }

    /// The least inside radius of a bend over the thickness of the sheet.
    pub fn least_bend_at(&self, t: f64) -> Result<f64> {
        self.positive_part(Slot::LeastBend, t)
    }

    /// 0: hardening makes the yield surface larger, 1: it moves it.
    pub fn kinematic_share_at(&self, t: f64) -> Result<f64> {
        self.share(&self.kinematic_share, Property::KinematicShare, t)
    }

    /// Does it say itself how a mean stress counts for its S-N curve? A curve
    /// without a stress ratio holds for every mean stress.
    pub fn corrects_mean_stress(&self) -> bool {
        let one_ratio = (self.sn_curve.as_ref()).is_some_and(|c| c.stress_ratio.is_some());
        one_ratio && (!self.sn_other_ratios.is_empty() || self.mean_sensitivity.is_some())
    }

    /// M, 0 to 1.
    pub fn mean_sensitivity_at(&self, t: f64) -> Result<f64> {
        self.share(&self.mean_sensitivity, Property::MeanSensitivity, t)
    }

    /// 0 to 1.
    pub fn emissivity_at(&self, t: f64) -> Result<f64> {
        self.share(&self.emissivity, Property::Emissivity, t)
    }

    /// MPa·√mm.
    pub fn fracture_toughness_at(&self, t: f64) -> Result<f64> {
        self.positive_part(Slot::FractureToughness, t)
    }

    /// The temperature (K) that melts it; it does not depend on another one.
    pub fn melting_temperature(&self) -> Result<f64> {
        self.positive_part(Slot::MeltingTemperature, crate::ROOM_TEMPERATURE)
    }

    /// Where melting starts and ends (K): the same twice when only the start
    /// is known.
    pub fn melting_range(&self) -> Result<(f64, f64)> {
        let start = self.melting_temperature()?;
        if self.melting_end.is_none() {
            return Ok((start, start));
        }
        let end = self.positive_part(Slot::MeltingEnd, crate::ROOM_TEMPERATURE)?;
        match end >= start {
            true => Ok((start, end)),
            false => Err(DataError::MeltingEnds { start, end }.of(Property::MeltingTemperature)),
        }
    }

    /// The heat of melting, mJ/kg.
    pub fn latent_heat(&self) -> Result<f64> {
        self.positive_part(Slot::LatentHeat, crate::ROOM_TEMPERATURE)
    }

    /// Ω·mm. A current density `j` in A/mm² heats with `1000 j²` times this,
    /// in mW/mm³.
    pub fn resistivity_at(&self, t: f64) -> Result<f64> {
        self.positive_part(Slot::Resistivity, t)
    }

    /// The permittivity over that of empty space.
    pub fn permittivity_at(&self, t: f64) -> Result<f64> {
        self.positive_part(Slot::Permittivity, t)
    }

    /// The tangent of the angle an alternating field lags by in an insulator:
    /// the part of the energy that swings and is lost, over 2π in a period.
    pub fn loss_tangent_at(&self, t: f64) -> Result<f64> {
        self.positive_part(Slot::LossTangent, t)
    }

    /// The field at which a current breaks through, V/mm.
    pub fn dielectric_strength_at(&self, t: f64) -> Result<f64> {
        self.positive_part(Slot::DielectricStrength, t)
    }

    /// The permeability over that of empty space.
    pub fn permeability_at(&self, t: f64) -> Result<f64> {
        self.positive_part(Slot::Permeability, t)
    }

    /// Points `[A/mm, V·s/mm²]` of the B-H curve from (0, 0) on.
    pub fn magnetization_at(&self, t: f64) -> Result<Vec<[f64; 2]>> {
        let curve = crate::evaluate::given(&self.magnetization, Property::Magnetization)?;
        curve
            .points_at(t)
            .map_err(|e| e.of(Property::Magnetization))
    }

    /// The same across the grain; `None` for steel that is alike in every
    /// direction.
    pub fn magnetization_across_at(&self, t: f64) -> Result<Option<Vec<[f64; 2]>>> {
        let curve = crate::evaluate::given(&self.magnetization, Property::Magnetization)?;
        curve
            .points_across_at(t)
            .map_err(|e| e.of(Property::Magnetization))
    }

    /// The flux density a magnet keeps by itself, V·s/mm².
    pub fn remanence_at(&self, t: f64) -> Result<f64> {
        self.positive_part(Slot::Remanence, t)
    }

    /// The field against a magnet at which its polarization is gone, A/mm.
    pub fn coercivity_at(&self, t: f64) -> Result<f64> {
        self.positive_part(Slot::Coercivity, t)
    }

    /// Is it a conductor when nothing changes? By its resistivity, else a
    /// metal without a permittivity is one.
    pub fn conducts_at(&self, t: f64) -> bool {
        /// Ω·mm: far above every metal and graphite, far below water.
        const CONDUCTS: f64 = 1.0;
        match self.resistivity_at(t) {
            Ok(r) => r <= CONDUCTS,
            Err(_) => self.family == Family::Metal && !self.has(Property::Permittivity),
        }
    }

    /// The highest temperature (K) for a long time.
    pub fn service_temperature(&self) -> Result<f64> {
        self.positive_part(Slot::ServiceTemperature, crate::ROOM_TEMPERATURE)
    }

    /// The friction against `partner`, by its name, in any state.
    pub fn friction_against(&self, partner: &str) -> Option<&crate::FrictionPair> {
        let same = |p: &&crate::FrictionPair| crate::material::same_name(&p.partner, partner);
        self.friction.iter().find(same)
    }

    /// Every hardness given is above zero.
    pub(crate) fn check_hardness(&self, t: f64) -> Result<()> {
        let given = self.values(Property::Hardness);
        if given.is_empty() {
            return Err(DataError::NotGiven.of(Property::Hardness));
        }
        given
            .into_iter()
            .try_for_each(|v| v.positive_at(t, Dimension::Ratio).map(drop))
            .map_err(|e| e.of(Property::Hardness))
    }
}

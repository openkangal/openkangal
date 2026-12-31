// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies whose material is that of the temperature at each place
//! (docs/design/directions.md): the temperatures of a study of heat give the
//! strain, and where the study asks for it the stiffness and the strength. Bodies
//! whose material has axes (`laid.rs`) go the same way.

use super::laid::{axes_of, least_along};
use super::temperatures::{between, chosen};
use super::{elastic, Job};
use crate::analysis::{AnalysedBody, Grain, StudyKind};
use crate::analysis_bodies::{grain_of, taking, Taking};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::commands::study_feeds::ROOM;
use crate::material::Material;
use crate::values_by_place;
use kangal_analysis::structure::{
    ByPlace, Load, MaterialState, StateAt, Structure, Warmth, WarmthAt,
};
use kangal_analysis::{heat, AnalysisError, Between, Meshed};
use kangal_matdata::{Property, ROOM_TEMPERATURE};
use std::borrow::Cow;
use std::sync::Arc;

type Data = kangal_matdata::Material;

impl Job<'_> {
    /// Do the bodies take their temperatures with their materials, not as a
    /// load? Always on the sector of a wheel, where nothing else brings them, and
    /// where a material grows by its axes.
    pub(crate) fn is_by_place(&self) -> bool {
        let fed = self.temperatures();
        fed.is_some_and(|f| f.input.by_place || self.study.kind.is_on_sector() || self.has_law())
    }

    /// Does the strength follow the temperature too?
    fn has_strength_by_place(&self) -> bool {
        self.temperatures().is_some_and(|f| f.input.by_place)
    }

    /// The axes of the materials of the bodies, where they count.
    fn grains(&self) -> Vec<Option<Grain>> {
        let on = taking(self.a, self.source);
        let of = |t: &Taking| grain_of(self.a, self.study, self.source, t.entry);
        on.iter().map(of).collect()
    }

    fn has_grain(&self) -> bool {
        self.grains().iter().any(Option::is_some)
    }

    /// Has a body a law of its own: axes, a stiffness by the place, or a stress
    /// before the loads?
    pub(super) fn has_law(&self) -> bool {
        self.has_grain() || self.own_states().iter().any(Option::is_some)
    }

    /// The entries of the bodies that are stiffer in some places or carry a
    /// stress before the loads.
    /// None in a nonlinear study, whose engine takes them beside its laws
    /// (nonlinear/asked.rs).
    pub(super) fn own_states(&self) -> Vec<Option<&AnalysedBody>> {
        let apart = matches!(self.study.kind, StudyKind::Nonlinear(_));
        let known = self.study.kind.takes_own_state() && !apart;
        let on = taking(self.a, self.source);
        let of = |t: &Taking| {
            let id = t.entry.id;
            self.a.body(id).filter(|b| known && b.has_own_state())
        };
        on.iter().map(of).collect()
    }

    /// The temperature its materials are taken at, K.
    pub(crate) fn stands_at(&self) -> f64 {
        let own = self.a.temperature.map(|c| c + ZERO_CELSIUS);
        own.unwrap_or(ROOM_TEMPERATURE)
    }

    /// Gives the bodies of `structure` their materials by the place, if the
    /// study asks for it or their materials have axes; `from` are the meshes of
    /// the study of heat. An even warming of such a body goes out of `loads`
    /// into its material, which grows by its axes.
    pub(super) fn place_materials(
        &self,
        structure: &mut Structure,
        from: &[Arc<Meshed>],
        materials: &[Cow<Material>],
        loads: &mut Vec<Load>,
    ) -> Result<(), AnalysisError> {
        let grains = self.grains();
        let Some(fed) = self.temperatures().filter(|_| self.is_by_place()) else {
            return self.lay(structure, &grains, materials, loads);
        };
        let kelvin = chosen(fed)?;
        let nodes: usize = from.iter().map(|m| m.nodes()).sum();
        let count = structure.bodies.len();
        if [from.len(), materials.len()] != [count; 2] || kelvin.len() != nodes {
            return Err(AnalysisError::BadInput("the temperatures"));
        }
        let free = fed.input.free_at.unwrap_or(ROOM) + ZERO_CELSIUS;
        let states = self.own_states();
        let mut rest = kelvin.as_slice();
        for (i, (body, mesh)) in structure.bodies.iter_mut().zip(from).enumerate() {
            let grain = grains.get(i).copied().flatten();
            let (own, others) = rest.split_at(mesh.nodes());
            rest = others;
            let still = self.stands_at();
            let state = match grain {
                Some(_) => laid_state(&materials[i], free, fed.input.by_place, still),
                None => state_of(&materials[i], free, fed.input.by_place),
            };
            let warmth = Warmth::AtNodes(carried_from(mesh.clone(), own.to_vec(), between(fed)));
            let own = states.get(i).copied().flatten();
            body.by_place = Some(Arc::new(law(grain, state, warmth, own)?));
        }
        Ok(())
    }

    /// Gives the bodies with `grains` or states of their own their materials along
    /// these axes, at the temperature of the analysis and what `loads` warm them by.
    fn lay(
        &self,
        structure: &mut Structure,
        grains: &[Option<Grain>],
        materials: &[Cow<Material>],
        loads: &mut Vec<Load>,
    ) -> Result<(), AnalysisError> {
        let states = self.own_states();
        if grains.iter().all(Option::is_none) && states.iter().all(Option::is_none) {
            return Ok(());
        }
        let count = structure.bodies.len();
        if [grains.len(), states.len(), materials.len()] != [count; 3] {
            return Err(AnalysisError::BadInput("the material axes"));
        }
        let still = self.stands_at();
        let rises = taken_out(loads, count, |b| grains[b].is_some() || states[b].is_some());
        let laid = grains.iter().zip(states).zip(materials).zip(rises);
        for (body, (((grain, own), m), rise)) in structure.bodies.iter_mut().zip(laid) {
            let state = match (grain, own) {
                (Some(_), _) => laid_state(m, still, false, still),
                (None, Some(_)) => state_of(m, still, false),
                (None, None) => continue,
            };
            let warmth = Warmth::Even(still + rise);
            body.by_place = Some(Arc::new(law(*grain, state, warmth, own)?));
        }
        Ok(())
    }

    /// How many times larger the stress could be at each node before the
    /// material yields, by von Mises and the strength at the temperature there;
    /// with axes before it breaks, by its strengths along them. `on` are the
    /// meshes of the bodies, their nodes one after the other. `None` where one
    /// strength holds for a whole body, or a body has none.
    pub(crate) fn reserve(
        &self,
        structure: &Structure,
        materials: &[Cow<Material>],
        on: &[&Meshed],
        (von_mises, stress): (&[f64], &[[f64; 6]]),
    ) -> Result<Option<Vec<f64>>, AnalysisError> {
        let grains = self.grains();
        if !self.has_strength_by_place() && grains.iter().all(Option::is_none) {
            return Ok(None);
        }
        let mut out = Vec::with_capacity(von_mises.len());
        for (i, ((body, m), mesh)) in structure.bodies.iter().zip(materials).zip(on).enumerate() {
            let data = m.full_data();
            let laid = grains.get(i).copied().flatten().is_some();
            if laid && data.is_directional(Property::Elasticity) {
                let Some(law) = &body.by_place else {
                    return Ok(None);
                };
                let kelvin = match self.has_strength_by_place() {
                    true => law.kelvin(mesh)?,
                    false => vec![self.stands_at(); mesh.nodes()],
                };
                let own = stress.get(out.len()..).unwrap_or_default();
                let Some(own) = least_along(m, &law.axes, &mesh.places(), &kelvin, own)? else {
                    return Ok(None);
                };
                out.extend(own.into_iter().map(|r| r.min(MOST)));
                continue;
            }
            if !self.has_strength_by_place() {
                if !has_strength(&data) {
                    return Ok(None);
                }
                let strength = m.yield_strength;
                let own = von_mises.iter().skip(out.len()).take(mesh.nodes());
                let own: Vec<f64> = own.map(|s| strength / s.max(strength / MOST)).collect();
                out.extend(own);
                continue;
            }
            let Some(law) = body.by_place.as_ref().filter(|_| has_strength(&data)) else {
                return Ok(None);
            };
            for kelvin in law.kelvin(mesh)? {
                let strength = data.yield_strength_at(kelvin);
                let strength = strength.map_err(|e| in_words(&m.name, kelvin, e))?;
                let stress = von_mises.get(out.len()).copied().unwrap_or(0.0);
                out.push(strength / stress.max(strength / MOST));
            }
        }
        Ok((out.len() == von_mises.len()).then_some(out))
    }
}

/// The material of a body with these axes and what its entry says of it. A
/// stress before the loads stands along the axes given, also in a material alike
/// in every direction.
fn law(
    grain: Option<Grain>,
    state: StateAt,
    warmth: Warmth,
    own: Option<&AnalysedBody>,
) -> Result<ByPlace, AnalysisError> {
    let axes = grain.or_else(|| own?.grain);
    let law = ByPlace::new(axes_of(axes)?, state, warmth);
    match own {
        Some(b) => values_by_place::placed(law, b),
        None => Ok(law),
    }
}

/// A reserve is told no larger than this: where nothing pulls it has no end.
pub(super) const MOST: f64 = 1e6;

/// The least of `reserve`; `None` where no stress is.
pub(crate) fn least_reserve(reserve: &[f64]) -> Option<f64> {
    let least = reserve.iter().copied().reduce(f64::min)?;
    (least < MOST).then_some(least)
}

/// Gives the bodies of `to` the materials of the same bodies in `from`.
pub(super) fn same_places(from: &Structure, to: &mut Structure) {
    for (a, b) in from.bodies.iter().zip(&mut to.bodies) {
        b.by_place.clone_from(&a.by_place);
    }
}

pub(super) fn has_strength(data: &Data) -> bool {
    data.yield_strength.is_some()
}

pub(super) fn in_words(name: &str, kelvin: f64, why: impl std::fmt::Display) -> AnalysisError {
    AnalysisError::Condition(format!(
        "{name} at {:.0} \u{b0}C: {why}",
        kelvin - ZERO_CELSIUS
    ))
}

/// The temperatures `kelvin` at the nodes of `from` on another mesh of the
/// body.
fn carried_from(from: Arc<Meshed>, kelvin: Vec<f64>, between: Between) -> WarmthAt {
    Arc::new(move |to: &Meshed| -> Result<Vec<f64>, AnalysisError> {
        let same = |_: usize, t: f64| -> Result<f64, String> { Ok(t) };
        let mut all = heat::warming(&[&*from], &kelvin, &[to], &same, between)?;
        all.pop().ok_or(AnalysisError::BadInput("the temperatures"))
    })
}

/// `m` at a temperature, free of stress at `free` K; its stiffness stays that
/// of the document unless `follows`.
fn state_of(m: &Material, free: f64, follows: bool) -> StateAt {
    let (name, data, still) = (m.name.clone(), m.full_data(), elastic(m));
    Arc::new(move |kelvin: f64| -> Result<MaterialState, String> {
        let said = |e: &dyn std::fmt::Display| {
            format!("{name} at {:.0} \u{b0}C: {e}", kelvin - ZERO_CELSIUS)
        };
        let strain = data.thermal_strain_at(kelvin, free).map_err(|e| said(&e))?;
        let own = match follows {
            true => elastic_at(&data, kelvin).map_err(|e| said(&e))?,
            false => still,
        };
        // Alike in every direction, as the study without a place takes it.
        Ok(MaterialState::alike(own, strain[0]))
    })
}

/// The warming of all `loads` for each of `count` bodies that takes it into its
/// material; it is taken out of them.
fn taken_out(loads: &mut Vec<Load>, count: usize, takes: impl Fn(usize) -> bool) -> Vec<f64> {
    let mut out = vec![0.0; count];
    loads.retain_mut(|load| {
        let Load::Heat { rise, bodies } = load else {
            return true;
        };
        if bodies.is_empty() {
            *bodies = (0..count).collect();
        }
        bodies.retain(|b| {
            let own = *b < count && takes(*b);
            if own {
                out[*b] += *rise;
            }
            !own
        });
        !bodies.is_empty()
    });
    out
}

/// `m` along its own axes at a temperature, free of stress at `free` K; its
/// stiffness is that at `still` K unless it `follows`.
fn laid_state(m: &Material, free: f64, follows: bool, still: f64) -> StateAt {
    let (name, data) = (m.name.clone(), m.full_data());
    Arc::new(move |kelvin: f64| -> Result<MaterialState, String> {
        let said = |e: &dyn std::fmt::Display| {
            format!("{name} at {:.0} \u{b0}C: {e}", kelvin - ZERO_CELSIUS)
        };
        let strain = match kelvin == free {
            true => [0.0; 3],
            false => data.thermal_strain_at(kelvin, free).map_err(|e| said(&e))?,
        };
        let at = if follows { kelvin } else { still };
        let stiffness = data.stiffness_at(at).map_err(|e| said(&e))?;
        Ok(MaterialState { stiffness, strain })
    })
}

/// The elastic values at `kelvin`; of a material with directions those along
/// its x axis stand for all.
fn elastic_at(
    data: &Data,
    kelvin: f64,
) -> Result<kangal_analysis::Material, kangal_matdata::PropertyError> {
    // Says why where a value is not known at that temperature.
    data.try_at(Property::Elasticity, kelvin)?;
    let own = data.basic_at(kelvin);
    Ok(kangal_analysis::Material {
        young: own.young,
        poisson: own.poisson,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_matdata::{BasicValues, Family, Quality};

    #[test]
    fn a_hot_place_is_softer_and_grows_by_the_values_of_its_temperature() {
        let basic = BasicValues {
            density: 7850.0,
            young: 200_000.0,
            poisson: 0.3,
            expansion: 1.0e-5,
            yield_strength: 300.0,
        };
        let data = Data::from_basic("Even", Family::Metal, basic, Quality::User, "");
        let m = Material::from_data(&data);
        let free = 293.15;
        let of = |follows: bool, t: f64| state_of(&m, free, follows)(t).unwrap();
        // Constants alike at every temperature: following them changes nothing.
        let (still, follows) = (of(false, 693.15), of(true, 693.15));
        for (a, b) in still.stiffness.iter().zip(&follows.stiffness) {
            assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6));
        }
        assert!((follows.strain[0] - 4.0e-3).abs() < 1e-9);
        assert!(of(true, free).strain[0].abs() < 1e-15);
    }

    #[test]
    fn a_warming_goes_into_the_bodies_that_take_it() {
        let heat = |rise, bodies| Load::Heat { rise, bodies };
        let mut loads = vec![heat(10.0, vec![]), heat(5.0, vec![1])];
        let rises = taken_out(&mut loads, 3, |b| b == 1);
        assert_eq!(rises, [0.0, 15.0, 0.0]);
        assert_eq!(loads, [heat(10.0, vec![0, 2])]);
    }

    #[test]
    fn the_least_reserve_leaves_out_what_no_stress_reaches() {
        assert_eq!(least_reserve(&[MOST, 2.5, 7.0]), Some(2.5));
        assert_eq!(least_reserve(&[MOST, MOST]), None);
        assert_eq!(least_reserve(&[]), None);
    }
}

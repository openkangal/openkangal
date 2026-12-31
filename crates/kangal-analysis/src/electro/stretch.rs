// SPDX-License-Identifier: AGPL-3.0-or-later
//! Iron that changes its shape in the field (docs/design/coupled-fields.md, "Iron that
//! stretches"): the field gives the strain; what the stress does to the field is left
//! out.

use super::conductors::refused;
use super::magnetic::MagneticCase;
use super::space::Space;
use crate::coupled::{coupled_error, Joined};
use crate::structure::BodyFace;
use crate::{AnalysisError, Watch};
use glam::DVec3;
use kangal_coupled::strained::{along_flux, strained, StrainedModel};
use kangal_coupled::{isotropic, von_mises, Hold, Stand};
use kangal_electro::magnetic::MagneticState;

/// Bodies that get longer along their flux by `most` where it reaches `full`, and
/// with its square below.
#[derive(Clone, Debug, PartialEq)]
pub struct Stretches {
    pub name: String,
    pub on: Vec<BodyFace>,
    /// Below 0 for what gets shorter.
    pub most: f64,
    /// V·s/mm².
    pub full: f64,
    /// MPa and Poisson's ratio of each body of the case.
    pub elastic: Vec<[f64; 2]>,
}

#[derive(Clone, Debug, Default)]
pub struct StretchResult {
    /// mm, at the nodes of the skins of all bodies.
    pub moved: Vec<DVec3>,
    /// MPa, there.
    pub von_mises: Vec<f64>,
    /// The body, how much longer it gets along X, Y and Z (mm), and its largest stress.
    pub of_bodies: Vec<(usize, DVec3, f64)>,
}

/// `None`: nobody asked for it.
pub(super) fn stretched(
    case: &MagneticCase,
    space: &Space,
    state: &MagneticState,
    watch: &Watch,
) -> Result<Option<StretchResult>, AnalysisError> {
    let all = &case.extra.stretches;
    if all.is_empty() {
        if !case.extra.held.is_empty() {
            return refused("Held against Stretch", "no body has an Iron Stretch");
        }
        return Ok(None);
    }
    let mut own: Vec<Option<&Stretches>> = vec![None; case.bodies.len()];
    for s in all {
        if s.on.is_empty() {
            return refused(&s.name, "it stands on no face");
        }
        if !(s.full > 0.0 && s.most.abs() < 0.1) {
            return refused(&s.name, "its strain or its flux density cannot be used");
        }
        for f in &s.on {
            if own[f.body].is_some_and(|o| o != s) {
                let why = format!("{} has such values already", case.bodies[f.body].name);
                return refused(&s.name, &why);
            }
            if !(s.elastic[f.body][0] > 0.0) {
                let name = &case.bodies[f.body].name;
                return refused(name, "its material has no Young's modulus");
            }
            own[f.body] = Some(s);
        }
    }
    let keep: Vec<bool> = own.iter().map(Option::is_some).collect();
    let (joined, elements) = Joined::from_space(space, &keep)?;
    let free = elements.iter().zip(&joined.mesh.body).map(|(t, b)| {
        state.corner_flux[*t].map(|flux| {
            let Some(s) = own[*b as usize] else {
                return [0.0; 6];
            };
            let part = (DVec3::from(flux).length() / s.full).min(1.0);
            along_flux(s.most * part * part, flux)
        })
    });
    let elastic = (own.iter().enumerate()).map(|(b, s)| match s {
        Some(s) => isotropic(s.elastic[b][0], s.elastic[b][1]),
        None => isotropic(1.0, 0.0),
    });
    let held: Vec<BodyFace> = (case.extra.held.iter().copied())
        .filter(|f| keep[f.body])
        .collect();
    let stands = match held.is_empty() {
        true => Vec::new(),
        false => vec![Stand {
            sides: joined.sides(&held)?,
            hold: Hold::Clamp,
        }],
    };
    let model = StrainedModel {
        free: free.collect(),
        stiffness: elastic.collect(),
        stands,
        loads: Vec::new(),
        mesh: joined.mesh.clone(),
    };
    let found = strained(&model, &watch.stopped).map_err(coupled_error)?;
    let skin = joined.skin();
    let stress = joined.means(&skin, |t, k| found.stress[t][k]);
    let moved: Vec<DVec3> = (skin.pick(&found.moved).into_iter())
        .map(DVec3::from)
        .collect();
    let von_mises: Vec<f64> = stress.iter().map(von_mises).collect();
    // Those of the bodies left out stay where they are.
    let mut out = StretchResult::default();
    for (b, range) in skin.bodies.iter().enumerate() {
        if !keep[b] {
            let mut nodes: Vec<u32> = space.skins[b].iter().flat_map(|t| t.nodes).collect();
            nodes.sort_unstable();
            nodes.dedup();
            out.moved.extend(vec![DVec3::ZERO; nodes.len()]);
            out.von_mises.extend(vec![0.0; nodes.len()]);
            continue;
        }
        let (at, by) = (
            &skin.nodes[range.nodes.clone()],
            &moved[range.nodes.clone()],
        );
        let own = &von_mises[range.nodes.clone()];
        out.of_bodies.push((
            b,
            longer(at, by),
            own.iter().copied().fold(0.0, kangal_field::larger),
        ));
        out.moved.extend(by);
        out.von_mises.extend(own);
    }
    Ok(Some(out))
}

/// How much further apart the ends of a body are along each axis: the mean of what
/// lies at each end.
fn longer(at: &[DVec3], by: &[DVec3]) -> DVec3 {
    let low = at.iter().copied().reduce(DVec3::min).unwrap_or_default();
    let high = at.iter().copied().reduce(DVec3::max).unwrap_or_default();
    let near = 1e-6 * (high - low).length();
    let mean = |k: usize, end: f64| {
        let own = at
            .iter()
            .zip(by)
            .filter(|(p, _)| (p[k] - end).abs() <= near);
        let (sum, count) = own.fold((0.0, 0.0), |(s, n), (_, u)| (s + u[k], n + 1.0));
        sum / f64::max(count, 1.0)
    };
    let along = |k: usize| mean(k, high[k]) - mean(k, low[k]);
    DVec3::new(along(0), along(1), along(2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ends_go_apart() {
        let at = [DVec3::ZERO, DVec3::X * 10.0, DVec3::new(10.0, 1.0, 0.0)];
        let by = [DVec3::ZERO, DVec3::X * 1e-3, DVec3::new(1e-3, -2e-3, 0.0)];
        let long = longer(&at, &by);
        assert!((long.x - 1e-3).abs() < 1e-12 && (long.y + 2e-3).abs() < 1e-12);
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! The currents of a case: how they spread in coils and solid metal.

use super::circuits::settle;
use super::conductors::{refused, triangles};
use super::electric::electro_error;
use super::magnetic::{FaceAxis, MagneticCase, MagneticGives, MagneticSource};
use super::space::Space;
use crate::AnalysisError;
use glam::DVec3;
use kangal_electro::magnetic::{between, ring, Flow, Terminal, Way, Winding};
use kangal_electro::SolveOptions;

/// Ω·mm; what resists more is no conductor.
pub(super) const CONDUCTS: f64 = 1.0;

/// The windings and what is known of them beyond their field.
pub(super) struct Currents {
    pub windings: Vec<Winding>,
    /// Ω, of each; `None` where no resistivity is known.
    pub resistance: Vec<Option<f64>>,
    /// The number of the source of each.
    pub sources: Vec<usize>,
}

/// S/mm by region. A coil without a known resistivity spreads its current all
/// the same.
pub(super) fn conductivity(case: &MagneticCase) -> Vec<f64> {
    let own = |b: usize| known(case, b).map_or(1.0, |r| 1.0 / r);
    std::iter::once(1.0)
        .chain((0..case.bodies.len()).map(own))
        .collect()
}

/// Ω·mm of a body that conducts.
fn known(case: &MagneticCase, body: usize) -> Option<f64> {
    case.bodies[body].resistivity.filter(|r| *r <= CONDUCTS)
}

/// A coil of the case and how its steady current spreads.
pub(super) struct Coil {
    /// The number of its source.
    pub source: usize,
    pub body: usize,
    pub current: f64,
    pub turns: f64,
    pub way: Way,
    pub flow: Flow,
    /// The part of the section that is metal; `None`: no metal is known.
    pub metal: Option<f64>,
}

impl Coil {
    /// Ω of all turns. Each turn has its part of the metal: N of them in a
    /// row resist N² times as much as all side by side.
    pub fn resistance(&self) -> Option<f64> {
        let filled = self.metal?;
        Some(self.turns * self.turns * self.flow.resistance / filled)
    }
}

pub(super) fn coils(
    case: &MagneticCase,
    space: &Space,
    options: &SolveOptions,
) -> Result<Vec<Coil>, AnalysisError> {
    let conductivity = conductivity(case);
    let mut out: Vec<Coil> = Vec::new();
    for (source, s) in case.sources.iter().enumerate() {
        let MagneticGives::Coil {
            current,
            turns,
            way,
            filled,
        } = s.gives
        else {
            continue;
        };
        let (body, axis) = coil_axis(case, space, s)?;
        if out.iter().any(|c| c.body == body) {
            return refused(&s.name, "this body is a coil already");
        }
        if !(turns > 0.0 && filled > 0.0 && filled <= 1.0) {
            return refused(&s.name, "turns and the part of metal need to be above 0");
        }
        let flow = ring(
            &space.mesh,
            &[body as u32 + 1],
            axis.map(|v| v.to_array()),
            way,
            &conductivity,
            options,
        );
        out.push(Coil {
            source,
            body,
            current,
            turns,
            way,
            flow: flow.map_err(|e| named(&s.name, e))?,
            metal: known(case, body).map(|_| match way {
                Way::Wound => filled,
                Way::Solid => 1.0,
            }),
        });
    }
    Ok(out)
}

/// The currents that go into and out of solid metal.
#[derive(Default)]
pub(super) struct Through {
    /// The number of the source of each, and its current.
    pub sources: Vec<(usize, f64)>,
    pub terminals: Vec<Terminal>,
    pub out: Vec<[u32; 3]>,
}

/// `solid`: is a body metal that a current can spread in?
pub(super) fn through(
    case: &MagneticCase,
    space: &Space,
    coils: &[Coil],
    solid: &dyn Fn(usize) -> bool,
) -> Result<Through, AnalysisError> {
    let mut all = Through::default();
    for (source, s) in case.sources.iter().enumerate() {
        let faces = match s.gives {
            MagneticGives::In(_) | MagneticGives::Out => triangles(space, &s.on),
            _ => continue,
        };
        if faces.is_empty() {
            return refused(&s.name, "it stands on no face");
        }
        for on in &s.on {
            let body = &case.bodies[on.body].name;
            if coils.iter().any(|c| c.body == on.body) {
                return refused(&s.name, &format!("{body} is a coil already"));
            }
            if !solid(on.body) {
                let why = "does not conduct, or its material has no resistivity";
                return refused(&s.name, &format!("{body} {why}"));
            }
        }
        match s.gives {
            MagneticGives::In(current) => {
                all.sources.push((source, current));
                all.terminals.push(Terminal {
                    name: s.name.clone(),
                    faces,
                });
            }
            _ => all.out.extend(faces),
        }
    }
    match all.terminals.first() {
        Some(t) if all.out.is_empty() => refused(&t.name, "this current needs a Current Out"),
        _ => Ok(all),
    }
}

impl Through {
    /// How the steady currents spread, 1 A in each.
    pub fn steady(
        &self,
        case: &MagneticCase,
        space: &Space,
        solid: &dyn Fn(usize) -> bool,
        options: &SolveOptions,
    ) -> Result<Vec<Flow>, AnalysisError> {
        if self.terminals.is_empty() {
            return Ok(Vec::new());
        }
        let regions: Vec<u32> = (0..case.bodies.len())
            .filter(|b| solid(*b))
            .map(|b| b as u32 + 1)
            .collect();
        let flows = between(
            &space.mesh,
            &regions,
            &self.terminals,
            &self.out,
            &conductivity(case),
            options,
        );
        flows.map_err(electro_error)
    }
}

impl Currents {
    pub fn of(
        case: &MagneticCase,
        space: &Space,
        options: &SolveOptions,
    ) -> Result<Currents, AnalysisError> {
        let mut out = Currents {
            windings: Vec::new(),
            resistance: Vec::new(),
            sources: Vec::new(),
        };
        let coils = coils(case, space, options)?;
        let is_coil: Vec<bool> = (0..case.bodies.len())
            .map(|b| coils.iter().any(|c| c.body == b))
            .collect();
        let solid = |b: usize| known(case, b).is_some() && !is_coil[b];
        let through = through(case, space, &coils, &solid)?;
        for c in coils {
            out.resistance.push(c.resistance());
            out.sources.push(c.source);
            out.windings.push(Winding {
                name: case.sources[c.source].name.clone(),
                current: c.current,
                turns: c.turns,
                density: c.flow.density,
            });
        }
        let flows = through.steady(case, space, &solid, options)?;
        for ((source, current), flow) in through.sources.iter().zip(flows) {
            out.resistance.push(Some(flow.resistance));
            out.sources.push(*source);
            out.windings.push(Winding {
                name: case.sources[*source].name.clone(),
                current: *current,
                turns: 1.0,
                density: flow.density,
            });
        }
        settle(case, &mut out)?;
        Ok(out)
    }

    /// The current density in each element, A/mm².
    pub fn density(&self, elements: usize) -> Vec<DVec3> {
        let mut out = vec![DVec3::ZERO; elements];
        for w in &self.windings {
            for (t, j) in &w.density {
                out[*t as usize] += w.current * w.turns * DVec3::from(*j);
            }
        }
        out
    }
}

fn named(name: &str, e: kangal_electro::ElectroError) -> AnalysisError {
    match electro_error(e) {
        AnalysisError::Condition(why) => AnalysisError::Condition(format!("{name}: {why}")),
        e => e,
    }
}

/// The body of a coil, a point of its axis and its direction.
fn coil_axis(
    case: &MagneticCase,
    space: &Space,
    s: &MagneticSource,
) -> Result<(usize, [DVec3; 2]), AnalysisError> {
    let Some(first) = s.on.first() else {
        return refused(&s.name, "it stands on no face");
    };
    if s.on.iter().any(|f| f.body != first.body) {
        return refused(&s.name, "each coil needs an item of its own");
    }
    let axis = match case.axis(*first) {
        Some(FaceAxis::Round { point, up }) => [point, up],
        Some(FaceAxis::Flat(normal)) => {
            let (mut sum, mut volume) = (DVec3::ZERO, 0.0);
            let region = first.body as u32 + 1;
            for t in (0..space.mesh.tets.len()).filter(|t| space.mesh.region[*t] == region) {
                let own = space.mesh.volume(t);
                sum += own * DVec3::from(space.mesh.centre(t));
                volume += own;
            }
            [sum / volume, normal]
        }
        None => return refused(&s.name, "pick a flat end face or a round face of the coil"),
    };
    Ok((first.body, axis))
}

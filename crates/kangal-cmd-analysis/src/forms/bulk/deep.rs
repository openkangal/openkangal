// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the grains of a case do beside pushing and rubbing, as
//! `kangal-particles` takes it (docs/design/bulk-grains-in-depth.md).

use crate::analysis::{Settings, WARM_WALL};
use crate::engines::{BodyOf, Job};
use crate::forms::cell::warmth::conductivity;
use crate::forms::particles::places::faces_of;
use crate::forms::particles::scene::{loads_of, Scene};
use crate::forms::particles::{refuse, M, PA};
use kangal_analysis::AnalysisError;
use kangal_particles::grains::{
    softness, standin, work_when_softened, Bond, Breaks, Damp, Gas, More, Rub, Stone, Warm,
};

/// A part by per cent, and Pa·s by mPa·s.
const PERCENT: f64 = 0.01;
const MILLI: f64 = 1e-3;
/// kg/m³ of water.
const WATER: f64 = 1000.0;

/// So many true grains across stands one for.
pub(super) fn coarser(s: &Settings) -> f64 {
    s.get("coarser")
}

/// How many times as soft as they are the grains are computed; 1 when the
/// true stiffness is not told.
fn softer(s: &Settings) -> f64 {
    (s.get("true_young") / s.get("young")).max(1.0)
}

/// How grains hold on to each other and to walls, for those that are computed.
pub(super) fn holds(s: &Settings, own: Rub, notes: &mut Vec<String>) -> Rub {
    let work = s.get("sticky");
    let hold = s.chosen("hold");
    if hold == "damp" || work <= 0.0 {
        // The water holds them.
        return Rub {
            sticky: 0.0,
            soft: false,
            ..own
        };
    }
    let soft = hold == "soft";
    let young = s.get("true_young").max(s.get("young")) * PA;
    let flat = young / (2.0 * (1.0 - s.get("poisson").powi(2)));
    // Two grains of the true size.
    let measure = softness(0.25 * s.get("size") * M, flat, work);
    let (other, limit) = match soft {
        true => ("the constant pull", measure < 0.1),
        false => ("the pull of soft grains", measure > 5.0),
    };
    if limit {
        notes.push(format!(
            "for grains as large, stiff and sticky as these {other} fits better (measure \
             {measure:.1e}; the border is near 1)"
        ));
    }
    let softer = softer(s);
    if softer > 1.0 {
        notes.push(format!(
            "grains are computed {softer:.0} times as soft as they are: their stickiness was \
             taken {:.2} times as large, so that blows hold them as before; a slow heap holds \
             less for it",
            work_when_softened(1.0, softer)
        ));
    }
    let own = Rub {
        sticky: work_when_softened(work, softer),
        soft,
        ..own
    };
    standin::rub(own, coarser(s))
}

/// The bodies the Warm Wall loads name, K by body.
fn warm_bodies(job: &Job, bodies: &[BodyOf]) -> Result<Vec<Option<f64>>, AnalysisError> {
    let mut out = vec![None; bodies.len()];
    for (load, own) in loads_of(job, WARM_WALL) {
        for (b, _) in faces_of(job, bodies, load)? {
            out[b] = Some(own.get("temperature"));
        }
    }
    Ok(out)
}

fn warm(
    job: &Job,
    bodies: &[BodyOf],
    s: &Settings,
    scene: &Scene,
    inflows: usize,
) -> Result<Option<Warm>, AnalysisError> {
    let told = warm_bodies(job, bodies)?;
    if !s.is_on("heat") {
        if told.iter().any(Option::is_some) {
            return refuse("a Warm Wall does nothing while the case does not follow the heat");
        }
        return Ok(None);
    }
    let mut leads = vec![s.get("conductivity")];
    for (b, own) in bodies.iter().zip(&told) {
        let known = b.material.as_ref().and_then(|m| conductivity(m));
        leads.push(match (known, own) {
            (Some(k), _) => k,
            // Nothing goes there.
            (None, None) => 1.0,
            (None, Some(_)) => {
                return refuse(format!(
                    "{}: its material does not say how well it leads heat",
                    b.name
                ))
            }
        });
    }
    let own = Warm {
        capacity: std::iter::once(s.get("capacity"))
            .chain(bodies.iter().map(|_| 1.0))
            .collect(),
        conductivity: leads,
        inflows: vec![s.get("inflow_temperature"); inflows],
        walls: scene.origins.iter().map(|o| told[o.body]).collect(),
        gas: Some(Gas {
            conductivity: s.get("gas_conductivity"),
            exchange: s.get("gas_exchange"),
            temperature: s.get("gas_temperature"),
        }),
        softer: softer(s),
        until: s.get("heat_until"),
    };
    Ok(Some(standin::warm(own, coarser(s))))
}

/// All of it but the bonds, which follow the grains of the start.
pub(super) fn more(
    job: &Job,
    bodies: &[BodyOf],
    s: &Settings,
    scene: &mut Scene,
    inflows: usize,
) -> Result<More, AnalysisError> {
    let times = coarser(s);
    let damp = (s.chosen("hold") == "damp").then(|| {
        let own = Damp {
            share: s.get("water") * PERCENT,
            density: WATER,
            tension: s.get("tension"),
            wetting: s.get("wetting").to_radians(),
            viscosity: s.get("viscosity") * MILLI,
        };
        standin::damp(own, times)
    });
    let breaks = s.is_on("breaks").then(|| Breaks {
        stone: Stone {
            energy: s.get("stone_energy"),
            size: s.get("stone_size") * M,
            power: s.get("stone_power"),
            spread: s.get("stone_spread"),
            finest: s.get("stone_finest"),
            grows: s.get("stone_grows"),
            tires: s.get("stone_tires"),
        },
        coarser: times,
    });
    if times > 1.0 {
        scene.notes.push(format!(
            "each grain stands for {:.0} true ones: a round opening lets out what the true ones \
             do when it is {:.1} mm wider; at gaps, screws and lips have ten grains across",
            times.powi(3),
            standin::wider(s.get("size"), times)
        ));
    }
    let warm = warm(job, bodies, s, scene, inflows)?;
    Ok(More {
        damp,
        warm,
        breaks,
        bonds: Vec::new(),
    })
}

/// What holds the balls of a fibre of this radius, m.
pub(super) fn bond(s: &Settings, radius: f64) -> Bond {
    let strength = s.get("bond_strength") * PA;
    Bond {
        grains: [0, 0],
        radius,
        young: s.get("bond_young") * PA,
        poisson: s.get("poisson"),
        pull: strength,
        shear: strength,
    }
}

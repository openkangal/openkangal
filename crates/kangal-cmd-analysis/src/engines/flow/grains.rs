// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the document says of the grains a flow carries, as `kangal_analysis::flow` takes it.

use super::input::faces;
use super::{BodyOf, Job};
use crate::analysis::{
    DropLiquid, FlowGrains, Flowing, GrainActs, GrainAtWall, Item, Load, GRAIN_WALL, SPRAY_NOZZLE,
};
use crate::analysis_sensors::ZERO_CELSIUS;
use glam::DVec3;
use kangal_analysis::flow::{
    Acts, DropVapour, Drops, Grains, Jet, Liquid, NozzleShape, Spread, Strike, Wear,
};

pub(super) fn grains(job: &Job, own: &Flowing, g: &FlowGrains, bodies: &[BodyOf]) -> Grains {
    let at_faces = (job.study.loads.iter()).filter_map(|l| match &l.what {
        Load::Form(f) if f.of.id == GRAIN_WALL.id => {
            let all = job.a.with_groups(&l.supports, &l.groups);
            let does = GrainAtWall::of_load(&f.settings);
            Some((faces(bodies, &all), strike(does)))
        }
        _ => None,
    });
    Grains {
        diameter: g.diameter,
        spread: g.spread.map(|s| Spread {
            evenness: s.evenness,
            least: s.least,
            most: s.most,
        }),
        density: g.density,
        gravity: match g.sinks {
            true => DVec3::from(own.down.direction()) * Load::GRAVITY,
            false => DVec3::ZERO,
        },
        count: g.count as usize,
        eddies: g.eddies,
        walls: strike(g.at_walls),
        at_faces: at_faces.collect(),
        seed: g.seed.into(),
        acts: g.acts.map(acts),
        nozzles: nozzles(job, bodies),
        pressure: own.pressure,
    }
}

fn acts(a: GrainActs) -> Acts {
    Acts {
        amount: a.amount,
        pushes: a.pushes,
        capacity: a.capacity,
        wear: a.wear.map(|w| Wear {
            hardness: w.hardness,
            constant: w.constant,
        }),
        drops: a.drops.map(|d| Drops {
            liquid: liquid(d.liquid),
            dries: d.dries,
            breaks: d.breaks,
            joins: d.joins,
        }),
    }
}

fn liquid(l: DropLiquid) -> Liquid {
    match l {
        DropLiquid::Water => Liquid::WATER,
        DropLiquid::Own(l) => Liquid {
            viscosity: l.viscosity,
            tension: l.tension,
            heat_capacity: l.heat_capacity,
            latent: l.latent,
            molar_mass: 1e-3 * l.molar_mass,
            vapour_capacity: l.vapour_capacity,
            spreads: l.spreads,
            vapour: DropVapour::Boils(l.boils_at + ZERO_CELSIUS),
        },
    }
}

fn nozzles(job: &Job, bodies: &[BodyOf]) -> Vec<Jet> {
    let one = |l: &Item<Load>| match &l.what {
        Load::Form(f) if f.of.id == SPRAY_NOZZLE.id => {
            let (s, all) = (&f.settings, job.a.with_groups(&l.supports, &l.groups));
            Some(Jet {
                faces: faces(bodies, &all),
                shape: match s.chosen("shape") {
                    "hollow" => NozzleShape::Hollow,
                    "flat" => NozzleShape::Flat,
                    _ => NozzleShape::Full,
                },
                opening: s.get("opening"),
                turned: s.get("turned"),
                hole: s.get("hole"),
                speed: s.get("speed"),
                rate: s.get("rate"),
                temperature: s.get("temperature") - ZERO_CELSIUS,
            })
        }
        _ => None,
    };
    job.study.loads.iter().filter_map(one).collect()
}

fn strike(does: GrainAtWall) -> Strike {
    match does {
        GrainAtWall::Sticks => Strike::Sticks,
        GrainAtWall::Bounces { square, along } => Strike::Bounces { square, along },
        GrainAtWall::HardOnMetal => Strike::HardOnMetal,
        GrainAtWall::Wets { splashes, thrown } => Strike::Wets { splashes, thrown },
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies that are no walls but mark a part of the room with a rule of its own:
//! a filter, a fan, a heater, the surroundings of a rotor.

use super::compute::SEGMENTS;
use super::losses::{bed, guided, plate};
use super::skins::Skins;
use super::{fluid_body, RoomError, PER_MM};
use glam::{DMat3, DVec3};
use kangal_flow::{Axis, BladedDisc, ByPlace, FanCurve, Fluid, Rule, Shape, Walls, Zone};
use kangal_geom::brep::Solid;
use std::sync::Arc;

/// Corners of a wall may lie so far outside the zone it turns in, m.
const NEAR: f64 = 1e-6;

/// A body of the document that is a zone, mm.
#[derive(Clone, Debug)]
pub struct InZone<'a> {
    pub solid: &'a Solid,
    pub does: ZoneDoes,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ZoneDoes {
    /// It stands for a wheel of blades that are not drawn. Middle and thickness are those of the
    /// body and are not read; everything in SI units.
    Bladed(Arc<BladedDisc>),
    /// Takes `linear * v + square * v²` of pressure on each metre, Pa/m with v
    /// in m/s, as the data sheet of a filter or packing says it.
    Holds { linear: f64, square: f64 },
    /// Raises the pressure by so much, Pa, on the way through it along this
    /// direction.
    Blows { rise: f64, along: DVec3 },
    /// Makes so much heat, W.
    Warms(f64),
    /// The walls inside turn about the line through a point (mm), rad/s by the
    /// right hand, and the flow is looked at as they see it.
    Turns(DVec3, DVec3),
    /// Grains of this size, mm, of which `open` is empty.
    Bed { grain: f64, open: f64 },
    /// A thin plate with holes, `open` of its area, that takes its loss along this
    /// way.
    Plate { open: f64, along: DVec3 },
    /// The loss of [`ZoneDoes::Holds`] along a way, and `across` times as much
    /// square to it.
    Guides {
        linear: f64,
        square: f64,
        across: f64,
        along: DVec3,
    },
    /// A fan by its curve: Pa without flow, m³/s without pressure, at `turns` times
    /// the speed these were measured at.
    BlowsBy {
        rise: f64,
        most: f64,
        turns: f64,
        along: DVec3,
    },
}

/// The zones of a case, ready for the solver.
pub(super) struct Zones {
    pub all: Vec<Zone>,
    pub rotors: Vec<BladedDisc>,
}

impl Zones {
    pub fn of(zones: &[InZone], fluid: &Fluid) -> Result<Zones, RoomError> {
        let one = |z: &InZone| -> Result<Zone, RoomError> {
            let (skin, _) = fluid_body(z.solid, &[], SEGMENTS)?;
            let rule = rule(&z.does, fluid, &skin, volume(z.solid));
            let depth = move |p: DVec3| skin.nearest(p).distance;
            Ok(Zone {
                shape: Shape::Body(ByPlace(Arc::new(depth))),
                rule,
            })
        };
        let is_disc = |z: &&InZone| matches!(z.does, ZoneDoes::Bladed(_));
        let all = zones.iter().filter(|z| !is_disc(z)).map(one);
        let all = all.collect::<Result<_, _>>()?;
        let rotors = zones.iter().filter_map(|z| match &z.does {
            ZoneDoes::Bladed(disc) => Some(placed(z.solid, disc)),
            _ => None,
        });
        Ok(Zones {
            all,
            rotors: rotors.collect::<Result<_, _>>()?,
        })
    }

    /// The axis a face turns about because it lies in a zone that turns.
    pub fn turning(&self, skins: &Skins, body: usize, face: usize) -> Option<Axis> {
        self.all.iter().find_map(|z| {
            let Rule::Turning(axis) = z.rule else {
                return None;
            };
            let Shape::Body(depth) = &z.shape else {
                return None;
            };
            let mut corners = skins.corners(body, face).peekable();
            corners.peek()?;
            corners
                .all(|p| (depth.0)(p * PER_MM) > -NEAR)
                .then_some(axis)
        })
    }
}

/// The disc where the body is: in the middle of its length along the axis, as thick as it.
fn placed(solid: &Solid, disc: &BladedDisc) -> Result<BladedDisc, RoomError> {
    let skin = Skins::new(&[solid], SEGMENTS, f64::INFINITY, usize::MAX)?;
    let ways = skin
        .nodes
        .iter()
        .map(|p| (*p * PER_MM - disc.middle).dot(disc.toward));
    let (low, high) = ways.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
        (a.min(v), b.max(v))
    });
    Ok(BladedDisc {
        middle: disc.middle + disc.toward * (0.5 * (low + high)),
        thickness: high - low,
        ..disc.clone()
    })
}

/// m³.
fn volume(solid: &Solid) -> f64 {
    Skins::new(&[solid], SEGMENTS, f64::INFINITY, usize::MAX)
        .map_or(0.0, |s| s.volume() * PER_MM.powi(3))
}

fn rule(does: &ZoneDoes, fluid: &Fluid, skin: &impl Walls, volume: f64) -> Rule {
    let thickness = |along: DVec3| {
        let (low, high) = skin.bounds();
        // How thick a box is along an oblique direction; for one along an axis
        // the body itself.
        (high - low).dot(along.normalize_or_zero().abs())
    };
    match *does {
        // Not among the zones of the solver.
        ZoneDoes::Bladed(_) => Rule::Heated(0.0),
        ZoneDoes::Bed { grain, open } => {
            let [a, b] = bed(grain * PER_MM, open);
            Rule::Porous {
                viscous: DVec3::splat(a),
                inertial: DVec3::splat(b),
            }
        }
        // How far it turns a slanting flow straight is not known: along itself it
        // takes nothing.
        ZoneDoes::Plate { open, along } => Rule::Guided {
            viscous: DMat3::ZERO,
            inertial: guided(plate(open) / thickness(along), along, 0.0),
        },
        ZoneDoes::Guides {
            linear,
            square,
            across,
            along,
        } => Rule::Guided {
            viscous: guided(linear / fluid.viscosity, along, across),
            inertial: guided(2.0 * square / fluid.density, along, across),
        },
        ZoneDoes::BlowsBy {
            rise,
            most,
            turns,
            along,
        } => {
            let curve = FanCurve {
                direction: along,
                thickness: thickness(along),
                rise,
                most,
            };
            Rule::FanCurve(curve.turned(turns))
        }
        ZoneDoes::Holds { linear, square } => Rule::Porous {
            viscous: DVec3::splat(linear / fluid.viscosity),
            inertial: DVec3::splat(2.0 * square / fluid.density),
        },
        ZoneDoes::Blows { rise, along } => Rule::Fan {
            direction: along,
            rise,
            thickness: thickness(along),
        },
        ZoneDoes::Warms(watt) => Rule::Heated(watt / volume.max(f64::MIN_POSITIVE)),
        ZoneDoes::Turns(through, rate) => Rule::Turning(Axis {
            through: through * PER_MM,
            rate,
        }),
    }
}

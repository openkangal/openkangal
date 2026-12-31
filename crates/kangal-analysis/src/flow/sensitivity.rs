// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the loss of pressure or the force of a flow changes where the walls are moved
//! (docs/design/adjoint.md): the answer of `kangal_flow::Movable` on the faces of the bodies.

use super::cared::{refined, Made};
use super::case::{FlowCase, FluidPlace, Passes, Stirred, Warmth};
use super::compute::FlowRoom;
use super::PER_MM;
use crate::{AnalysisError, Watch};
use glam::DVec3;
use kangal_field::{Sensitivity, WallPiece};
use kangal_flow::{Goal, Place};
use std::collections::BTreeSet;

/// The result that is looked at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FlowSought {
    /// The total pressure where the fluid enters by an inlet less that at the open ends, Pa.
    PressureLoss,
    /// The force of the fluid on all walls along this way, N.
    WallForce(DVec3),
    /// How far the speed at the open ends is off its mean there, as a part of that.
    Unevenness,
    /// What passes the end of this number, into the room, m³/s.
    VolumeFlow(usize),
    /// How strongly the fluid turns that leaves at the open ends, against its going on.
    Swirl,
    /// The moment of the fluid on all walls about the line through a place, mm, along a way,
    /// N m.
    WallMoment { at: DVec3, way: DVec3 },
    /// The mean temperature of what leaves at the open ends, °C.
    OutflowTemperature,
    /// How far the temperature there is off that mean, K.
    UnevenTemperature,
    /// Of the walls whose temperature is not given, °C.
    HottestWall,
    /// What the walls give the fluid, W.
    WallHeat,
}

impl FlowSought {
    fn is_of_heat(self) -> bool {
        matches!(
            self,
            FlowSought::OutflowTemperature
                | FlowSought::UnevenTemperature
                | FlowSought::HottestWall
                | FlowSought::WallHeat
        )
    }

    fn unit(self) -> &'static str {
        match self {
            FlowSought::PressureLoss => "Pa",
            FlowSought::WallForce(_) => "N",
            FlowSought::Unevenness | FlowSought::Swirl => "",
            FlowSought::WallMoment { .. } => "N m",
            FlowSought::VolumeFlow(_) => "m³/s",
            FlowSought::OutflowTemperature | FlowSought::HottestWall => "°C",
            FlowSought::UnevenTemperature => "K",
            FlowSought::WallHeat => "W",
        }
    }
}

fn refused(why: &str) -> AnalysisError {
    AnalysisError::Condition(why.to_owned())
}

/// Computes the flow of `case` and how `sought` changes with its walls. Where the cells of the
/// case follow the flow, they follow this one result here.
pub fn flow_sensitivity(
    case: &FlowCase,
    sought: FlowSought,
    watch: &mut Watch,
) -> Result<Sensitivity, AnalysisError> {
    if case.gas.is_some() {
        return Err(refused(
            "how a result changes with the shape is not known for a gas that is pressed \
             together: only for liquids and slow gases",
        ));
    }
    if case.time.is_some() {
        return Err(refused(
            "how a result changes with the shape is known for a steady flow only, not over time",
        ));
    }
    if case.cells.section.is_some() {
        return Err(refused(
            "how a result changes with the shape is computed in space, not on a section",
        ));
    }
    if sought.is_of_heat() && matches!(case.warmth, Warmth::None) {
        return Err(refused(
            "the flow is computed without heat: give its study temperatures first",
        ));
    }
    if case.cells.follows.is_some() && sought.is_of_heat() {
        return Err(refused(
            "which cells a result of the heat cares for is not known: switch Refine Until the \
             Numbers Stand off in the study of the flow",
        ));
    }
    let made = Made::new(case, &[], case.cells.follows.is_some(), watch)?;
    if case.turbulence == Stirred::Frictionless {
        return Err(refused(
            "how a result changes with the shape is computed for a flow with friction only",
        ));
    }
    if case.cells.follows.is_some() && made.room.stirred {
        return Err(refused(
            "which cells one result cares for is not known for a turbulent flow: switch Refine \
             Until the Numbers Stand off in the study of the flow",
        ));
    }
    let unit = sought.unit();
    let (made, change, cells) = match &case.cells.follows {
        Some(f) => {
            let goal = |room: &FlowRoom| goal(room, sought);
            refined(case, f, made, (&goal, unit), watch)?
        }
        None => {
            let (change, _) = made.change(&goal(&made.room, sought)?, None, watch)?;
            (made, change, Vec::new())
        }
    };
    let Made { room, movable, .. } = &made;

    let mesh = &movable.region.mesh;
    let mut out = Sensitivity {
        value: change.value,
        unit,
        ..Sensitivity::default()
    };
    for (b, by) in mesh.bounds.iter().zip(&change.by_piece) {
        let Place::Wall(wall) = b.place else { continue };
        let (body, face) = room.rows.whose(wall);
        let area = -b.area / (PER_MM * PER_MM);
        out.pieces.push(WallPiece {
            body,
            face,
            centre: (mesh.bound_centre(b) / PER_MM).to_array(),
            area: area.to_array(),
        });
        // For a metre of the whole piece; for a millimetre of each square millimetre.
        out.raw.push(by * PER_MM / area.length());
    }
    let mut held: BTreeSet<(u32, u32)> = (change.held.iter())
        .filter_map(|p| match p {
            Place::Wall(w) => Some(room.rows.whose(*w)),
            _ => None,
        })
        .collect();
    if !held.is_empty() {
        out.remarks
            .push("Walls that let the fluid slip are left out: they are no real ones".to_owned());
    }
    let ends = case.ends.iter().flat_map(|e| &e.faces);
    held.extend(ends.map(|f| (f.body as u32, f.face as u32)));
    out.held = held.into_iter().collect();
    out.frozen = frozen(case, sought);
    if room.stirred {
        out.frozen.push(
            "The equations of the turbulence stay as they are, and the eddies follow the walls by \
             them: where a flow leaves its wall such equations can be off by a tenth to a third"
                .to_owned(),
        );
    }
    if room.stirred {
        // Held against wider bends and gaps, computed again.
        out.remarks.push(
            "In a turbulent flow the changes are told too weak, by about a tenth in a bend and up \
             to 5 % for heat: take the way to go from them, and compute the changed part again"
                .to_owned(),
        );
    }
    out.remarks.extend(cells);
    out.remarks.extend(room.notes.iter().cloned());
    Ok(out)
}

/// All walls the fluid touches.
fn walls_of(room: &FlowRoom) -> Vec<Place> {
    let all = room.region.mesh.places().into_iter();
    all.filter(|p| matches!(p, Place::Wall(_))).collect()
}

fn goal(room: &FlowRoom, sought: FlowSought) -> Result<Goal, AnalysisError> {
    let of_ends = |wanted: &dyn Fn(usize, &Passes) -> bool| -> Vec<Place> {
        (room.closed.openings.iter())
            .filter(|o| wanted(o.end, &room.case.ends[o.end].passes))
            .map(|o| Place::Opening(o.plane.id))
            .collect()
    };
    Ok(match sought {
        FlowSought::PressureLoss => {
            let from = of_ends(&|_, p| !matches!(p, Passes::Open(_)));
            let to = of_ends(&|_, p| matches!(p, Passes::Open(_)));
            if from.is_empty() || to.is_empty() {
                return Err(refused(
                    "a loss of pressure is told from the inlets to the open ends: the study \
                     needs one of each",
                ));
            }
            Goal::PressureLoss { from, to }
        }
        FlowSought::WallForce(way) => {
            let along = way
                .try_normalize()
                .ok_or(AnalysisError::BadInput("the direction of the force"))?;
            let walls = walls_of(room);
            Goal::Force { walls, along }
        }
        FlowSought::WallMoment { at, way } => Goal::Moment {
            walls: walls_of(room),
            through: at * PER_MM,
            axis: way
                .try_normalize()
                .ok_or(AnalysisError::BadInput("the axis of the moment"))?,
        },
        FlowSought::HottestWall => Goal::HottestWall(walls_of(room)),
        FlowSought::WallHeat => Goal::WallHeat(walls_of(room)),
        FlowSought::OutflowTemperature | FlowSought::UnevenTemperature => {
            let to = of_ends(&|_, p| matches!(p, Passes::Open(_)));
            if to.is_empty() {
                return Err(refused(
                    "how warm the fluid leaves is told of the open ends: the study has none",
                ));
            }
            match sought {
                FlowSought::OutflowTemperature => Goal::Temperature(to),
                _ => Goal::UnevenTemperature(to),
            }
        }
        FlowSought::Swirl => {
            let to = of_ends(&|_, p| matches!(p, Passes::Open(_)));
            if to.is_empty() {
                return Err(refused(
                    "how the fluid turns that leaves is told of the open ends: the study has none",
                ));
            }
            Goal::Swirl(to)
        }
        FlowSought::Unevenness => {
            let to = of_ends(&|_, p| matches!(p, Passes::Open(_)));
            if to.is_empty() {
                return Err(refused(
                    "how evenly the fluid leaves is told of the open ends: the study has none",
                ));
            }
            Goal::Unevenness(to)
        }
        FlowSought::VolumeFlow(end) => match of_ends(&|e, _| e == end)[..] {
            [one] => Goal::VolumeFlow(one),
            _ => {
                return Err(refused(
                    "the end whose flow is looked at has to be one opening",
                ))
            }
        },
    })
}

fn frozen(case: &FlowCase, sought: FlowSought) -> Vec<String> {
    let mut out = vec![
        "Which cells there are stays as it is: with a wall that has really moved the result \
         can change by some per cent more or less than told here, the less the smaller the cells"
            .to_owned(),
    ];
    if !matches!(case.place, FluidPlace::Around(_)) {
        out.push("Inlets and openings stay where they are".to_owned());
    }
    if !case.zones.is_empty() {
        out.push(
            "Filters, fans, heaters and the space that turns with a wheel stay where they are"
                .to_owned(),
        );
    }
    if sought.is_of_heat() {
        out.push(
            "Heat that is given enters each square millimetre as before: a larger wall takes in \
             more. A temperature that differs along a wall goes with the wall"
                .to_owned(),
        );
    }
    out
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bars among walls and solids: their model, the places of their ends on
//! what they stand on, and what each carries (`thin/mixed`).

use super::build;
use super::places::Line;
use super::{BarPart, BarShape, FlatEnds};
use crate::thin::answers::Held;
use crate::thin::several::Weld;
use crate::AnalysisError;
use glam::DVec3;
use kangal_geom::brep::FaceId;
use kangal_shell::pipe::PipeWall;
use kangal_shell::{BeamForces, Load, Model};
use std::ops::Range;

/// Bars joined with each other.
pub(in crate::thin) struct Bars {
    pub model: Model,
    pub loads: Vec<Load>,
    /// Of each restraint.
    pub held: Vec<Vec<Held>>,
    /// The beams of each bar, from its first end to the second.
    pub beams: Vec<Range<usize>>,
    /// Of each beam, where it is a pipe that is bent or under pressure.
    pub walls: Vec<Option<PipeWall>>,
    pub notes: Vec<String>,
}

pub(in crate::thin) fn bars(parts: &[BarPart], welds: &[Weld]) -> Result<Bars, AnalysisError> {
    bars_and_ropes(parts, welds, &[])
}

/// `ropes`: which of them only pull; none when it is empty.
pub(in crate::thin) fn bars_and_ropes(
    parts: &[BarPart],
    welds: &[Weld],
    ropes: &[bool],
) -> Result<Bars, AnalysisError> {
    let own = build::build(parts, welds, &FlatEnds::Clamped.into(), ropes)?;
    let mut notes = own.notes;
    notes.extend(own.stiff);
    Ok(Bars {
        model: own.model,
        loads: own.loads,
        held: own.held,
        beams: own.beams,
        walls: own.walls,
        notes,
    })
}

/// Faces of a bar in small pieces: where each is and its area.
pub(in crate::thin) fn pieces(shape: &BarShape, faces: &[FaceId]) -> Vec<(DVec3, f64)> {
    let line = Line::new(shape, 0, &[]);
    let spots = line.spots(shape, faces).into_iter();
    spots.map(|s| (s.at, s.area)).collect()
}

/// What a bar carries where its stress is largest.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BarMost {
    /// From its first end, mm.
    pub x: f64,
    pub tension: f64,
    /// N·mm, of both principal axes together.
    pub moment: f64,
    pub torque: f64,
    /// With the shear, MPa.
    pub von_mises: f64,
}

/// `forces` and `walls`: of all beams.
pub(in crate::thin) fn most(
    model: &Model,
    own: Range<usize>,
    (forces, walls): (&[BeamForces], &[Option<PipeWall>]),
) -> BarMost {
    let mut out = BarMost::default();
    let mut from = 0.0;
    for n in own {
        let [a, b] = model.beams[n].ends.map(|p| model.points[p as usize]);
        let length = a.distance(b);
        let f = &forces[n];
        let section = &model.bars[model.beams[n].bar].section;
        for t in [0.0, 0.5, 1.0] {
            let von_mises = match &walls[n] {
                Some(wall) => wall.von_mises(section, f, t),
                None => f.von_mises(section, t),
            };
            if von_mises >= out.von_mises {
                let [one, two] = f.moment(t);
                out = BarMost {
                    x: from + t * length,
                    tension: f.tension,
                    moment: one.hypot(two),
                    torque: f.torque_at(t),
                    von_mises,
                };
            }
        }
        from += length;
    }
    out
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! Round pipes in a frame: the pressure inside them, and the stress in their
//! walls, in bends too (docs/design/frame-case.md, "Pipes and bends").

use super::places::Line;
use super::{BarPart, Pipes};
use crate::compute::largest;
use crate::{Action, AnalysisError, Load, StaticResult};
use glam::DVec3;
use kangal_geom::brep::FaceId;
use kangal_shell::pipe::{Bend, Pipe, PipeWall};
use kangal_shell::view::BeamSkin;
use kangal_shell::{Bar, BeamForces, Load as Own, Model, Place};
use std::ops::Range;

/// A bend as it was computed.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Bent {
    /// The bar it is part of.
    pub bar: usize,
    pub beams: Range<usize>,
    pub bend: Bend,
    /// How many times it turns as much as a straight pipe.
    pub soft: f64,
}

/// What a bend carries where its stress is largest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BendResult {
    /// Which of the bars it is part of.
    pub bar: usize,
    /// Of its line, mm, and the angle it goes around, radians.
    pub radius: f64,
    pub angle: f64,
    /// How many times it turns as much as a straight pipe of its length.
    pub soft: f64,
    /// N·mm, in its plane and across it together.
    pub moment: f64,
    /// Of von Mises, MPa, and over that of a straight pipe under the same forces
    /// and without pressure.
    pub von_mises: f64,
    pub times: f64,
}

/// The pressure in the pipe `part` is: the sum of those on a face of its bore, MPa.
pub(super) fn pressure_in(part: &BarPart) -> f64 {
    let Some(tube) = &part.shape.tube else {
        return 0.0;
    };
    let on = |face: &FaceId| -> f64 {
        let own = part.loads.iter().filter(|l| l.faces.contains(face));
        own.map(|l| match l.action {
            Action::Pressure(p) => p,
            _ => 0.0,
        })
        .sum()
    };
    let all = tube.bore.iter().map(on);
    all.reduce(|a, b| if b.abs() > a.abs() { b } else { a })
        .unwrap_or(0.0)
}

/// The load without the faces of the bore when it is a pressure: what it does there
/// is that of a pipe under pressure. `None`: nothing is left of it.
pub(super) fn beside_bore(part: &BarPart, load: &Load) -> Option<Load> {
    let (Some(tube), Action::Pressure(_)) = (&part.shape.tube, load.action) else {
        return Some(load.clone());
    };
    let mut out = load.clone();
    out.faces.retain(|f| !tube.bore.contains(f));
    (!out.faces.is_empty()).then_some(out)
}

/// The wall of each stretch of a pipe; one that is none for another bar.
pub(super) fn walls(part: &BarPart, pressure: f64, pipes: &Pipes) -> Vec<Option<PipeWall>> {
    let Some(run) = &part.shape.run else {
        return vec![None];
    };
    let of = |stretch: &super::stretch::Stretch| {
        let tube = part.shape.tube.as_ref()?;
        let pipe = Pipe {
            outer: tube.outer,
            inner: tube.inner,
            young: part.material.young,
            poisson: part.material.poisson,
            pressure,
        };
        let bend = stretch.turn.and_then(|turn| {
            let bend = Bend {
                radius: stretch.radius()?,
                angle: turn.angle,
            };
            Some((bend, pipe.oval(bend, pipes.stiffened)))
        });
        // A straight pipe without pressure is a bar like any other.
        (bend.is_some() || pressure != 0.0).then_some(PipeWall { pipe, bend })
    };
    run.0.iter().map(of).collect()
}

/// `bar` as a stretch with this wall.
pub(super) fn as_stretch(bar: &Bar, wall: &PipeWall) -> Bar {
    let soft = wall
        .bend
        .map_or(1.0, |(bend, oval)| wall.pipe.softness(bend, &oval));
    Bar {
        soft,
        ..bar.clone()
    }
}

/// What is inside pushes against what closes a pipe and around each bend: a push on
/// both ends of every beam, which cancels where the pipe goes straight on. An end
/// that is `open` gets none.
pub(super) fn pushes(line: &Line, push: f64, open: [bool; 2], out: &mut Vec<Own>) {
    let points: Vec<DVec3> = line.points().collect();
    let last = points.len() - 1;
    for (k, ends) in points.windows(2).enumerate() {
        let along = (ends[1] - ends[0]).normalize();
        for (n, way) in [(k, -along), (k + 1, along)] {
            if (n == 0 && open[0]) || (n == last && open[1]) {
                continue;
            }
            out.push(Own::Force {
                place: Place::Point(line.first + n as u32),
                force: way * push,
                moment: DVec3::ZERO,
            });
        }
    }
}

/// A clamp nearer to a bend than this many radii of the pipe keeps it round.
const NEAR: f64 = 5.0;

/// What to say of a bend beside a clamped end: how stiff that makes it is not known.
pub(super) fn near_a_clamp(part: &BarPart, walls: &[Option<PipeWall>]) -> Option<String> {
    let way = &part.shape.run.as_ref()?.0;
    let held = |end: usize| {
        let own = &part.shape.end_faces[end];
        (part.restraints.iter())
            .filter(|r| r.hold == crate::Hold::Clamp)
            .any(|r| r.faces.iter().any(|f| own.contains(f)))
    };
    let middle = part
        .shape
        .tube
        .as_ref()
        .map(|t| 0.5 * (t.outer + t.inner))?;
    let is_bent = |k: usize| walls[k].is_some_and(|w| w.bend.is_some());
    let beside = |mut order: Box<dyn Iterator<Item = usize>>| {
        let mut far = 0.0;
        order
            .find(|k| {
                let found = is_bent(*k);
                if !found {
                    far += way[*k].length();
                }
                found
            })
            .is_some_and(|_| far < NEAR * middle)
    };
    let count = way.len();
    let near =
        (held(0) && beside(Box::new(0..count))) || (held(1) && beside(Box::new((0..count).rev())));
    near.then(|| {
        format!(
            "{}: a clamp nearer than {NEAR} pipe radii keeps a bend rounder and stiffer than \
             computed; the forces lie between these and those of a bend as stiff as a straight pipe",
            part.name
        )
    })
}

/// Pressure in a pipe that is bent far or in a rope is refused.
pub(super) fn refuse_far(parts: &[BarPart]) -> Result<(), AnalysisError> {
    match parts.iter().find(|p| pressure_in(p) != 0.0) {
        Some(part) => Err(super::build::named(
            part.name,
            "pressure inside a pipe is not followed as it bends far: switch Bends Far off",
        )),
        None => Ok(()),
    }
}

/// The bends where their stress is largest.
pub(super) fn bends(
    model: &Model,
    forces: &[BeamForces],
    walls: &[Option<PipeWall>],
    all: &[Bent],
) -> Vec<BendResult> {
    let one = |own: &Bent| {
        let mut out = BendResult {
            bar: own.bar,
            radius: own.bend.radius,
            angle: own.bend.angle,
            soft: own.soft,
            moment: 0.0,
            von_mises: 0.0,
            times: 1.0,
        };
        for n in own.beams.clone() {
            let Some(wall) = &walls[n] else { continue };
            let section = &model.bars[model.beams[n].bar].section;
            for t in [0.0, 0.5, 1.0] {
                let von_mises = wall.von_mises(section, &forces[n], t);
                if von_mises >= out.von_mises {
                    let [one, two] = forces[n].moment(t);
                    let plain = forces[n].von_mises(section, t);
                    out.moment = one.hypot(two);
                    out.von_mises = von_mises;
                    out.times = von_mises / plain.max(f64::MIN_POSITIVE);
                }
            }
        }
        out
    };
    all.iter().map(one).collect()
}

/// Puts the stress in the walls of pipes on the skin, which has that of plain beams.
pub(in crate::thin) fn on_skin(
    model: &Model,
    forces: &[BeamForces],
    walls: &[Option<PipeWall>],
    skin: &BeamSkin,
    field: &mut StaticResult,
) {
    for (i, (x, beam)) in skin.points.iter().zip(&skin.beams).enumerate() {
        let n = *beam as usize;
        let Some(wall) = &walls[n] else { continue };
        let beam = &model.beams[n];
        let [a, b] = beam.ends.map(|p| model.points[p as usize]);
        let length = a.distance(b);
        let along = (b - a) / length;
        // The axes of the section as the beam lays them.
        let z = (beam.up - along * along.dot(beam.up)).try_normalize();
        let z = z.unwrap_or_else(|| along.any_orthonormal_vector());
        let y = z.cross(along);
        let t = ((*x - a).dot(along) / length).clamp(0.0, 1.0);
        let arm = (*x - a).reject_from_normalized(along);
        let outward = arm.normalize_or_zero();
        let around = outward.dot(z).atan2(outward.dot(y));
        let outside = arm.length() > wall.pipe.middle();
        let section = &model.bars[beam.bar].section;
        let s = wall.stress(section, &forces[n], t, around, outside);
        let ring = along.cross(outward);
        let tensor = |p: DVec3, q: DVec3| {
            [
                p.x * q.x,
                p.y * q.y,
                p.z * q.z,
                0.5 * (p.y * q.z + p.z * q.y),
                0.5 * (p.x * q.z + p.z * q.x),
                0.5 * (p.x * q.y + p.y * q.x),
            ]
        };
        let [l, h, m] = [
            tensor(along, along),
            tensor(ring, ring),
            tensor(along, ring),
        ];
        for (k, out) in field.stress[i].iter_mut().enumerate() {
            *out = l[k] * s.along + h[k] * s.hoop + 2.0 * m[k] * s.shear;
        }
        field.von_mises[i] = s.von_mises();
    }
    if walls.iter().any(Option::is_some) {
        field.max_von_mises = largest(&field.nodes, field.von_mises.iter().copied());
    }
}

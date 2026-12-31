// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bars, their joints, restraints and loads as one model of beams.
//!
//! Where two bars are bonded (`joints.rs`) they are joined stiffly, and the way between
//! their lines is a stiff arm; ends that are let go (`hinges.rs`) have a point of their
//! own between the bar and what joins or holds it.

use super::ground::{self, InGround};
use super::hinges::{let_go, refuse_spinning, settle, Loose};
use super::joints::{joints, Groups};
use super::pipes::{self, Bent};
use super::places::{Line, Spot};
use super::{corners, rope};
use super::{Asked, BarPart, BarShape, FlatEnds};
use crate::compute::{check_hold, check_material};
use crate::frequency::TONNE_PER_MM3;
use crate::thin::answers::{Before, Held};
use crate::thin::several::Weld;
use crate::{Action, AnalysisError, Hold, Load};
use glam::{DMat3, DVec3};
use kangal_geom::brep::FaceId;
use kangal_shell::pipe::PipeWall;
use kangal_shell::{
    Bar, Beam, Load as Own, Model, Place, Ply, Rail, Spring, Warp, TURN_X, TURN_Y, TURN_Z, X, Y, Z,
};
use std::ops::Range;

/// A bar shorter than so many times its width is told of.
const SHORT: f64 = 3.0;
/// Radius of a bend over the height of the section: above the first the stress is that of
/// a straight bar, below the second it is no bar.
const GENTLE: f64 = 20.0;
const SHARP: f64 = 1.5;

/// All bars as one model.
pub(super) struct Built {
    pub model: Model,
    pub loads: Vec<Own>,
    /// Of each restraint.
    pub held: Vec<Vec<Held>>,
    /// The beams of each bar.
    pub beams: Vec<Range<usize>>,
    /// Of each beam, where it is a pipe that is bent or under pressure.
    pub walls: Vec<Option<PipeWall>>,
    pub bends: Vec<Bent>,
    /// Soil that follows a curve.
    pub ground: Vec<InGround>,
    /// What to say of corners of pipes that are taken as stiff.
    pub stiff: Option<String>,
    pub notes: Vec<String>,
}

pub(super) fn named(name: &str, why: impl std::fmt::Display) -> AnalysisError {
    AnalysisError::Condition(format!("{name}: {why}"))
}

/// Holds the point `p` at the end of a bar as `hold` holds the face it stands
/// for, with the normal `n`.
fn at_end(model: &mut Model, p: u32, hold: Hold, n: DVec3) -> Result<(), &'static str> {
    let place = Place::Point(p);
    let mut rail = |turn: bool, direction: DVec3, value: f64| {
        model.rails.push(Rail {
            place,
            turn,
            direction,
            value,
        });
    };
    let one = n.any_orthonormal_vector();
    let in_face = [one, n.cross(one)];
    match hold {
        Hold::Clamp => model.hold(p, &[X, Y, Z, TURN_X, TURN_Y, TURN_Z]),
        Hold::Slide => {
            rail(false, n, 0.0);
            in_face.into_iter().for_each(|d| rail(true, d, 0.0));
        }
        Hold::Directions { axes, values } => {
            let directions = axes
                .at(model.points[p as usize])
                .ok_or("a restraint around an axis has its middle on that axis")?;
            for (d, value) in directions.into_iter().zip(values) {
                let Some(value) = value else {
                    continue;
                };
                rail(false, d, value);
                // `d · (θ × r) = 0` for every `r` in the face.
                let turns = in_face.map(|r| r.cross(d));
                for turn in turns.into_iter().filter(|t| t.length() > 1e-3) {
                    rail(true, turn.normalize(), 0.0);
                }
            }
        }
        Hold::Carried => return Err("motions out of another study need the whole body"),
        // Springs, below; a support that only presses was refused before.
        Hold::Elastic { .. } | Hold::Resting { .. } => {}
    }
    Ok(())
}

/// The springs of a bed under pieces of faces.
/// `on`: the point that carries them all, with its place; `None`: those of the line.
fn bed(
    line: &Line,
    spots: &[Spot],
    [across, along]: [f64; 2],
    on: Option<(u32, DVec3)>,
) -> Vec<Spring> {
    let one = |s: &Spot| {
        let (points, arm) = match on {
            Some((point, at)) => ([(point, 1.0), (point, 0.0)], s.at - at),
            None => line.between(s.at),
        };
        let n = s.normal;
        let square = DMat3::from_cols(n * n.x, n * n.y, n * n.z);
        Spring {
            of: points.into_iter().filter(|p| p.1 > 0.0).collect(),
            arm,
            stiffness: (square * (across - along) + DMat3::IDENTITY * along) * s.area,
        }
    };
    spots.iter().map(one).collect()
}

/// Puts one load of a bar on its points and beams.
fn load(
    part: &BarPart,
    line: &Line,
    load: &Load,
    (model, beams): (&Model, Range<usize>),
    out: &mut Vec<Own>,
) -> Result<(), AnalysisError> {
    let mass = |density: f64, beam: usize| {
        density * TONNE_PER_MM3 * model.bars[model.beams[beam].bar].section.area
    };
    let spots = || line.spots(part.shape, &load.faces);
    let whole = |spots: &[Spot]| -> Result<f64, AnalysisError> {
        let area: f64 = spots.iter().map(|s| s.area).sum();
        match area > 0.0 {
            true => Ok(area),
            false => Err(AnalysisError::BadInput("a load has no face")),
        }
    };
    match load.action {
        Action::Pressure(p) => {
            for s in spots() {
                line.push(s.at, s.normal * (-p * s.area), DVec3::ZERO, out);
            }
        }
        Action::Along {
            pressure,
            along,
            projected,
        } => {
            let along = along.normalize_or_zero();
            for s in spots() {
                let seen = match projected {
                    true => (-s.normal.dot(along)).max(0.0),
                    false => 1.0,
                };
                line.push(s.at, along * (pressure * s.area * seen), DVec3::ZERO, out);
            }
        }
        Action::NormalForce(f) => {
            let spots = spots();
            let p = f / whole(&spots)?;
            for s in &spots {
                line.push(s.at, s.normal * (-p * s.area), DVec3::ZERO, out);
            }
        }
        Action::Force(f) => {
            let spots = spots();
            let by = f / whole(&spots)?;
            for s in &spots {
                line.push(s.at, by * s.area, DVec3::ZERO, out);
            }
        }
        Action::Remote {
            force, moment, at, ..
        } => {
            let spots = spots();
            let area = whole(&spots)?;
            let middle: DVec3 = spots.iter().map(|s| s.at * (s.area / area)).sum();
            let moment = moment + (at.unwrap_or(middle) - middle).cross(force);
            for s in &spots {
                line.push(s.at, force * (s.area / area), DVec3::ZERO, out);
            }
            line.push(middle, DVec3::ZERO, moment, out);
        }
        Action::Liquid {
            surface,
            down,
            density,
            pull,
        } => {
            let down = down.normalize();
            let weight = density * TONNE_PER_MM3 * pull;
            for s in spots() {
                let p = weight * (s.at - surface).dot(down).max(0.0);
                line.push(s.at, s.normal * (-p * s.area), DVec3::ZERO, out);
            }
        }
        Action::Gravity { pull, density } => out.extend(beams.map(|beam| Own::OnBeam {
            beam,
            force: pull * mass(density, beam),
        })),
        Action::Spin {
            point,
            direction,
            speed,
            spin_up,
            density,
        } => {
            let axis = direction.normalize();
            let points: Vec<DVec3> = line.points().collect();
            for (beam, ends) in beams.zip(points.windows(2)) {
                let x = 0.5 * (ends[0] + ends[1]) - point;
                let arm = x - axis * x.dot(axis);
                let pull = arm * (speed * speed) - axis.cross(arm) * spin_up;
                out.push(Own::OnBeam {
                    beam,
                    force: pull * mass(density, beam),
                });
            }
        }
        Action::Bearing { .. } => {
            return Err(named(
                part.name,
                "a bar has no hole for a bearing load: use a force or a remote load",
            ))
        }
        // Of the whole bar, in `build`.
        Action::Heat { .. } => {}
    }
    Ok(())
}

/// The end a restraint on `faces` holds; every face must belong to one.
fn held_ends(part: &BarPart, faces: &[FaceId]) -> Result<Vec<usize>, AnalysisError> {
    let end = |f: &FaceId| (0..2).find(|k| part.shape.end_faces[*k].contains(f));
    let mut out = Vec::new();
    for f in faces {
        let end = end(f).ok_or_else(|| {
            named(
                part.name,
                "a restraint is on a side of the bar: hold it at an end, or let the side lie on \
                 an elastic support",
            )
        })?;
        if !out.contains(&end) {
            out.push(end);
        }
    }
    Ok(out)
}

/// What the beams of a bar are made of, with their bends, and for each piece of its line
/// which of them it takes; the first gets the number `first`.
fn bars(
    part: &BarPart,
    ply: &Ply,
    free: f64,
    first: usize,
) -> Result<(Vec<Bar>, Vec<usize>), AnalysisError> {
    let way = &part.shape.way;
    let one = |section| Bar {
        free,
        ..Bar::new(section, ply)
    };
    let mut out: Vec<Bar> = way.sections.iter().cloned().map(one).collect();
    let mut of: Vec<usize> = (0..way.ups.len())
        .map(|k| first + k.min(out.len() - 1))
        .collect();
    // The bends of round pipes go oval, which `pipes.rs` knows.
    let bends = match part.shape.run {
        Some(_) => &[][..],
        None => way.bends.as_slice(),
    };
    for (k, (toward, radius)) in bends.iter().enumerate() {
        let section = &way.sections[k.min(way.sections.len() - 1)];
        let along = way.points[k + 1] - way.points[k];
        let [y, z] = super::cut::axes(along.normalize(), way.ups[k]);
        let toward = [toward.dot(y), toward.dot(z)];
        let size = toward[0].hypot(toward[1]);
        if size < 0.5 {
            continue;
        }
        let toward = toward.map(|v| v / size);
        let [with, against] = section.reach(toward);
        if *radius > GENTLE * (with + against) {
            continue;
        }
        let bent = match *radius > SHARP * (with + against) {
            true => section.clone().bent(toward, *radius).ok(),
            false => None,
        };
        let bent = bent.ok_or_else(|| {
            named(
                part.name,
                "it is bent more sharply than one and a half times its height: that is no bar",
            )
        })?;
        of[k] = first + out.len();
        out.push(one(bent));
    }
    Ok((out, of))
}

/// Does an open section change along the bar, or go round a bend? Beams do not know how
/// it warps there.
pub(super) fn warps_unevenly(shape: &BarShape) -> bool {
    !shape.is_even() && shape.way.sections.iter().any(|s| s.warping > 0.0)
}

pub(super) fn build(
    parts: &[BarPart],
    welds: &[Weld],
    how: &Asked,
    ropes: &[bool],
) -> Result<Built, AnalysisError> {
    if parts.is_empty() {
        return Err(AnalysisError::BadInput("there is no bar"));
    }
    let is_rope = |n: usize| ropes.get(n).copied().unwrap_or(false);
    for (n, part) in parts.iter().enumerate().filter(|(n, _)| is_rope(*n)) {
        rope::check(part).map_err(|why| named(parts[n].name, why))?;
    }
    let flat = how.flat;
    let (shapes, stiff) = corners::rounded(parts, welds, how.pipes.bent)?;
    let bent: Vec<BarPart> = (parts.iter().zip(&shapes))
        .map(|(part, shape)| BarPart {
            shape,
            ..part.clone()
        })
        .collect();
    let parts = bent.as_slice();
    let joints = joints(parts, welds)?;
    let (mut walls, mut bends, mut soil) = (Vec::new(), Vec::new(), Vec::new());
    let mut pushes = Vec::new();
    let mut model = Model::default();
    let mut lines = Vec::with_capacity(parts.len());
    let mut out_beams = Vec::with_capacity(parts.len());
    let mut notes = Vec::new();
    let mut warm = false;
    let mut loose: Vec<Loose> = Vec::new();
    let mut ways = Vec::with_capacity(parts.len());
    // Is a bar held or joined between its ends?
    let mut joined = vec![false; parts.len()];
    for (n, part) in parts.iter().enumerate() {
        check_material(part.material).map_err(|e| named(part.name, e))?;
        let own = joints
            .iter()
            .flat_map(|j| [0, 1].map(|k| (j.bars[k], j.at[k], j.ends[k])));
        let own: Vec<_> = own.filter(|j| j.0 == n).collect();
        joined[n] = own.iter().any(|j| j.2.is_none());
        let joins: Vec<f64> = own.into_iter().map(|j| j.1).collect();
        let first = model.points.len() as u32;
        let grounds = || how.ground.iter().filter(|g| g.bar == n);
        let finest = grounds()
            .map(|g| ground::finest(part.shape, part.material.young, g))
            .reduce(f64::min);
        let line = match finest {
            _ if is_rope(n) => Line::rope(part.shape, first, &joins),
            Some(finest) => Line::fine(part.shape, first, &joins, finest),
            None => Line::new(part.shape, first, &joins),
        };
        model.points.extend(line.points());
        let ply = Ply::even(
            part.material.young,
            part.material.poisson,
            part.density * TONNE_PER_MM3,
        );
        let mut free = 0.0;
        for l in &part.loads {
            if !l.action.is_usable() {
                return Err(AnalysisError::BadInput("the value of a load"));
            }
            if let Action::Heat { rise, expansion } = l.action {
                free += rise * expansion;
                warm = true;
            }
        }
        let pressure = pipes::pressure_in(part);
        let of_stretch = pipes::walls(part, pressure, &how.pipes);
        let mut inner = 0.0;
        if let Some(wall) = of_stretch
            .iter()
            .flatten()
            .next()
            .filter(|_| pressure != 0.0)
        {
            free += wall.pipe.free();
            inner = wall.pipe.push();
            warm = true;
            let is_open = |end: f64| how.pipes.open && !joins.contains(&end);
            let open = [is_open(0.0), is_open(1.0)];
            pipes::pushes(&line, inner, open, &mut pushes);
        }
        for ground in grounds() {
            let is_wrong = match is_rope(n) {
                true => Err("a rope does not lie in the ground"),
                false => ground::check(ground),
            };
            is_wrong.map_err(|why| named(part.name, why))?;
            ground::beside(&line, part, (ground, &joins), &mut model, &mut soil)
                .map_err(|why| named(part.name, why))?;
        }
        let (mut own, mut of) = bars(part, &ply, free, model.bars.len())?;
        for bar in &mut own {
            bar.inner = inner;
        }
        // The stretch of a pipe each piece of its line is on; a bend is a bar of its own.
        let on_run = part.shape.run.as_ref().map(|run| run.stretches());
        let on_run = on_run.unwrap_or_else(|| vec![0; of.len()]);
        for (k, wall) in of_stretch.iter().enumerate() {
            if let Some(wall) = wall.as_ref().filter(|w| w.bend.is_some()) {
                let bar = model.bars.len() + own.len();
                own.push(pipes::as_stretch(&own[0], wall));
                let mine = of.iter_mut().zip(&on_run).filter(|(_, on)| **on == k);
                mine.for_each(|(of, _)| *of = bar);
            }
        }
        model.bars.extend(own);
        let last = line.beams() - 1;
        let points: Vec<DVec3> = line.points().collect();
        let way = [
            (points[1] - points[0]).normalize(),
            (points[last + 1] - points[last]).normalize(),
        ];
        let ends = [line.first, line.first + last as u32 + 1];
        let before = loose.len();
        let_go(
            &mut model,
            part,
            n,
            [(ends[0], way[0]), (ends[1], way[1])],
            &mut loose,
        )?;
        ways.push(way);
        let is_loose = |end: usize| loose[before..].iter().any(|l| l.end == end);
        let is_flat = |end: usize| match flat {
            FlatEnds::Nowhere => false,
            FlatEnds::All => true,
            FlatEnds::Clamped => {
                !is_loose(end)
                    && (part.restraints.iter())
                        .filter(|r| r.hold == Hold::Clamp)
                        .flat_map(|r| &r.faces)
                        .any(|f| part.shape.end_faces[end].contains(f))
            }
        };
        let first = model.beams.len();
        let warp = |end: usize| if is_flat(end) { Warp::Flat } else { Warp::Free };
        let on: Vec<usize> = line.pieces.iter().map(|p| on_run[*p]).collect();
        for (k, own) in of_stretch.iter().enumerate() {
            let Some((bend, _)) = own.as_ref().and_then(|w| w.bend) else {
                continue;
            };
            let from = on.iter().position(|s| *s == k).unwrap_or(0);
            let count = on.iter().filter(|s| **s == k).count();
            bends.push(Bent {
                bar: n,
                beams: first + from..first + from + count,
                bend,
                soft: model.bars[of[line.pieces[from]]].soft,
            });
        }
        notes.extend(pipes::near_a_clamp(part, &of_stretch));
        walls.extend(on.iter().map(|s| of_stretch[*s]));
        let uneven = warps_unevenly(part.shape);
        let side = |at_end: bool, end: usize| match (uneven, at_end) {
            (true, _) => Warp::Free,
            (false, true) => warp(end),
            (false, false) => Warp::On,
        };
        model.beams.extend((0..=last).map(|k| Beam {
            ends: [line.first + k as u32, line.first + k as u32 + 1],
            bar: of[line.pieces[k]],
            up: part.shape.way.ups[line.pieces[k]],
            offset: part.shape.offset,
            warp: [side(k == 0, 0), side(k == last, 1)],
        }));
        out_beams.push(first..model.beams.len());
        lines.push(line);
        let is_short = part.shape.length() < SHORT * part.shape.width();
        if part.shape.is_even() && !is_rope(n) && is_short {
            notes.push(format!(
                "{} is short for its width: the ends of a beam are not what a solid does there",
                part.name
            ));
        }
        notes.extend(
            part.shape
                .notes
                .iter()
                .map(|w| format!("{}: {w}", part.name)),
        );
    }

    // What joins and holds an end: its own point, or that beside its hinge.
    let end_point = |bar: usize, end: usize| {
        let own = loose.iter().find(|l| l.bar == bar && l.end == end);
        own.map_or_else(|| lines[bar].nearest(end as f64), |l| l.point)
    };
    let mut groups = Groups::new(model.points.len());
    for l in &loose {
        // It follows its hinge, so it cannot follow a joint on the side of the bar.
        groups.held[lines[l.bar].nearest(l.end as f64) as usize] = true;
    }
    let count = parts[0].restraints.len();
    let mut held = vec![Vec::new(); count];
    let mut loads = pushes;
    for (n, ((part, line), beams)) in parts.iter().zip(&lines).zip(&out_beams).enumerate() {
        for (r, held) in part.restraints.iter().zip(&mut held) {
            if r.faces.is_empty() {
                continue;
            }
            check_hold(r.hold)?;
            if let Hold::Elastic { across, along } = r.hold {
                let first = model.springs.len();
                let mut sides = r.faces.clone();
                for l in loose.iter().filter(|l| l.bar == n) {
                    let own = &part.shape.end_faces[l.end];
                    let faces: Vec<FaceId> = (sides.iter().copied())
                        .filter(|f| own.contains(f))
                        .collect();
                    sides.retain(|f| !own.contains(f));
                    let spots = line.spots(part.shape, &faces);
                    let on = (l.point, model.points[l.point as usize]);
                    model
                        .springs
                        .extend(bed(line, &spots, [across, along], Some(on)));
                }
                let spots = line.spots(part.shape, &sides);
                model
                    .springs
                    .extend(bed(line, &spots, [across, along], None));
                joined[n] |= !spots.is_empty();
                held.push(Held {
                    springs: first..model.springs.len(),
                    ..Held::default()
                });
                continue;
            }
            if let Hold::Resting { .. } = r.hold {
                return Err(crate::thin::holds::presses_only());
            }
            for end in held_ends(part, &r.faces)? {
                let p = end_point(n, end);
                let plane = part.solid.faces[part.shape.end_faces[end][0]].plane();
                let normal = plane.map_or(ways[n][end], |p| p.x.cross(p.y));
                let before = Before::of(&model);
                at_end(&mut model, p, r.hold, normal).map_err(|why| named(part.name, why))?;
                groups.clamped[p as usize] |= r.hold == Hold::Clamp;
                groups.held[p as usize] = true;
                let mut own = Held::default();
                own.grip(&model, before, Place::Point(p));
                held.push(own);
            }
        }
        for l in &part.loads {
            let Some(l) = pipes::beside_bore(part, l) else {
                continue;
            };
            let first = loads.len();
            load(part, line, &l, (&model, beams.clone()), &mut loads)?;
            if is_rope(n) {
                rope::bends_freely(&mut loads[first..]);
            }
        }
        for waves in &part.waves {
            if is_rope(n) {
                return Err(named(
                    part.name,
                    "what waves do to a rope is not known here: take it as a bar",
                ));
            }
            for (at, push) in waves.on(part)? {
                line.push(at, push, DVec3::ZERO, &mut loads);
            }
        }
    }
    if warm {
        loads.push(Own::Free(1.0));
    }
    for j in &joints {
        let [p, q] = [0, 1].map(|k| match j.ends[k] {
            Some(end) => end_point(j.bars[k], end),
            None => lines[j.bars[k]].nearest(j.at[k]),
        });
        model.links.extend(groups.join(p, q, j.name)?);
    }
    refuse_spinning(&model, parts, &loose, &ways, &joined)?;
    settle(&mut model, &groups, &loose)?;
    Ok(Built {
        model,
        loads,
        held,
        beams: out_beams,
        walls,
        bends,
        ground: soil,
        stiff,
        notes,
    })
}

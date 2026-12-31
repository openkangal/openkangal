// SPDX-License-Identifier: AGPL-3.0-or-later
//! The room of a flow whose walls stand elsewhere than they are drawn
//! (docs/design/flow-structure.md): bent bodies, whose skin is moved corner by corner, and
//! stiff ones, which are turned and shifted as a whole. The lines of the cells stay, so
//! that cells away from the walls are the same ones wherever those stand.

use super::case::{FlowCase, FluidPlace, Stirred, Warmth};
use super::compute::{told, FlowRoom, SEGMENTS};
use super::outcome::{moment, FlowOutcome};
use super::shuts::{is_shut, Seal, Shut, Shutting};
use super::skins::{walls_of, Rows, Skins};
use super::wet_skin::{missing, wet_skin, Wet};
use super::{remarks, skin, Moment, RoomError, PER_MM};
use crate::structure::BodyFace;
use crate::{AnalysisError, Watch};
use glam::DVec3;
use kangal_flow::{
    build, Case, Fineness, Flow, FlowError, Framed, Joined, Mesh, Nearest, Opening, Place, Pose,
    Posed, Region, Room, Start, Triangles, Turbulence, Walls,
};
use std::sync::Arc;

/// The displacement of a body (its number) at a place as drawn, both in mm.
pub(crate) type Displaced<'d> = dyn Fn(usize, DVec3) -> DVec3 + Sync + 'd;

/// Beside an opening the skin moves only in its plane, and as told again so many cells away.
const FREE_AFTER: f64 = 4.0;

pub(crate) struct MovedRoom<'a> {
    flow: FlowRoom<'a>,
    room: Room,
    fineness: Fineness,
    /// Of the walls as drawn, m.
    frame: (DVec3, DVec3),
    /// As drawn, divided finely enough to bend; those of `flow` stand where the walls do.
    drawn: Skins,
    /// Each body by itself, once stiff ones are moved.
    stiff: Vec<Arc<Joined>>,
    seals: Vec<Sealed>,
    /// The mesh the walls were last put into.
    pub mesh: Arc<Mesh>,
}

/// Nearer than this a face touches, m; and a wall lies before it when the way there leaves its
/// normal by no more than this, as a cosine.
const TOUCHES: f64 = 1e-9;
const BEFORE: f64 = 0.7;

/// Faces that shut a gap, with their skin alone.
struct Sealed {
    own: Seal,
    faces: Arc<Triangles>,
    shut: bool,
}

pub(crate) fn told_flow(e: FlowError) -> AnalysisError {
    told(RoomError::Flow(e))
}

fn refuse(why: &str) -> AnalysisError {
    AnalysisError::Condition(why.into())
}

/// Refuses what a flow with moving walls does not know.
fn check(case: &FlowCase) -> Result<(), AnalysisError> {
    let why = if case.place == FluidPlace::Body {
        "a body that is the fluid itself has no walls that could move: draw the walls"
    } else if case.gas.is_some() {
        "a gas that is pressed together is not computed with moving walls: only liquids and gases \
         well below the speed of sound are"
    } else if case.fire.is_some() || case.warmth != Warmth::None || case.carried.is_some() {
        "heat, flames and carried substances are not computed with moving walls"
    } else if case.air != super::air::RoomAir::default() {
        "gases that mix, the age of the air and how people feel are not computed with moving walls"
    } else if case.turbulence == Stirred::Frictionless {
        "walls that move push a flow by its friction too: without friction it is not computed with \
         them"
    } else if matches!(case.runs.eddies.by, Turbulence::Followed(_)) {
        "large eddies are not followed beside walls that move: choose equations of the turbulence"
    } else if case.runs.eddies.by == Turbulence::Stresses {
        "one equation for each stress is not computed with moving walls: choose other equations of \
         the turbulence"
    } else if !case.matter.is_even() {
        "with moving walls one fluid with even values is computed"
    } else if case.runs.eddies.turn != super::onset::LayersTurn::AtOnce {
        "where layers turn turbulent is not told on walls that move"
    } else if case.cells.section.is_some() || case.cells.follows.is_some() {
        "with moving walls the flow is computed in space and in cells that are given: not on a \
         section, nor in cells that follow it"
    } else if case.ice.is_some() {
        "ice is not computed with moving walls"
    } else if case.grains.is_some() || !case.zones.is_empty() {
        "grains and zones, such as filters, fans and the surroundings of a rotor, are not computed with \
         moving walls"
    } else {
        return Ok(());
    };
    Err(refuse(why))
}

impl<'a> MovedRoom<'a> {
    pub fn new(case: &'a FlowCase<'a>, watch: &mut Watch) -> Result<MovedRoom<'a>, AnalysisError> {
        check(case)?;
        let mut made = None;
        let flow = FlowRoom::with(case, watch, |walls, room, fine, stopped| {
            // The cells change with the walls, and flat ones cannot be carried over.
            let fine = Fineness {
                layers: None,
                ..fine.clone()
            };
            let region = build(walls, room, &fine, stopped);
            made = Some((room.clone(), fine, walls.bounds()));
            region
        })?;
        let (room, fineness, frame) = made.ok_or(AnalysisError::BadInput("the room"))?;
        Ok(MovedRoom {
            mesh: Arc::new(flow.region.mesh.clone()),
            drawn: flow.skins.clone(),
            flow,
            room,
            fineness,
            frame,
            stiff: Vec::new(),
            seals: Vec::new(),
        })
    }

    /// Of the cells near the walls, m.
    pub fn cell(&self) -> f64 {
        self.flow.fine.near / f64::from(1u32 << self.fineness.at_walls.min(16))
    }

    /// Lets the bodies stand as `by` says, and makes the cells for it.
    pub fn bend(&mut self, by: &Displaced, watch: &Watch) -> Result<(), AnalysisError> {
        let openings: Vec<Opening> = self.openings().to_vec();
        let reach = FREE_AFTER * self.flow.fine.near;
        // In m at a place in m.
        let moves = |body: usize, p: DVec3| {
            let mut u = by(body, p / PER_MM) * PER_MM;
            for o in &openings {
                let far = p - o.through;
                let along = far.dot(o.outward);
                let wide = (o.rim.iter().flatten())
                    .map(|r| r.distance(o.through))
                    .fold(0.0, kangal_field::larger);
                if (far - o.outward * along).length() < 2.0 * wide {
                    let part = (along.abs() / reach).min(1.0);
                    u -= o.outward * (u.dot(o.outward) * (1.0 - part));
                }
            }
            u
        };
        let mut all: Vec<Box<dyn Walls>> = Vec::new();
        let mut skins = self.drawn.clone();
        for (body, [nodes, triangles]) in self.drawn.of_bodies.iter().enumerate() {
            let own = &mut skins.nodes[nodes[0]..nodes[1]];
            for p in own.iter_mut() {
                *p += moves(body, *p * PER_MM) / PER_MM;
            }
            let points: Vec<DVec3> = own.iter().map(|p| *p * PER_MM).collect();
            let own = triangles[0]..triangles[1];
            let corners: Vec<[u32; 3]> = (self.drawn.triangles[own.clone()].iter())
                .map(|t| t.map(|n| n - nodes[0] as u32))
                .collect();
            let faces: Vec<u32> = (self.drawn.faces[own].iter())
                .filter_map(|f| self.flow.rows.wall(body, *f as usize))
                .collect();
            let made = Triangles::new(&points, &corners, &faces, false);
            all.push(Box::new(made.map_err(|e| told(e.into()))?));
        }
        // The rim goes with the wall around it, in the plane of the opening.
        let rims: Vec<Opening> = (openings.iter().zip(&self.flow.closed.openings))
            .map(|(o, shut)| {
                let body = self.body_of(shut.end, shut.face);
                let goes = |p: &DVec3| {
                    let u = moves(body, *p);
                    *p + u - o.outward * u.dot(o.outward)
                };
                let rim: Vec<Vec<DVec3>> = (o.rim.iter())
                    .map(|r| r.iter().map(goes).collect())
                    .collect();
                Opening {
                    through: goes(&o.through),
                    rim,
                    ..o.clone()
                }
            })
            .collect();
        self.put(Joined(all), rims, watch)?;
        self.flow.skins = skins;
        Ok(())
    }

    /// Lets faces of bodies that are posed shut the gap before them.
    pub fn seal(&mut self, seals: Vec<Seal>) -> Result<(), AnalysisError> {
        for own in seals {
            let solid = self.flow.case.bodies.get(own.body);
            let solid = solid.ok_or(AnalysisError::BadInput("a part that shuts"))?;
            if own.faces.is_empty() || !(own.gap > 0.0 && own.gap.is_finite()) {
                return Err(refuse("a part shuts with faces, at a gap above 0"));
            }
            let first = self.flow.rows.wall(own.body, 0).unwrap_or(0);
            let faces = skin(solid, SEGMENTS, first, |f| own.faces.contains(&f), false);
            self.seals.push(Sealed {
                faces: Arc::new(faces.map_err(told)?),
                own,
                shut: false,
            });
        }
        Ok(())
    }

    /// So many gaps are shut now.
    pub fn shut(&self) -> usize {
        self.seals.iter().filter(|s| s.shut).count()
    }

    /// Finds which gaps are shut where the bodies stand so, and what is around these.
    fn shutting(&mut self, poses: &[Pose]) -> Vec<Shutting> {
        let mut out = Vec::new();
        for s in &mut self.seals {
            let mut all: Vec<Box<dyn Walls>> = Vec::new();
            for (body, (walls, pose)) in self.stiff.iter().zip(poses).enumerate() {
                if body != s.own.body {
                    all.push(Box::new(Numbered {
                        walls: walls.clone(),
                        first: 0,
                        pose: *pose,
                    }));
                }
            }
            if all.is_empty() {
                continue;
            }
            let others = Joined(all);
            // The least way from the skin of the faces, whose triangles are no longer than a
            // cell, to what lies before them: the sides of a guide touch them all the time.
            let pose = poses[s.own.body];
            let [_, triangles] = self.drawn.of_bodies[s.own.body];
            let own = triangles[0]..triangles[1];
            let faces = self.drawn.triangles[own.clone()].iter();
            let faces = faces.zip(&self.drawn.faces[own]);
            let faces = faces.filter(|(_, f)| s.own.faces.contains(&(**f as usize)));
            let mut way = f64::INFINITY;
            for (t, _) in faces {
                let [a, b, c] = t.map(|n| self.drawn.nodes[n as usize] * PER_MM);
                let out = pose.turn * (b - a).cross(c - a).normalize_or_zero();
                let p = pose.place((a + b + c) / 3.0);
                let near = others.nearest(p);
                let toward = (near.point - p).normalize_or_zero();
                if near.distance <= TOUCHES || toward.dot(out).abs() > BEFORE {
                    way = way.min(near.distance);
                }
            }
            s.shut = is_shut(way, s.own.gap, s.shut);
            if s.shut {
                out.push(Shutting {
                    faces: Box::new(Standing {
                        walls: s.faces.clone(),
                        pose,
                    }),
                    others: Box::new(others),
                    gap: s.own.gap * PER_MM,
                });
            }
        }
        out
    }

    /// Lets each body stand in its pose, and makes the cells for it.
    pub fn pose(&mut self, poses: &[Pose], watch: &Watch) -> Result<(), AnalysisError> {
        if self.stiff.is_empty() {
            for solid in &self.flow.case.bodies {
                let own = walls_of(&[*solid], &Rows::new(&[*solid]), SEGMENTS).map_err(told)?;
                self.stiff.push(Arc::new(own));
            }
        }
        let mut all: Vec<Box<dyn Walls>> = Vec::new();
        for (body, (walls, pose)) in self.stiff.iter().zip(poses).enumerate() {
            all.push(Box::new(Numbered {
                walls: walls.clone(),
                first: self.flow.rows.wall(body, 0).unwrap_or(0),
                pose: *pose,
            }));
        }
        let openings = self.openings().to_vec();
        let seals = self.shutting(poses);
        match seals.is_empty() {
            true => self.put(Joined(all), openings, watch)?,
            false => self.put(
                Shut {
                    walls: Box::new(Joined(all)),
                    seals,
                },
                openings,
                watch,
            )?,
        }
        let drawn = self.drawn.of_bodies.iter().zip(poses);
        for ([nodes, _], pose) in drawn {
            let own = &self.drawn.nodes[nodes[0]..nodes[1]];
            for (p, was) in self.flow.skins.nodes[nodes[0]..].iter_mut().zip(own) {
                *p = pose.place(*was * PER_MM) / PER_MM;
            }
        }
        Ok(())
    }

    /// The skins as they stand, mm, and as they are drawn.
    pub fn skins(&self) -> &Skins {
        &self.flow.skins
    }

    pub fn drawn(&self) -> &Skins {
        &self.drawn
    }

    /// What the fluid touches of the skins of `bodies`, as they stand.
    pub fn wet_skin(&self, bodies: &[usize]) -> Vec<Wet> {
        let (skins, near) = ((&self.flow.skins, &self.flow.rows), self.flow.fine.near);
        wet_skin(skins, &*self.flow.walls, &self.mesh, near, bodies)
    }

    /// Which part of `skin`, that of `bodies`, the cells lack.
    pub fn missing(&self, skin: &[Wet], bodies: &[usize]) -> f64 {
        missing(skin, &self.mesh, &|p| self.whose(p), bodies)
    }

    pub fn notes(&self) -> &[String] {
        &self.flow.notes
    }

    fn body_of(&self, end: usize, face: usize) -> usize {
        let own = |f: &&BodyFace| f.face == face;
        let faces = &self.flow.case.ends[end].faces;
        faces.iter().find(own).map_or(0, |f| f.body)
    }

    fn openings(&self) -> &[Opening] {
        match &self.room {
            Room::Inside(o) | Room::Box { openings: o, .. } => o,
            Room::Around(a) => &a.openings,
        }
    }

    fn put(
        &mut self,
        walls: impl Walls + 'static,
        openings: Vec<Opening>,
        watch: &Watch,
    ) -> Result<(), AnalysisError> {
        let room = match &self.room {
            Room::Inside(_) => Room::Inside(openings),
            other => other.clone(),
        };
        let framed = Framed {
            walls: &walls,
            low: self.frame.0,
            high: self.frame.1,
        };
        let stopped = watch.stopped;
        let made: Region = build(&framed, &room, &self.fineness, &stopped).map_err(told_flow)?;
        if let Some(lost) = remarks::lost(&made, "A wall that has moved") {
            if !self.flow.notes.contains(&lost) {
                self.flow.notes.push(lost);
            }
        }
        self.mesh = Arc::new(made.mesh.clone());
        self.flow.region = made;
        self.flow.walls = Box::new(walls);
        Ok(())
    }

    /// The steady flow around the walls as they stand.
    pub fn steady(&self, from: Option<Start>, watch: &mut Watch) -> Result<Flow, AnalysisError> {
        self.flow.solve(None, from, watch)
    }

    /// What the solver of a flow over time takes.
    pub fn case(&self) -> Result<Case, AnalysisError> {
        self.flow.solver_case(None)
    }

    pub fn outcome(&self, flow: &Flow) -> FlowOutcome {
        self.flow.outcome(flow)
    }

    pub fn moment(&self, at: f64, flow: &Flow) -> Moment {
        moment(&self.flow, at, flow)
    }

    /// The body a piece of a wall belongs to.
    pub fn whose(&self, place: Place) -> Option<usize> {
        match place {
            Place::Wall(w) => Some(self.flow.rows.whose(w).0 as usize),
            _ => None,
        }
    }

    /// Loss of total pressure from the first opening fluid enters by to the first it leaves
    /// by, Pa, and what passes there, m³/s.
    pub fn passes(&self, flow: &Flow) -> Option<(f64, f64)> {
        let all = || {
            flow.openings
                .iter()
                .filter(|o| matches!(o.place, Place::Opening(_)))
        };
        let enters = all().find(|o| o.volume_flow > 0.0)?;
        let leaves = all().find(|o| o.volume_flow < 0.0)?;
        Some((
            enters.total_pressure - leaves.total_pressure,
            all().map(|o| o.volume_flow.max(0.0)).sum(),
        ))
    }
}

/// Some faces of a body in its pose.
struct Standing {
    walls: Arc<Triangles>,
    pose: Pose,
}

impl Walls for Standing {
    fn nearest(&self, p: DVec3) -> Nearest {
        let walls = &*self.walls;
        let pose = self.pose;
        Posed { walls, pose }.nearest(p)
    }

    fn bounds(&self) -> (DVec3, DVec3) {
        let walls = &*self.walls;
        let pose = self.pose;
        Posed { walls, pose }.bounds()
    }
}

/// A body on its own in its pose, its faces numbered as in the case.
struct Numbered {
    walls: Arc<Joined>,
    first: u32,
    pose: Pose,
}

impl Numbered {
    fn posed(&self) -> Posed<'_> {
        Posed {
            walls: &*self.walls,
            pose: self.pose,
        }
    }
}

impl Walls for Numbered {
    fn nearest(&self, p: DVec3) -> Nearest {
        let own = self.posed().nearest(p);
        Nearest {
            face: own.face + self.first,
            ..own
        }
    }

    fn bounds(&self) -> (DVec3, DVec3) {
        self.posed().bounds()
    }
}

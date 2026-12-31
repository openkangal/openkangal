// SPDX-License-Identifier: AGPL-3.0-or-later
//! The parts as walls for particles: their triangles, how they move, where
//! particles leave, and what is filled.

use super::places::{area_of, faces_of, middle, outwards, Face};
use super::{refuse, M, PA};
use crate::analysis::{Item, Load, Settings, GATE, MOVING, OUTLET};
use crate::analysis_symbols::axis_of;
use crate::engines::{BodyOf, Job};
use glam::DVec3;
use kangal_analysis::AnalysisError;
use kangal_particles::{refined, Hinge, Hollow, Motion, Pose, Room, Wall};
use std::collections::{BTreeSet, HashMap};

/// The walls have at most about so many triangles together.
const MOST_TRIANGLES: usize = 60_000;
/// A wall is told in pieces of this part of the size of all, unless asked
/// otherwise.
const TILE: f64 = 1.0 / 40.0;
/// Particles that are this part of the size of all beside the parts are gone.
const AROUND: f64 = 0.25;
/// So many moments of the way of a wall make the room.
const MOMENTS: usize = 24;

/// Where the triangles of a wall come from.
pub(in crate::forms) struct Origin {
    /// Its number among the bodies of the study.
    pub body: usize,
    /// By triangle.
    pub faces: Vec<u32>,
}

/// The loads both kinds have, and the parts as walls.
pub(in crate::forms) struct Scene {
    /// Those of a body stand together, in the order of the bodies.
    pub walls: Vec<Wall>,
    pub origins: Vec<Origin>,
    /// m/s².
    pub gravity: DVec3,
    /// The names of the outlets, from outlet 1 on.
    pub outlets: Vec<String>,
    /// Where walls get to.
    pub room: Room,
    pub notes: Vec<String>,
}

/// A wall that moves: of a belt only its faces.
struct Moving {
    motion: Motion,
    starts: f64,
}

/// The loads of the described kind `id`, with their settings.
pub(in crate::forms) fn loads_of<'a>(
    job: &'a Job,
    id: &'static str,
) -> impl Iterator<Item = (&'a Item<Load>, Settings)> {
    job.study.loads.iter().filter_map(move |l| match &l.what {
        Load::Form(f) if f.of.id == id => Some((l, f.settings)),
        _ => None,
    })
}

/// When something starts and ends, s.
pub(in crate::forms) fn times(s: &Settings) -> [f64; 2] {
    let stop = s.get("stop");
    let stop = if stop > 0.0 { stop } else { f64::INFINITY };
    [s.get("start"), stop]
}

/// The weight: what the acceleration loads say together, else that of the
/// earth along -Z.
fn gravity(job: &Job, notes: &mut Vec<String>) -> DVec3 {
    let given = job.study.loads.iter().filter_map(|l| match l.what {
        Load::Acceleration(pull) => Some(DVec3::from(pull)),
        _ => None,
    });
    given.reduce(|a, b| a + b).unwrap_or_else(|| {
        notes.push("the weight acts along -Z: no acceleration is given".into());
        DVec3::NEG_Z * Load::GRAVITY
    })
}

fn motion(
    load: &Item<Load>,
    s: &Settings,
    bodies: &[BodyOf],
    faces: &[Face],
) -> Result<Motion, AnalysisError> {
    let area = area_of(bodies, faces);
    let along = DVec3::AXES[s.count("along").min(2)];
    Ok(match s.chosen("how") {
        "runs" => {
            let across = outwards(&area).normalize_or_zero();
            let way = along - across * along.dot(across);
            if way.length() < 1e-3 {
                return refuse(format!(
                    "{}: a belt cannot run square to its own face",
                    load.name
                ));
            }
            Motion::Runs {
                velocity: way.normalize() * s.get("speed") * M,
            }
        }
        how @ ("turns" | "swings") => {
            let own = |(b, f): &Face| axis_of(bodies[*b].solid, *f);
            let (point, axis) = match s.count("about") {
                0 => match faces.iter().find_map(own) {
                    Some((point, axis)) => (point * M, axis),
                    None => {
                        return refuse(format!(
                            "{}: none of its faces is round: choose what it turns about",
                            load.name
                        ))
                    }
                },
                k => (middle(&area), DVec3::AXES[(k - 1).min(2)]),
            };
            let axis = axis.normalize_or(DVec3::Z);
            if how == "swings" {
                let most = s.get("swing").to_radians();
                return Ok(Motion::Swings(Hinge {
                    slows: s.get("slows"),
                    stops: [-most, most],
                    // It is weighed once its triangles are there.
                    ..Hinge::of(&Wall::default(), 0.0, point, axis)
                }));
            }
            Motion::Turns {
                point,
                axis,
                speed: s.get("turns") * std::f64::consts::PI / 30.0,
            }
        }
        "slides" => Motion::Slides {
            velocity: along * s.get("speed") * M,
        },
        _ => Motion::Shakes {
            way: along * s.get("way") * M,
            frequency: s.get("frequency"),
        },
    })
}

/// The faces of a body that are drawn as one wall.
struct Piece<'a> {
    name: String,
    body: usize,
    /// Does face `f` belong to it?
    has: &'a dyn Fn(usize) -> bool,
    moving: Option<&'a Moving>,
}

impl Scene {
    /// `tile`: the pieces walls are told in, mm; 0: as proposed. `least` is
    /// the size of a particle, m.
    pub(in crate::forms) fn of(
        job: &Job,
        bodies: &[BodyOf],
        tile: f64,
        least: f64,
        end: f64,
    ) -> Result<Scene, AnalysisError> {
        let mut notes = Vec::new();
        let gravity = gravity(job, &mut notes);
        let mut whole: Vec<Option<Moving>> = bodies.iter().map(|_| None).collect();
        let mut belts: Vec<(BTreeSet<Face>, Moving)> = Vec::new();
        for (load, s) in loads_of(job, MOVING) {
            let faces = faces_of(job, bodies, load)?;
            let moving = || -> Result<Moving, AnalysisError> {
                Ok(Moving {
                    motion: motion(load, &s, bodies, &faces)?,
                    starts: s.get("start"),
                })
            };
            if s.chosen("how") == "runs" {
                belts.push((faces.iter().copied().collect(), moving()?));
                continue;
            }
            let on: BTreeSet<usize> = faces.iter().map(|f| f.0).collect();
            for b in on {
                if whole[b].replace(moving()?).is_some() {
                    return refuse(format!(
                        "{}: {} already moves another way",
                        load.name, bodies[b].name
                    ));
                }
            }
        }
        let mut gone: Vec<Option<f64>> = vec![None; bodies.len()];
        for (load, s) in loads_of(job, GATE) {
            for (b, _) in faces_of(job, bodies, load)? {
                gone[b] = Some(s.get("opens"));
            }
        }
        let mut outlet: HashMap<Face, u16> = HashMap::new();
        let mut outlets = Vec::new();
        for (load, _) in loads_of(job, OUTLET) {
            outlets.push(load.name.clone());
            let number = outlets.len() as u16;
            for f in faces_of(job, bodies, load)? {
                outlet.entry(f).or_insert(number);
            }
        }

        let points = || {
            let all = bodies.iter().flat_map(|b| &b.solid.mesh.tris);
            all.flat_map(|t| t.p).map(|p| p * M)
        };
        let size = Room::around(points()).size().length();
        let tile = match tile > 0.0 {
            true => tile * M,
            false => (TILE * size).max(2.0 * least),
        };
        let most = MOST_TRIANGLES / bodies.len().max(1);
        let mut out = Scene {
            walls: Vec::new(),
            origins: Vec::new(),
            gravity,
            outlets,
            room: Room::EMPTY,
            notes,
        };
        for (b, body) in bodies.iter().enumerate() {
            let on_belt = |f: usize| belts.iter().position(|own| own.0.contains(&(b, f)));
            let mut add = |piece: Piece| {
                let own = cut_out(bodies, &piece, tile, most, &outlet);
                if let Some((mut wall, faces)) = own {
                    wall.stuff = b;
                    wall.gone = gone[b];
                    out.walls.push(wall);
                    out.origins.push(Origin { body: b, faces });
                }
            };
            add(Piece {
                name: body.name.to_owned(),
                body: b,
                has: &|f| on_belt(f).is_none(),
                moving: whole[b].as_ref(),
            });
            for (k, (_, moving)) in belts.iter().enumerate() {
                if whole[b].is_some() && on_any(bodies, b, &|f| on_belt(f) == Some(k)) {
                    return refuse(format!("{} moves and has a belt on it", body.name));
                }
                add(Piece {
                    name: format!("{}, belt", body.name),
                    body: b,
                    has: &|f| on_belt(f) == Some(k),
                    moving: Some(moving),
                });
            }
        }
        for (wall, from) in out.walls.iter_mut().zip(&out.origins) {
            let Motion::Swings(told) = wall.motion else {
                continue;
            };
            let Some([_, _, density]) = stiffness(&bodies[from.body]) else {
                return refuse(format!("{} has no material", bodies[from.body].name));
            };
            wall.motion = Motion::Swings(Hinge {
                slows: told.slows,
                stops: told.stops,
                ..Hinge::of(wall, density, told.point, told.axis)
            });
        }
        out.room = room(&out.walls, end).grown(AROUND * size);
        Ok(out)
    }

    /// Upwards, of length 1.
    pub(in crate::forms) fn up(&self) -> DVec3 {
        (-self.gravity).normalize_or(DVec3::Z)
    }

    /// Places for particles in the vessel whose inner faces `load` stands
    /// on, up to `part` of its height; all when `None`.
    pub(in crate::forms) fn filled(
        &self,
        load: &Item<Load>,
        faces: &[Face],
        part: Option<f64>,
        spacing: f64,
        clear: f64,
        most: usize,
    ) -> Result<Vec<DVec3>, AnalysisError> {
        let up = self.up();
        let is_inner = |o: &Origin| -> Vec<bool> {
            let own = |f: &u32| faces.binary_search(&(o.body, *f as usize)).is_ok();
            o.faces.iter().map(own).collect()
        };
        let inner: Vec<Vec<bool>> = self.origins.iter().map(is_inner).collect();
        let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
        for (wall, inner) in self.walls.iter().zip(&inner) {
            for (t, _) in inner.iter().enumerate().filter(|i| *i.1) {
                for p in wall.corners(t) {
                    low = low.min(p.dot(up));
                    high = high.max(p.dot(up));
                }
            }
        }
        let places = kangal_particles::hollow(
            &Hollow {
                walls: &self.walls,
                inner: &inner,
                up,
                level: part.map(|p| p * (high - low)),
                spacing,
                clear,
            },
            most,
        );
        match places {
            None => refuse(format!(
                "{}: more than {most} particles fit in: make them larger or allow more",
                load.name
            )),
            Some(p) if p.is_empty() => refuse(format!(
                "{}: nothing fits in: pick all inner faces of the vessel, and make the \
                 particles smaller than it",
                load.name
            )),
            Some(p) => Ok(p),
        }
    }
}

fn on_any(bodies: &[BodyOf], b: usize, has: &dyn Fn(usize) -> bool) -> bool {
    let mut tris = bodies[b].solid.mesh.tris.iter();
    tris.any(|t| has(t.face as usize))
}

/// The triangles of a piece, those of a face together, as a wall; `None`
/// when it has none.
fn cut_out(
    bodies: &[BodyOf],
    piece: &Piece,
    tile: f64,
    most: usize,
    outlet: &HashMap<Face, u16>,
) -> Option<(Wall, Vec<u32>)> {
    let tris = bodies[piece.body].solid.mesh.tris.iter();
    let mut tris: Vec<_> = tris.filter(|t| (piece.has)(t.face as usize)).collect();
    if tris.is_empty() {
        return None;
    }
    tris.sort_by_key(|t| t.face);
    let mut known: HashMap<[u64; 3], u32> = HashMap::new();
    let mut points: Vec<DVec3> = Vec::new();
    let mut triangles: Vec<[u32; 3]> = Vec::with_capacity(tris.len());
    for t in &tris {
        triangles.push(t.p.map(|p| {
            // Adding 0 makes one number of 0 and -0.
            let key = p.to_array().map(|x| (x + 0.0).to_bits());
            *known.entry(key).or_insert_with(|| {
                points.push(p * M);
                points.len() as u32 - 1
            })
        }));
    }
    let (points, triangles, from) = refined(&points, &triangles, tile, most.max(tris.len()));
    let faces: Vec<u32> = from.iter().map(|i| tris[*i as usize].face).collect();
    let mut outlets: Vec<u16> = Vec::new();
    if !outlet.is_empty() {
        let of = |f: &u32| outlet.get(&(piece.body, *f as usize)).copied();
        outlets = faces.iter().map(|f| of(f).unwrap_or(0)).collect();
    }
    let wall = Wall {
        name: piece.name.clone(),
        points,
        triangles,
        motion: piece.moving.map_or(Motion::Still, |m| m.motion),
        starts: piece.moving.map_or(0.0, |m| m.starts),
        outlets,
        ..Wall::default()
    };
    Some((wall, faces))
}

/// Everywhere the walls get to until `end`.
fn room(walls: &[Wall], end: f64) -> Room {
    let mut all: Vec<DVec3> = Vec::new();
    for wall in walls {
        let own = Room::around(wall.points.iter().copied());
        let corner = |i: usize| {
            let pick = |k: usize| i >> k & 1 == 1;
            DVec3::new(
                if pick(0) { own.hi.x } else { own.lo.x },
                if pick(1) { own.hi.y } else { own.lo.y },
                if pick(2) { own.hi.z } else { own.lo.z },
            )
        };
        let at = |pose: Pose| (0..8).map(move |i| pose.out(corner(i)));
        if let Motion::Swings(h) = wall.motion {
            let [lo, hi] = h.stops;
            let angle = |k: usize| lo + (hi - lo) * k as f64 / MOMENTS as f64;
            all.extend((0..=MOMENTS).flat_map(|k| at(h.pose(angle(k)))));
            continue;
        }
        // Round and round, or to and fro, one way of it is all.
        let span = match wall.motion {
            Motion::Still | Motion::Runs { .. } => 0.0,
            Motion::Slides { .. } => (end - wall.starts).max(0.0),
            Motion::Turns { speed, .. } if speed != 0.0 => std::f64::consts::TAU / speed.abs(),
            Motion::Shakes { frequency, .. } if frequency > 0.0 => 1.0 / frequency,
            _ => 0.0,
        };
        for k in 0..=if span > 0.0 { MOMENTS } else { 0 } {
            let pose = wall.pose(wall.starts + span * k as f64 / MOMENTS as f64);
            all.extend(at(pose));
        }
    }
    Room::around(all)
}

/// The material of body `b` as particles meet it: Pa, a number, kg/m³.
pub(in crate::forms) fn stiffness(b: &BodyOf) -> Option<[f64; 3]> {
    let m = b.material.as_ref()?;
    Some([m.young_modulus * PA, m.poisson_ratio, m.density])
}

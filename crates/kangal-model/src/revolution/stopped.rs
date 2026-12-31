// SPDX-License-Identifier: AGPL-3.0-or-later
//! A shaft or groove with a side that turns up to a face, or up to the next
//! one (docs/design/revolve.md §8). Each side is a tool of its own from the
//! sketch plane, stopped by `kangal_kernel::up_to::turn`; the two are united.

use super::{failure, revolve};
use crate::body::{self, Body, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, Revolution, TurnStop};
use crate::extrude::{self, Profile, Target};
use crate::naming::{FaceName, Role};
use crate::sketch::Support;
use glam::{DVec2, DVec3};
use kangal_kernel::boolean::Operation;
use kangal_kernel::brep::Surface;
use kangal_kernel::prism::FaceTag;
use kangal_kernel::tess::tessellate;
use kangal_kernel::up_to::{self, Ends, TrimFace, Trimmed, Turn, TurnLimit, UpToError};
use std::f64::consts::TAU;

/// The turn kept free between the ends of a tool that goes round looking
/// for the next face (radians).
const GAP: f64 = 1e-2;

/// What the tool is made from.
pub(super) struct Input<'a> {
    pub doc: &'a Document,
    pub built: &'a Build,
    pub rev: &'a Revolution,
    pub feature: FeatureId,
    pub body: Option<&'a Body>,
    pub adds: bool,
    pub profile: &'a Profile,
    /// The axis in the sketch plane.
    pub origin: DVec2,
    pub dir: DVec2,
}

/// One side of the sketch plane.
#[derive(Clone, Copy)]
struct Side {
    angle: f64,
    stop: Option<TurnStop>,
    /// 1: right-handed about the axis.
    sense: f64,
    /// The names of the ends at the sketch plane and away from it.
    near: Role,
    far: Role,
}

/// A side's tool and the angle its last point turned by.
type Turned = (Body, f64);

/// The profile turned by an angle, with the faces at its two ends.
struct Raw {
    body: Body,
    start: Vec<usize>,
    far: Vec<usize>,
}

pub(super) fn tool(input: &Input) -> Result<Body, Failure> {
    let rev = input.rev;
    let sense = if rev.reversed { -1.0 } else { 1.0 };
    let side = |angle, stop, sense, near, far| Side {
        angle,
        stop,
        sense,
        near,
        far,
    };
    let sides = [
        side(
            rev.first,
            rev.first_stop,
            sense,
            Role::StartCap,
            Role::EndCap,
        ),
        side(
            rev.second,
            rev.second_stop,
            -sense,
            Role::EndCap,
            Role::StartCap,
        ),
    ];
    let mut made: [Option<Turned>; 2] = [None, None];
    // Angles first, then faces, then what looks for the next face in the
    // room that is left.
    for rank in 0..3 {
        for i in 0..2 {
            if rank_of(&sides[i]) == rank {
                let taken = made[1 - i].as_ref().map_or(0.0, |m| m.1);
                made[i] = input.turned(&sides[i], TAU - taken)?;
            }
        }
    }
    match made {
        [Some((first, _)), Some((second, _))] => {
            let one = body::combine(input.doc, Operation::Unite, &first, &second)?;
            Ok(one.ok_or("err_bool_result")?)
        }
        [Some((one, _)), None] | [None, Some((one, _))] => Ok(one),
        [None, None] => Err("err_revolve_angle".into()),
    }
}

fn rank_of(side: &Side) -> usize {
    match side.stop {
        None => 0,
        Some(TurnStop::UpToFace(_)) => 1,
        Some(TurnStop::UpToNext) => 2,
    }
}

impl Input<'_> {
    /// The tool of one side with `room` for it; `None` for an angle of 0.
    fn turned(&self, side: &Side, room: f64) -> Result<Option<Turned>, Failure> {
        match side.stop {
            None if side.angle == 0.0 => Ok(None),
            None => {
                let angle = side.angle;
                if !(angle > 0.0 && angle < TAU) {
                    return Err("err_revolve_angle".into());
                }
                Ok(Some((self.raw(side, angle)?.body, angle)))
            }
            Some(TurnStop::UpToFace(target)) => self.up_to_face(side, &target, room).map(Some),
            Some(TurnStop::UpToNext) => self.up_to_next(side, room).map(Some),
        }
    }

    fn up_to_face(&self, side: &Side, target: &Support, room: f64) -> Result<Turned, Failure> {
        let (surface, face) = self.surface(target)?;
        let refused = |e: UpToError, tool: Option<&Body>| turn_failure(self.doc, &e, tool, face);
        let outline = self.profile.outline(0.0);
        let stop = up_to::turn_stop(&surface, &self.turn(side, room), &outline)
            .map_err(|e| refused(e, None))?;
        let limit: TurnLimit = match stop {
            up_to::TurnStop::At(angle) => return Ok((self.raw(side, angle)?.body, angle)),
            up_to::TurnStop::Trim(limit) => limit,
        };
        let raw = self.raw(side, limit.far())?;
        let trimmed = limit
            .trim(&raw.body.solid, raw.ends())
            .map_err(|e| refused(e, Some(&raw.body)))?;
        Ok((self.named(trimmed, &raw, side), limit.last()))
    }

    fn up_to_next(&self, side: &Side, room: f64) -> Result<Turned, Failure> {
        let body = self.body.ok_or("err_turn_next_body")?;
        let turn = self.turn(side, room - GAP);
        if turn.most <= GAP {
            return Err("err_revolve_angle".into());
        }
        let raw = self.raw(side, turn.most)?;
        let next = up_to::up_to_next(&raw.body.solid, raw.ends(), &body.solid, &turn, self.adds)
            .map_err(|e| turn_failure(self.doc, &e, Some(&raw.body), None))?;
        let last = self.reach(&turn, &next);
        Ok((self.named(next, &raw, side), last))
    }

    /// The largest angle a point of `made` turned by.
    fn reach(&self, turn: &Turn, made: &Trimmed) -> f64 {
        let ahead = |p: DVec3| p - turn.origin - turn.dir * (p - turn.origin).dot(turn.dir);
        // The profile lies on one side of the axis: any point off it shows
        // where the turn starts.
        let outline = self.profile.outline(0.0);
        let longest = |a: DVec3, b: DVec3| if b.length() > a.length() { b } else { a };
        let x = outline.into_iter().map(ahead).fold(DVec3::ZERO, longest);
        let y = turn.dir.cross(x) * turn.sense;
        let points = tessellate(&made.solid).tris;
        let angles = points.iter().flat_map(|t| t.p).map(|p| {
            let out = ahead(p);
            let angle = out.dot(y).atan2(out.dot(x)).rem_euclid(TAU);
            // On the sketch plane, a rounding to the wrong side of it.
            if angle > TAU - 0.5 * GAP {
                0.0
            } else {
                angle
            }
        });
        angles.fold(0.0, f64::max)
    }

    /// The turn of a side in space.
    fn turn(&self, side: &Side, most: f64) -> Turn {
        let plane = &self.profile.plane;
        Turn {
            origin: plane.point(self.origin, 0.0),
            dir: (plane.x * self.dir.x + plane.y * self.dir.y).normalize(),
            sense: side.sense,
            most,
        }
    }

    /// The surface of a target, and the face it is (for messages).
    fn surface<'t>(&self, target: &'t Support) -> Result<(Surface, Option<&'t FaceName>), Failure> {
        let found = extrude::target(
            self.doc,
            self.built,
            self.feature,
            self.body,
            target,
            false,
            self.profile.plane.normal(),
        )?;
        let face = match target {
            Support::Face(name) => Some(name),
            _ => None,
        };
        let surface = match found.target {
            Target::Plane(plane) => Surface::Plane(plane),
            Target::Surface { surface, .. } => surface,
        };
        Ok((surface, face))
    }

    /// The profile turned by `angle` to one side.
    fn raw(&self, side: &Side, angle: f64) -> Result<Raw, Failure> {
        let profile = self.profile;
        let (solid, tags) = revolve(
            &profile.plane,
            &profile.regions,
            self.origin,
            self.dir,
            side.sense * angle,
        )
        .map_err(|e| failure(e, &profile.elements))?;
        let (mut start, mut far) = (Vec::new(), Vec::new());
        let mut faces: Vec<FaceName> = Vec::with_capacity(tags.len());
        for (i, tag) in tags.iter().enumerate() {
            let (role, element) = match tag {
                FaceTag::Side { curve } => (profile.role(*curve), profile.elements[*curve]),
                FaceTag::StartCap { outer } => {
                    start.push(i);
                    (side.near, profile.cap_of_tag(outer))
                }
                FaceTag::EndCap { outer } => {
                    far.push(i);
                    (side.far, profile.cap_of_tag(outer))
                }
            };
            faces.push(super::face_name(self.feature, role, element));
        }
        // The open ends of a wall share their element's name.
        body::number_pieces(&solid, &mut faces);
        Ok(Raw {
            body: Body::new(solid, faces),
            start,
            far,
        })
    }

    /// A stopped tool with the names of `raw`; its new end is the cap away
    /// from the sketch plane.
    fn named(&self, made: Trimmed, raw: &Raw, side: &Side) -> Body {
        let new = super::face_name(self.feature, side.far, extrude::UNNAMED);
        let faces = made
            .faces
            .iter()
            .map(|f| match f {
                TrimFace::Tool(i) => raw.body.faces[*i],
                TrimFace::Limit => new,
            })
            .collect();
        let mut out = Body::new(made.solid, faces);
        extrude::name_caps(self.profile, &mut out, self.feature);
        out
    }
}

impl Raw {
    fn ends(&self) -> Ends<'_> {
        Ends {
            start: &self.start,
            far: &self.far,
        }
    }
}

/// Why a side is not stopped, in the user's words.
fn turn_failure(
    doc: &Document,
    e: &UpToError,
    tool: Option<&Body>,
    face: Option<&FaceName>,
) -> Failure {
    let mut out = extrude::up_to_failure(doc, e, tool, face);
    out.key = match e {
        UpToError::Crosses => "err_turn_starts_on",
        UpToError::NotCovered => "err_turn_not_met",
        UpToError::Again => "err_turn_met_twice",
        _ => out.key,
    };
    out
}

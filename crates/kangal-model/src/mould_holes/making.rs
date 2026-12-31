// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bodies: what is cut for water and pins, and the pins with their heads
//! and feet.

use super::room::{room, Room};
use super::ways::{pins, water, Bore, Turned};
use super::{HolesFor, MouldHoles};
use crate::body::{self, Body, Detail, Failure, Word};
use crate::build::Build;
use crate::doc::{Document, FeatureId, FeatureKind};
use crate::naming::{FaceName, Role};
use crate::operations::BodyOf;
use crate::sketch::ElementId;
use glam::DVec3;
use kangal_kernel::boolean::Operation;
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::Frame;
use kangal_kernel::primitive::{make_box, make_cylinder};
use kangal_kernel::solid_distance::SolidDistance;

/// A head that leans less than this may turn, rad.
const LEVEL: f64 = 1e-3;
/// Every hole has this many numbers for its faces.
const EACH: u32 = 16;

/// The parts of a hole or a pin that are numbered.
#[derive(Clone, Copy)]
enum At {
    /// Fits the pin, or the hole for water.
    Fit = 0,
    /// Wider behind.
    Wide = 3,
    /// Out of the back.
    Shank = 6,
    Foot = 9,
    Flat = 12,
}

/// What the feature comes to.
#[derive(Clone, Debug)]
pub struct Made {
    /// Taken out of the body, or added to it.
    pub body: Body,
    pub bores: Vec<Bore>,
    pub room: Room,
    /// Of each pin from the head to under its foot, mm.
    pub lengths: Vec<f64>,
    /// Pins whose leaning head may turn.
    pub loose: Vec<(usize, Turned)>,
}

impl Made {
    /// The warning the feature carries.
    pub fn note(&self, doc: &Document) -> Option<Failure> {
        let listed = |all: Vec<Detail>| {
            let more = all.len().saturating_sub(4);
            let mut all: Vec<Detail> = all.into_iter().take(4).collect();
            if more > 0 {
                all.push(Detail::raw(format!("+{more}")));
            }
            Some(Detail::join(all, "; "))
        };
        let broken = self.bores.iter().enumerate().filter(|(_, b)| b.breaks);
        let broken: Vec<Detail> = broken
            .map(|(i, _)| Detail::raw(format!("{}", i + 1)))
            .collect();
        if !broken.is_empty() {
            return Some(Failure {
                key: "warn_mh_breaks",
                detail: listed(broken),
            });
        }
        if !self.room.close.is_empty() {
            let one = |c: &super::Close| {
                let mut words = vec![Word::Raw(match c.other {
                    Some(other) => format!("{} - {}: ", c.hole + 1, other + 1),
                    None => format!("{}: ", c.hole + 1),
                })];
                if let Some(face) = &c.face {
                    words.extend(body::face_words(doc, face).0);
                    words.push(Word::Raw(" ".into()));
                }
                words.push(Word::Raw(format!("{:.2} < {:.2} mm", c.wall, c.asked)));
                Detail(words)
            };
            return Some(Failure {
                key: "warn_mh_close",
                detail: listed(self.room.close.iter().map(one).collect()),
            });
        }
        if !self.loose.is_empty() {
            let one = |(i, t): &(usize, Turned)| {
                Detail::raw(format!("{}: {:.1}°", i + 1, t.lean.to_degrees()))
            };
            return Some(Failure {
                key: "warn_mh_turns",
                detail: listed(self.loose.iter().map(one).collect()),
            });
        }
        None
    }
}

/// A round piece about the axis `d` from `from`, its faces named.
fn round(
    from: DVec3,
    d: DVec3,
    diameter: f64,
    length: f64,
    (me, hole, at): (FeatureId, usize, At),
) -> Result<Body, Failure> {
    let across = if d.x.abs() < 0.9 { DVec3::X } else { DVec3::Y };
    let frame = Frame::new(from, d, across).ok_or("err_mh_values")?;
    let solid = make_cylinder(&frame, 0.5 * diameter, length).map_err(|_| "err_mh_values")?;
    Ok(named(solid, d, (me, hole, at)))
}

fn named(solid: Solid, d: DVec3, (me, hole, at): (FeatureId, usize, At)) -> Body {
    let first = hole as u32 * EACH + at as u32 + 1;
    let name = |f: &kangal_kernel::brep::Face| {
        // The wall, the end the piece begins at, the other end.
        let k = match f.plane().map_or(0.0, |p| p.normal().dot(d)) {
            up if up < -0.5 => 1,
            up if up > 0.5 => 2,
            _ => 0,
        };
        FaceName::new(me, Role::Side, ElementId(first + k), 0)
    };
    let mut faces: Vec<FaceName> = solid.faces.iter().map(name).collect();
    body::number_pieces(&solid, &mut faces);
    Body::new(solid, faces)
}

fn joined(doc: &Document, before: Option<Body>, one: Body) -> Result<Body, Failure> {
    match before {
        None => Ok(one),
        Some(all) => {
            let made = body::combine(doc, Operation::Unite, &all, &one)?;
            made.ok_or_else(|| "err_bool_result".into())
        }
    }
}

/// What is cut for a pin: a stretch that fits it, and a wider one behind.
fn pin_hole(
    doc: &Document,
    x: &MouldHoles,
    bore: &Bore,
    at: (FeatureId, usize),
) -> Result<Body, Failure> {
    let d = bore.along();
    let deep = bore.within[0].distance(bore.within[1]);
    let diameter = x.diameter + x.play;
    let start = bore.within[0] - d * (0.5 * diameter + x.relief + 1.0);
    let whole = start.distance(bore.cut[1]);
    let all = round(start, d, diameter, whole, (at.0, at.1, At::Fit))?;
    let wide = deep - x.guided;
    if x.guided <= 0.0 || x.relief <= 0.0 || wide <= 1e-6 {
        return Ok(all);
    }
    let length = start.distance(bore.within[0]) + wide;
    let behind = round(
        start,
        d,
        diameter + x.relief,
        length,
        (at.0, at.1, At::Wide),
    )?;
    joined(doc, Some(all), behind)
}

/// A pin: its head is the face of `core` it goes through.
fn pin(
    doc: &Document,
    x: &MouldHoles,
    diameter: f64,
    bore: &Bore,
    core: &Body,
    at: (FeatureId, usize),
) -> Result<Body, Failure> {
    let d = bore.along();
    let piece = |from, wide, long, part| round(from, d, wide, long, (at.0, at.1, part));
    let back = bore.within[0];
    let rod = piece(back, diameter, back.distance(bore.cut[1]), At::Fit)?;
    let head = body::combine(doc, Operation::Intersect, &rod, core)?;
    let mut out = head.ok_or("err_mh_pin_pieces")?;
    if out.solid.lumps.len() != 1 {
        return Err("err_mh_pin_pieces".into());
    }
    let under = back - d * x.behind;
    if x.behind > 0.0 {
        let shank = piece(under, diameter, x.behind, At::Shank)?;
        out = joined(doc, Some(out), shank)?;
    }
    if x.foot_height > 0.0 {
        if x.foot_diameter <= diameter {
            return Err("err_mh_foot".into());
        }
        let from = under - d * x.foot_height;
        let mut foot = piece(from, x.foot_diameter, x.foot_height, At::Foot)?;
        if x.flat {
            foot = flattened(doc, x, diameter, bore, (from, foot), at)?;
        }
        out = joined(doc, Some(out), foot)?;
    }
    Ok(out)
}

/// The foot with a flat side against the shank, across the way the face falls.
fn flattened(
    doc: &Document,
    x: &MouldHoles,
    diameter: f64,
    bore: &Bore,
    (from, foot): (DVec3, Body),
    (me, hole): (FeatureId, usize),
) -> Result<Body, Failure> {
    let d = bore.along();
    let falls = bore.head.map_or(DVec3::ZERO, |h| h.falls);
    let across = if d.x.abs() < 0.9 { DVec3::X } else { DVec3::Y };
    let hint = if falls == DVec3::ZERO { across } else { falls };
    let turn = Frame::new(from, d, hint).ok_or("err_mh_values")?;
    let wide = 2.0 * x.foot_diameter;
    let frame = Frame {
        origin: from + turn.x * (0.5 * diameter) - turn.y * (0.5 * wide) - d,
        ..turn
    };
    let block = make_box(&frame, wide, wide, x.foot_height + 2.0).map_err(|_| "err_mh_values")?;
    let block = named(block, d, (me, hole, At::Flat));
    let cut = body::combine(doc, Operation::Subtract, &foot, &block)?;
    cut.ok_or_else(|| "err_mh_foot".into())
}

fn sound(x: &MouldHoles) -> bool {
    let from_zero = |v: f64| v.is_finite() && v >= 0.0;
    x.diameter.is_finite()
        && x.diameter > 0.0
        && [x.wall, x.apart].into_iter().all(from_zero)
        && match x.makes {
            HolesFor::Water => true,
            HolesFor::Pins => [x.play, x.guided, x.relief].into_iter().all(from_zero),
            HolesFor::PinBodies => [x.behind, x.foot_diameter, x.foot_height]
                .into_iter()
                .all(from_zero),
        }
}

/// What the feature makes. `input`: its body before it; `me`: the feature that
/// names the faces.
pub fn made(
    doc: &Document,
    built: &Build,
    x: &MouldHoles,
    me: Option<FeatureId>,
    input: Option<&Body>,
    body_of: BodyOf,
) -> Result<Made, Failure> {
    if !sound(x) {
        return Err("err_mh_values".into());
    }
    let id = me.unwrap_or(FeatureId(0));
    if x.makes == HolesFor::PinBodies {
        return pin_bodies(doc, built, x, me, body_of);
    }
    let body = input.ok_or("err_hole_no_body")?;
    let skin = SolidDistance::new(&body.solid).map_err(|_| "err_mh_unclear")?;
    let (bores, diameter) = match x.makes {
        HolesFor::Water => (water(doc, built, x, me, body, &skin, body_of)?, x.diameter),
        _ => (
            pins(doc, built, x, me, body, &skin, body_of)?,
            x.diameter + x.play,
        ),
    };
    let mut all: Option<Body> = None;
    for (i, bore) in bores.iter().enumerate() {
        let one = match x.makes {
            HolesFor::Water => {
                let long = bore.cut[0].distance(bore.cut[1]);
                round(bore.cut[0], bore.along(), diameter, long, (id, i, At::Fit))?
            }
            _ => pin_hole(doc, x, bore, (id, i))?,
        };
        all = Some(joined(doc, all, one)?);
    }
    // Where it is wider behind, the wall is that much thinner.
    let widest = match x.makes == HolesFor::Pins && x.guided > 0.0 {
        true => diameter + x.relief,
        false => diameter,
    };
    Ok(Made {
        body: all.ok_or("err_mh_no_line")?,
        room: room(doc, x, body, &skin, &bores, widest),
        bores,
        lengths: Vec::new(),
        loose: Vec::new(),
    })
}

/// The pins for the holes `x.of`: worked out on the body as it was before
/// them, so that every head is a piece of the whole face.
fn pin_bodies(
    doc: &Document,
    built: &Build,
    x: &MouldHoles,
    me: Option<FeatureId>,
    body_of: BodyOf,
) -> Result<Made, Failure> {
    let of = x.of.ok_or("err_mh_no_holes")?;
    if me.is_some_and(|me| doc.is_downstream(of, me)) {
        return Err("err_ref_later".into());
    }
    let holes = match &doc.feature(of).ok_or("err_ref_missing")?.kind {
        FeatureKind::MouldHoles(h) if h.makes == HolesFor::Pins => h,
        _ => return Err("err_mh_no_holes".into()),
    };
    let core = built.input(doc, Some(of)).ok_or("err_upstream")?;
    let skin = SolidDistance::new(&core.solid).map_err(|_| "err_mh_unclear")?;
    let bores = pins(doc, built, holes, Some(of), &core, &skin, body_of)?;
    let id = me.unwrap_or(FeatureId(0));
    let mut all: Option<Body> = None;
    for (i, bore) in bores.iter().enumerate() {
        let one = pin(doc, x, holes.diameter, bore, &core, (id, i))?;
        all = Some(joined(doc, all, one)?);
    }
    let held = x.flat && x.foot_height > 0.0;
    let loose = bores.iter().enumerate().filter_map(|(i, b)| {
        let head = b.head.filter(|h| !held && h.lean > LEVEL)?;
        Some((i, head))
    });
    Ok(Made {
        body: all.ok_or("err_mh_no_point")?,
        room: Room::default(),
        lengths: (bores.iter())
            .map(|b| b.within[0].distance(b.within[1]) + x.behind)
            .collect(),
        loose: loose.collect(),
        bores,
    })
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! The result of one feature ([`Step`]) as bytes. Bodies are named by their
//! place among the bodies of the file: the tool of a feature and the body
//! after it, each shared by whatever holds it.

use super::names::{read_failure, read_id, write_failure, write_id};
use super::{graph, texture};
use crate::body::{Body, Failure};
use crate::constrain::Unsolved;
use crate::freeform::{FfOrder, Reading};
use crate::implicit::Made;
use crate::pattern::Placement;
use crate::projection::LinkUpdate;
use crate::reference::Resolved;
use crate::sketch::{ConstraintId, ElementId};
use crate::update::Step;
use glam::{DMat3, DVec3};
use kangal_kernel::bspline::{Continuity, Deviation};
use kangal_kernel::geom::{Frame, Plane};
use kangal_kernel::stored::{Damaged, Reader, Writer};
use kangal_kernel::transform::Transform;
use std::sync::Arc;

/// Can `step` be kept? Every result is, whatever feature made it. (A sketch
/// whose elements moved is kept as it stands after that,
/// `UpdateCache::settle`: the document stores where they went.)
pub fn can_be_kept(step: &Step) -> bool {
    match step {
        Step::Sketch(_, links, _) => links.as_ref().is_none_or(|l| l.sketch.is_none()),
        Step::Geometry(..)
        | Step::Solid { .. }
        | Step::Reference(_)
        | Step::Texture { .. }
        | Step::Graph { .. } => true,
    }
}

/// The body `step` leaves.
pub(super) fn result(step: &Step) -> Option<&Arc<Body>> {
    match step {
        Step::Solid { result, .. } | Step::Geometry(result, ..) => result.as_ref().ok(),
        Step::Graph { given, .. } => result(given),
        _ => None,
    }
}

/// The bodies `step` holds.
pub(super) fn bodies(step: &Step) -> impl Iterator<Item = &Arc<Body>> {
    let tool = match step {
        Step::Solid { tool, .. } | Step::Texture { tool, .. } => tool.as_ref(),
        _ => None,
    };
    tool.into_iter().chain(result(step))
}

/// The texture `step` holds.
pub(super) fn made(step: &Step) -> Option<&Made> {
    match step {
        Step::Geometry(_, _, _, made) => made.as_deref(),
        Step::Texture { result, .. } => result.as_deref().ok(),
        Step::Graph { given, .. } => made(given),
        _ => None,
    }
}

type Place<'a> = &'a dyn Fn(&Arc<Body>) -> usize;

pub(super) fn write(w: &mut Writer, step: &Step, place: Place) {
    match step {
        Step::Solid {
            tool,
            result,
            note,
            placed,
        } => {
            w.u8(0);
            option(w, tool.as_ref(), |w, b| w.index(place(b)));
            write_result(w, result, place);
            option(w, note.as_ref(), write_failure);
            w.index(placed.len());
            placed.iter().for_each(|p| write_placement(w, p));
        }
        Step::Geometry(result, note, reading, made) => {
            w.u8(if made.is_none() { 1 } else { 4 });
            write_result(w, result, place);
            option(w, note.as_ref(), write_failure);
            option(w, reading.as_ref(), write_reading);
            if let Some(made) = made {
                texture::write(w, made);
            }
        }
        Step::Sketch(plane, links, unsolved) => {
            w.u8(2);
            either(w, plane, write_plane);
            option(w, links.as_ref(), |w, l| {
                w.index(l.broken.len());
                for (element, why) in &l.broken {
                    w.number(element.0.into());
                    write_failure(w, &Failure::from(*why));
                }
            });
            option(w, unsolved.as_ref(), |w, u| {
                w.index(u.constraints.len());
                u.constraints.iter().for_each(|c| w.number(c.0.into()));
                w.index(u.elements.len());
                u.elements.iter().for_each(|e| w.number(e.0.into()));
                w.flag(u.over);
            });
        }
        Step::Reference(result) => {
            w.u8(3);
            either(w, result, write_resolved);
        }
        Step::Texture { tool, result, note } => {
            w.u8(5);
            option(w, tool.as_ref(), |w, b| w.index(place(b)));
            either(w, result, |w, m| texture::write(w, m));
            option(w, note.as_ref(), write_failure);
        }
        Step::Graph { results, given } => {
            w.u8(if results.bought.is_empty() { 6 } else { 7 });
            graph::write(w, results);
            if !results.bought.is_empty() {
                graph::write_bought(w, &results.bought);
            }
            write(w, given, place);
        }
    }
}

/// `earlier`: an earlier version of the program made it. What a graph
/// published says so itself, for it goes on without its step.
pub(super) fn read(r: &mut Reader, bodies: &[Arc<Body>], earlier: bool) -> Result<Step, Damaged> {
    match r.u8()? {
        graph @ (6 | 7) => {
            let mut results = graph::read(r)?;
            if graph == 7 {
                results.bought = graph::read_bought(r)?;
            }
            results.earlier = earlier;
            let results = Arc::new(results);
            let kind = r.u8()?;
            let given = Box::new(read_kind(r, kind, bodies)?);
            Ok(Step::Graph { results, given })
        }
        kind => read_kind(r, kind, bodies),
    }
}

fn read_kind(r: &mut Reader, kind: u8, bodies: &[Arc<Body>]) -> Result<Step, Damaged> {
    let body = |r: &mut Reader| Ok(bodies[r.index(bodies.len())?].clone());
    Ok(match kind {
        0 => Step::Solid {
            tool: read_option(r, body)?,
            result: read_either(r, body)?,
            note: read_option(r, read_failure)?,
            placed: r.list(30, read_placement)?,
        },
        1 => Step::Geometry(
            read_either(r, body)?,
            read_option(r, read_failure)?,
            read_option(r, read_reading)?,
            None,
        ),
        2 => Step::Sketch(
            read_either(r, read_plane)?,
            read_option(r, |r| {
                let broken = r.list(3, |r| Ok((ElementId(read_u32(r)?), read_failure(r)?.key)))?;
                Ok(Arc::new(LinkUpdate {
                    sketch: None,
                    broken,
                }))
            })?,
            read_option(r, |r| {
                Ok(Unsolved {
                    constraints: r.list(1, |r| Ok(ConstraintId(read_u32(r)?)))?,
                    elements: r.list(1, |r| Ok(ElementId(read_u32(r)?)))?,
                    over: r.flag()?,
                })
            })?,
        ),
        3 => Step::Reference(read_either(r, read_resolved)?),
        4 => Step::Geometry(
            read_either(r, body)?,
            read_option(r, read_failure)?,
            read_option(r, read_reading)?,
            Some(Arc::new(texture::read(r)?)),
        ),
        5 => Step::Texture {
            tool: read_option(r, body)?,
            result: read_either(r, |r| texture::read(r).map(Arc::new))?,
            note: read_option(r, read_failure)?,
        },
        _ => return Err(Damaged("a result of an unknown kind")),
    })
}

fn read_u32(r: &mut Reader) -> Result<u32, Damaged> {
    u32::try_from(r.number()?).map_err(|_| Damaged("a number too large"))
}

fn option<T>(w: &mut Writer, x: Option<&T>, write: impl FnOnce(&mut Writer, &T)) {
    w.flag(x.is_some());
    if let Some(x) = x {
        write(w, x);
    }
}

fn read_option<T>(
    r: &mut Reader,
    read: impl FnOnce(&mut Reader) -> Result<T, Damaged>,
) -> Result<Option<T>, Damaged> {
    r.flag()?.then(|| read(r)).transpose()
}

fn either<T>(w: &mut Writer, x: &Result<T, Failure>, write: impl FnOnce(&mut Writer, &T)) {
    w.flag(x.is_ok());
    match x {
        Ok(x) => write(w, x),
        Err(e) => write_failure(w, e),
    }
}

fn read_either<T>(
    r: &mut Reader,
    read: impl FnOnce(&mut Reader) -> Result<T, Damaged>,
) -> Result<Result<T, Failure>, Damaged> {
    Ok(if r.flag()? {
        Ok(read(r)?)
    } else {
        Err(read_failure(r)?)
    })
}

fn write_result(w: &mut Writer, result: &Result<Arc<Body>, Failure>, place: Place) {
    either(w, result, |w, b| w.index(place(b)));
}

fn write_placement(w: &mut Writer, p: &Placement) {
    option(w, p.source.as_ref(), |w, id| write_id(w, *id));
    w.number(p.number.into());
    w.flag(p.direct);
    p.transform
        .rot
        .to_cols_array()
        .iter()
        .for_each(|x| w.f64(*x));
    w.vec3(p.transform.translation);
}

fn read_placement(r: &mut Reader) -> Result<Placement, Damaged> {
    let source = read_option(r, read_id)?;
    let (number, direct) = (read_u32(r)?, r.flag()?);
    let mut rot = [0.0; 9];
    for x in &mut rot {
        *x = r.f64()?;
    }
    let transform = Transform::from_parts(DMat3::from_cols_array(&rot), r.vec3()?);
    Ok(Placement {
        source,
        number,
        transform: transform.ok_or(Damaged("not a motion"))?,
        direct,
    })
}

const ORDERS: [FfOrder; 4] = [FfOrder::G0, FfOrder::G1, FfOrder::G2, FfOrder::G3];

fn write_reading(w: &mut Writer, x: &Reading) {
    option(w, x.deviation.as_ref(), |w, d| w.f64(*d));
    option(w, x.count.as_ref(), |w, n| {
        w.u32(n[0]);
        w.u32(n[1]);
    });
    option(w, x.continuity.as_ref(), |w, c| {
        for d in [c.gap, c.angle, c.curvature] {
            w.f64(d.value);
            w.f64(d.at);
        }
    });
    // The rate of the bend came later: an order past the list says that it
    // follows, so what was kept before is still read.
    let rate = x.continuity.and_then(|c| c.rate);
    option(w, x.order.as_ref(), |w, o| {
        let at = ORDERS.iter().position(|k| k == o).unwrap_or_default();
        w.index(at + if rate.is_some() { ORDERS.len() } else { 0 });
        if let Some(d) = rate {
            w.f64(d.value);
            w.f64(d.at);
        }
    });
}

fn read_reading(r: &mut Reader) -> Result<Reading, Damaged> {
    let deviation = |r: &mut Reader| {
        Ok(Deviation {
            value: r.f64()?,
            at: r.f64()?,
        })
    };
    let mut reading = Reading {
        deviation: read_option(r, |r| r.f64())?,
        count: read_option(r, |r| Ok([r.u32()?, r.u32()?]))?,
        continuity: read_option(r, |r| {
            Ok(Continuity {
                gap: deviation(r)?,
                angle: deviation(r)?,
                curvature: deviation(r)?,
                rate: None,
            })
        })?,
        order: None,
    };
    let order = read_option(r, |r| {
        let at = r.index(2 * ORDERS.len())?;
        let rate = match at >= ORDERS.len() {
            true => Some(deviation(r)?),
            false => None,
        };
        Ok((ORDERS[at % ORDERS.len()], rate))
    })?;
    if let Some((order, rate)) = order {
        reading.order = Some(order);
        if let Some(c) = &mut reading.continuity {
            c.rate = rate;
        }
    }
    Ok(reading)
}

/// A plane whose axes are none is not kept.
fn write_plane(w: &mut Writer, p: &Plane) {
    if !Frame::from_plane(p).is_valid() {
        w.spoil();
    }
    [p.origin, p.x, p.y].iter().for_each(|v| w.vec3(*v));
}

fn read_plane(r: &mut Reader) -> Result<Plane, Damaged> {
    let plane = Plane {
        origin: r.vec3()?,
        x: r.vec3()?,
        y: r.vec3()?,
    };
    let valid = Frame::from_plane(&plane).is_valid();
    valid.then_some(plane).ok_or(Damaged("not a plane"))
}

fn is_system(origin: DVec3, x: DVec3, y: DVec3, z: DVec3) -> bool {
    Frame { origin, x, y, z }.is_valid()
}

fn write_resolved(w: &mut Writer, x: &Resolved) {
    let vectors = |w: &mut Writer, kind: u8, all: &[DVec3]| {
        w.u8(kind);
        all.iter().for_each(|v| w.vec3(*v));
    };
    match x {
        Resolved::Point(p) => vectors(w, 0, &[*p]),
        Resolved::Line { start, end } => {
            if start == end {
                w.spoil();
            }
            vectors(w, 1, &[*start, *end]);
        }
        Resolved::Plane(p) => {
            w.u8(2);
            write_plane(w, p);
        }
        Resolved::Frame { origin, x, y, z } => {
            if !is_system(*origin, *x, *y, *z) {
                w.spoil();
            }
            vectors(w, 3, &[*origin, *x, *y, *z]);
        }
    }
}

fn read_resolved(r: &mut Reader) -> Result<Resolved, Damaged> {
    Ok(match r.u8()? {
        0 => Resolved::Point(r.vec3()?),
        1 => {
            let (start, end) = (r.vec3()?, r.vec3()?);
            if start == end {
                return Err(Damaged("a line without a direction"));
            }
            Resolved::Line { start, end }
        }
        2 => Resolved::Plane(read_plane(r)?),
        3 => {
            let (origin, x, y, z) = (r.vec3()?, r.vec3()?, r.vec3()?, r.vec3()?);
            if !is_system(origin, x, y, z) {
                return Err(Damaged("not an axis system"));
            }
            Resolved::Frame { origin, x, y, z }
        }
        _ => return Err(Damaged("a reference element of an unknown kind")),
    })
}

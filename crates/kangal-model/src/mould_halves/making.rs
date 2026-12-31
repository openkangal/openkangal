// SPDX-License-Identifier: AGPL-3.0-or-later
//! The cavity and the core: the scaled part taken out of the two halves of
//! the block, each half looked at whether it comes off.

use super::opening::{self, line, sided, Skin};
use super::{MouldHalves, Walls, PARTING};
use crate::body::{self, Body, Failure};
use crate::build::Build;
use crate::cutting::cutter_sheet;
use crate::doc::{Document, FeatureId};
use crate::naming::{FaceName, Role};
use crate::operations::{copied, BodyOf};
use crate::pieces::Found;
use crate::sketch::ElementId;
use crate::transformation::{affinity_steps, resolve, scale_body};
use glam::DVec3;
use kangal_kernel::boolean::split::{split, Keep, SplitError};
use kangal_kernel::boolean::{subtract, BooleanResult, Operand};
use kangal_kernel::brep::{BodyKind, Solid};
use kangal_kernel::extents;
use kangal_kernel::geom::Frame;
use kangal_kernel::measure::solid_properties;
use kangal_kernel::primitive::{make_box, make_cylinder};
use kangal_kernel::recent;

/// The upper and lower end of the walls count as one height within this, mm.
const LEVEL: f64 = 1e-4;

/// The numbers of the copies the names of the part and of a picked surface
/// get.
const PART: u32 = 1;
const SURFACE: u32 = 2;

/// The two halves of a mould.
#[derive(Clone, Debug)]
pub struct Halves {
    /// Goes off along the pull.
    pub cavity: Body,
    pub core: Body,
    pub volumes: Volumes,
    /// Where the flat parting face stands along the pull.
    pub height: Option<f64>,
}

/// mm3.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Volumes {
    pub part: f64,
    pub cavity: f64,
    pub core: f64,
}

/// The block, not parted.
struct Block {
    frame: Frame,
    /// From the origin of the frame.
    size: DVec3,
    radius: Option<f64>,
}

impl Block {
    /// Around `part`, along `d`.
    fn around(part: &Solid, x: &MouldHalves, d: DVec3) -> Result<Block, Failure> {
        let rim = [x.side, x.above, x.below];
        if !rim.iter().all(|v| v.is_finite() && *v > 0.0) {
            return Err("err_mould_border".into());
        }
        let axis = [DVec3::X, DVec3::Y]
            .into_iter()
            .find(|a| a.dot(d).abs() < 0.9);
        let u = axis.unwrap_or(DVec3::Z).reject_from(d).normalize();
        let v = d.cross(u);
        let (spans, _) = extents::along(part, &[u, v, d]).ok_or("err_mould_part")?;
        let [a, b, c] = [spans[0], spans[1], spans[2]];
        let (low, high) = (c[0] - x.below, c[1] + x.above);
        let at = |p: f64, q: f64| u * p + v * q + d * low;
        let (origin, radius) = match x.round {
            true => {
                let half = (a[1] - a[0]).hypot(b[1] - b[0]) / 2.0;
                let middle = at((a[0] + a[1]) / 2.0, (b[0] + b[1]) / 2.0);
                (middle, Some(half + x.side))
            }
            false => (at(a[0] - x.side, b[0] - x.side), None),
        };
        Ok(Block {
            frame: Frame {
                origin,
                x: u,
                y: v,
                z: d,
            },
            size: DVec3::new(
                a[1] - a[0] + 2.0 * x.side,
                b[1] - b[0] + 2.0 * x.side,
                high - low,
            ),
            radius,
        })
    }

    /// Where it begins along the pull.
    fn low(&self) -> f64 {
        self.frame.origin.dot(self.frame.z)
    }

    /// The part of it between two heights above its lower end.
    fn between(&self, from: f64, to: f64, me: FeatureId) -> Result<Body, Failure> {
        let d = self.frame.z;
        let frame = Frame {
            origin: self.frame.origin + d * from,
            ..self.frame
        };
        let solid = match self.radius {
            Some(r) => make_cylinder(&frame, r, to - from),
            None => make_box(&frame, self.size.x, self.size.y, to - from),
        };
        let solid = solid.map_err(|_| Failure::from("err_mould_border"))?;
        let name = |i: usize| {
            let f = &solid.faces[i];
            let up = f.plane().map_or(0.0, |p| p.normal().dot(d));
            let (role, at) = match up {
                u if u > 0.5 => (Role::EndCap, 0),
                u if u < -0.5 => (Role::StartCap, 0),
                _ => (Role::Side, i as u32),
            };
            FaceName::new(me, role, ElementId(at), 0)
        };
        let names = (0..solid.faces.len()).map(name).collect();
        Ok(Body::new(solid, names))
    }
}

/// `block` parted by `sheet`: what lies before it along the pull and what
/// behind.
fn parted(block: &Body, sheet: &Body, d: DVec3) -> Result<[Body; 2], Failure> {
    let along = sided(&sheet.solid, d).ok_or("err_mould_surface_leans")?;
    let side = |keep: Keep| -> Result<Body, Failure> {
        let made = recent::run("split", &[&block.solid, &sheet.solid], &keep, || {
            split(&block.solid, &sheet.solid, keep)
        });
        match made {
            Ok(made) => {
                let history = &made.history;
                Ok(body::from_history(made.body, history, block, sheet))
            }
            Err(SplitError::NoIntersection | SplitError::Empty | SplitError::NotThrough) => {
                Err("err_mould_surface_short".into())
            }
            Err(_) => Err("err_cut_failed".into()),
        }
    };
    let (front, back) = match along {
        true => (Keep::Front, Keep::Back),
        false => (Keep::Back, Keep::Front),
    };
    Ok([side(front)?, side(back)?])
}

/// `half` of the block without the part, when it comes off along `way`.
/// `outer`: the name of the face it is held by, which looks along `way`.
fn emptied(
    doc: &Document,
    half: &Body,
    part: &Body,
    skin: &Skin,
    way: DVec3,
    outer: &FaceName,
    me: FeatureId,
) -> Result<Body, Failure> {
    let made = recent::run("mould", &[&half.solid, &part.solid], &(), || {
        subtract(&half.solid, &part.solid)
    });
    let made = made.map_err(|_| Failure::from("err_cut_failed"))?;
    let BooleanResult::Solid { solid, history } = made else {
        return Err("err_mould_surface_short".into());
    };
    let names = copied(part.faces.iter().map(|n| (*n, PART)), me);
    let tool = Body::new(part.solid.clone(), names);
    let out = body::from_history(solid, &history, half, &tool);
    if out.solid.lumps.len() != 1 {
        return Err("err_mould_pieces".into());
    }
    let held = |f: usize| out.faces[f].whole() == outer.whole();
    let Some((face, p)) = opening::caught(&out.solid, way, &held) else {
        return Ok(out);
    };
    // Which face of the part it hangs behind.
    let from = &history.faces[face].source;
    let detail = (from.operand == Operand::B)
        .then(|| part.faces.get(from.face))
        .flatten()
        .map(|n| body::face_words(doc, n));
    let key = match skin.free(p, -way) {
        // The other half would get there, were the line elsewhere.
        true => "err_mould_line",
        false => "err_mould_undercut",
    };
    Err(Failure { key, detail })
}

/// Both halves of `x`. `me`: the feature that names the faces.
pub fn halves(
    doc: &Document,
    built: &Build,
    x: &MouldHalves,
    me: Option<FeatureId>,
    body_of: BodyOf,
) -> Result<Halves, Failure> {
    let part = body_of(x.body.ok_or("err_mould_no_body")?).ok_or("err_mould_part")?;
    if part.solid.kind() != Some(BodyKind::Solid) {
        return Err("err_mould_part".into());
    }
    let id = me.unwrap_or(FeatureId(0));
    let d = match &x.pull {
        Some(r) => {
            let owner = r.features().last().and_then(|&f| body_of(f));
            let g = resolve(doc, built, owner.as_deref(), me, r)?;
            let d = g.direction().and_then(|d| d.try_normalize());
            d.ok_or("err_ref_not_direction")?
        }
        None => DVec3::Z,
    };
    let d = if x.reversed { -d } else { d };
    let factors = x.factors().ok_or("err_mould_shrinkage")?;
    let steps = affinity_steps(&(DVec3::ZERO, [DVec3::X, DVec3::Y, DVec3::Z]), factors)?;
    let scaled = |body: &Body| {
        (steps.iter()).try_fold(body.clone(), |b, step| {
            scale_body(doc, &b, step).map_err(|f| match f.key {
                "err_scaling_surface" => Failure {
                    key: "err_mould_round",
                    detail: f.detail,
                },
                _ => f,
            })
        })
    };
    let part = scaled(&part)?;
    let block = Block::around(&part.solid, x, d)?;
    let tall = block.size.z;
    let (upper, lower, height) = match &x.surface {
        Some(r) => {
            let whole = block.between(0.0, tall, id)?;
            let sheet = cutter_sheet(doc, built, r, me, body_of, &whole.solid)?;
            let names = copied(sheet.faces.iter().map(|n| (*n, SURFACE)), id);
            let sheet = Body::new(sheet.solid, names);
            let [a, b] = parted(&whole, &scaled(&sheet)?, d)?;
            (a, b, None)
        }
        None => {
            let [from, to] = line(&part.solid, d).ok_or("err_mould_part")?;
            let at = match x.walls {
                _ if (to - from).abs() <= LEVEL && x.walls != Walls::Height => 0.5 * (from + to),
                Walls::Core => to,
                Walls::Cavity => from,
                Walls::Height => x.height,
            };
            let up = at - block.low();
            if !(up > LEVEL && up < tall - LEVEL) {
                return Err("err_mould_height".into());
            }
            let half = |from, to| block.between(from, to, id);
            (half(up, tall)?, half(0.0, up)?, Some(at))
        }
    };
    let skin = Skin::new(&part.solid);
    let cap = |role| FaceName::new(id, role, ElementId(0), 0);
    let half = |of: &Body, way, role| emptied(doc, of, &part, &skin, way, &cap(role), id);
    let cavity = half(&upper, d, Role::EndCap)?;
    let core = half(&lower, -d, Role::StartCap)?;
    let volumes = add_up(&[&upper, &lower], &part, &cavity, &core)?;
    Ok(Halves {
        cavity,
        core,
        volumes,
        height,
    })
}

/// The halves and the part are together the block.
fn add_up(block: &[&Body; 2], part: &Body, cavity: &Body, core: &Body) -> Result<Volumes, Failure> {
    let of = |b: &Body| solid_properties(&b.solid).ok_or(Failure::from("err_mould_sum"));
    let (a, b) = (of(block[0])?, of(block[1])?);
    let volumes = Volumes {
        part: of(part)?.volume,
        cavity: of(cavity)?.volume,
        core: of(core)?.volume,
    };
    let whole = a.volume + b.volume;
    let off = whole - volumes.part - volumes.cavity - volumes.core;
    match off.abs() <= 1e-6 * whole + 1e-6 * (a.area + b.area) {
        true => Ok(volumes),
        false => Err("err_mould_sum".into()),
    }
}

/// What the body of the cavity begins with.
pub fn tool(
    doc: &Document,
    built: &Build,
    x: &MouldHalves,
    me: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    Ok(halves(doc, built, x, Some(me), body_of)?.cavity)
}

/// The core, for the Piece that begins its body.
pub(crate) fn found(
    doc: &Document,
    built: &Build,
    x: &MouldHalves,
    me: FeatureId,
    body_of: BodyOf,
) -> Option<Vec<Found>> {
    let made = halves(doc, built, x, Some(me), body_of).ok()?;
    Some(vec![Found {
        behind: vec![PARTING],
        body: made.core,
    }])
}

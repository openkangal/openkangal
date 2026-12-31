// SPDX-License-Identifier: AGPL-3.0-or-later
//! A part with the holes of its product in it. All is reckoned in the frame of
//! the part, so parts of one document drilled at the same place share one
//! shape.

use super::{CutId, CutTarget, ProductCut};
use crate::body::{from_history, Body};
use crate::build::{Form, Shape, ShapeData};
use crate::doc::FeatureId;
use crate::naming::{FaceName, Role};
use crate::product::constraint_item;
use crate::sketch::ElementId;
use glam::{DVec2, DVec3};
use kangal_kernel::boolean::{intersect, subtract, BooleanResult, Operand};
use kangal_kernel::brep::Solid;
use kangal_kernel::extents;
use kangal_kernel::geom::Plane;
use kangal_kernel::prism::FaceTag;
use kangal_kernel::profile::{Loop, Region};
use kangal_kernel::revolve::revolve;
use kangal_kernel::tess;
use kangal_kernel::transform::Transform;
use std::f64::consts::TAU;

/// How far a drill begins before its point and ends beyond the part, mm.
pub(super) const BEYOND: f64 = 1.0;
/// The slope of a drill point of 118 degrees.
const POINT: f64 = 1.664279482350518;

/// What a cut is to do to a part.
#[derive(Clone, Copy)]
pub struct Todo<'a> {
    pub cut: &'a ProductCut,
    pub target: &'a CutTarget,
    /// From the frame of the part to that of the product that has the cut.
    pub at: Transform,
}

impl Todo<'_> {
    /// The axis of hole `k` in the frame of the part.
    fn axis(&self, k: usize) -> (DVec3, DVec3) {
        let back = self.at.inverse();
        let p = DVec3::from_array(self.cut.points[k]);
        (back.point(p), back.vector(self.cut.dir()).normalize())
    }

    /// Two that are equal make the same faces of the same part.
    fn key(&self) -> Vec<i64> {
        let mut out = vec![self.cut.id as i64];
        let mm = |v: f64| (v * 1e6).round() as i64;
        let t = self.target;
        let [h0, h1] = t.head.unwrap_or_default();
        out.extend([t.diameter, t.depth.unwrap_or(-1.0), h0, h1].map(mm));
        for k in 0..self.cut.points.len() {
            let (p, d) = self.axis(k);
            out.extend(p.to_array().map(mm));
            out.extend(d.to_array().map(|v| (v * 1e9).round() as i64));
        }
        out
    }
}

/// A part with its holes.
#[derive(Clone, Debug)]
pub struct Drilled {
    base: Shape,
    key: Vec<Vec<i64>>,
    pub shape: Shape,
    /// The cuts that met nothing of it.
    pub missed: Vec<CutId>,
    /// The cuts that could not be made, and why (an i18n key).
    pub failed: Vec<(CutId, &'static str)>,
}

/// `base` with the cuts `todo` made in it, taken from `known` when it was made
/// before.
pub fn drilled(base: &Shape, todo: &[Todo], known: &[Drilled]) -> Drilled {
    let key: Vec<Vec<i64>> = todo.iter().map(Todo::key).collect();
    let same = |d: &&Drilled| Shape::ptr_eq(&d.base, base) && d.key == key;
    if let Some(d) = known.iter().find(same) {
        return d.clone();
    }
    let mut body = Body {
        solid: base.solid.clone(),
        faces: base.faces.clone(),
        merged: base.merged.clone(),
        lone: base.lone.clone(),
    };
    let (mut missed, mut failed) = (Vec::new(), Vec::new());
    for t in todo {
        match bored(&body, t) {
            Ok(Some(with)) => body = with,
            Ok(None) => missed.push(t.cut.id),
            Err(why) => failed.push((t.cut.id, why)),
        }
    }
    let shape = match missed.len() + failed.len() == todo.len() {
        true => base.clone(),
        false => shown(base.feature, body),
    };
    Drilled {
        base: base.clone(),
        key,
        shape,
        missed,
        failed,
    }
}

fn shown(feature: FeatureId, body: Body) -> Shape {
    let mesh = tess::tessellate(&body.solid);
    let form = Form::new(mesh, &body.solid.vertices);
    Shape::new(ShapeData {
        feature,
        solid: body.solid,
        mesh: form.mesh(),
        faces: body.faces,
        merged: body.merged,
        lone: body.lone,
        moved: None,
        index: form.index(),
        from: None,
    })
}

/// `body` with every hole of one cut; `None` when none of them meets it.
fn bored(body: &Body, t: &Todo) -> Result<Option<Body>, &'static str> {
    let mut out: Option<Body> = None;
    for k in 0..t.cut.points.len() {
        let on = out.as_ref().unwrap_or(body);
        let Some(tool) = tool(&on.solid, t, k)? else {
            continue;
        };
        match subtract(&on.solid, &tool.solid).map_err(|_| "err_cut_failed")? {
            BooleanResult::Empty => return Err("err_pcut_nothing_left"),
            BooleanResult::Solid { solid, history } => {
                let mut sources = (history.faces.iter())
                    .flat_map(|f| std::iter::once(&f.source).chain(&f.merged));
                if sources.any(|s| s.operand == Operand::B) {
                    out = Some(from_history(solid, &history, on, &tool));
                }
            }
        }
    }
    Ok(out)
}

/// The drill of hole `k` as far as `solid` needs it; `None` when the part ends
/// before the hole begins or lies beside it.
fn tool(solid: &Solid, t: &Todo, k: usize) -> Result<Option<Body>, &'static str> {
    let (p, d) = t.axis(k);
    let r = 0.5 * t.target.diameter;
    let Some([_, last]) = reach(solid, p, d) else {
        return Ok(None);
    };
    if last <= 0.0 {
        return Ok(None);
    }
    let end = last + BEYOND;
    let through = vec![(0.0, -BEYOND), (r, -BEYOND), (r, end), (0.0, end)];
    if t.target.depth.is_none() && t.target.head.is_none() {
        return named(t, k, p, d, &through).map(Some);
    }
    // Head and depth are measured from where the drill touches the part.
    let probe = named(t, k, p, d, &through)?;
    let first = match intersect(solid, &probe.solid).map_err(|_| "err_cut_failed")? {
        BooleanResult::Empty => return Ok(None),
        BooleanResult::Solid { solid, .. } => match reach(&solid, p, d) {
            Some([first, _]) => first,
            None => return Ok(None),
        },
    };
    let (bottom, tip) = match t.target.depth {
        Some(depth) => (first + depth, first + depth + r / POINT),
        None => (end, end),
    };
    let mut line = vec![(0.0, -BEYOND)];
    if let Some([wide, deep]) = t.target.head {
        let floor = first + deep;
        if floor >= bottom {
            return Err("err_hole_head_depth");
        }
        line.extend([(0.5 * wide, -BEYOND), (0.5 * wide, floor), (r, floor)]);
    } else {
        line.push((r, -BEYOND));
    }
    line.extend([(r, bottom), (0.0, tip)]);
    named(t, k, p, d, &line).map(Some)
}

/// From where to where `solid` reaches along `d`, counted from `p`.
pub(super) fn reach(solid: &Solid, p: DVec3, d: DVec3) -> Option<[f64; 2]> {
    let (spans, _) = extents::along(solid, &[d])?;
    spans.first().map(|s| s.map(|v| v - p.dot(d)))
}

/// The outline `line` (radius, way along the axis) turned about the axis.
pub(super) fn turned(
    p: DVec3,
    d: DVec3,
    line: &[(f64, f64)],
) -> Result<(Solid, Vec<FaceTag>), &'static str> {
    let x = d.any_orthonormal_vector();
    let plane = Plane { origin: p, x, y: d };
    let points: Vec<DVec2> = line.iter().map(|&(r, z)| DVec2::new(r, z)).collect();
    let area = Region {
        outer: Loop::polygon(points, (0..line.len()).collect()),
        holes: Vec::new(),
    };
    revolve(&plane, &[area], DVec2::ZERO, DVec2::Y, TAU).map_err(|_| "err_cut_failed")
}

fn named(
    t: &Todo,
    k: usize,
    p: DVec3,
    d: DVec3,
    line: &[(f64, f64)],
) -> Result<Body, &'static str> {
    let (solid, tags) = turned(p, d, line)?;
    // The sides are counted from the end, so that the wall keeps its name when
    // the hole gets a head.
    let side = |curve: usize| (line.len() - curve) as u32;
    let faces = (tags.iter())
        .map(|tag| match tag {
            FaceTag::Side { curve } => face_id(t.cut.id, k, side(*curve)),
            _ => face_id(t.cut.id, k, 0),
        })
        .collect();
    Ok(Body {
        solid,
        faces,
        merged: Vec::new(),
        lone: Vec::new(),
    })
}

/// The name of a face hole `k` of cut `id` makes in a part. The feature is no
/// feature of the part, but the item of the cut in the product.
pub fn face_id(id: CutId, k: usize, side: u32) -> FaceName {
    let element = ElementId(16 * k as u32 + side);
    FaceName::new(constraint_item(id), Role::Side, element, 0)
}

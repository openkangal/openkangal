// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stamp and Sheet Mark in the core (docs/design/sheetmetal-stamps.md): what
//! their sketches say, their replay on the sheet and the names of their faces.

use super::further::section;
use super::{bend_k, kernel_failure, sheet_of, Sheet, SmMark, SmStamp};
use crate::body::Failure;
use crate::build::Build;
use crate::doc::{Document, FeatureId, SheetMetalParameters};
use crate::naming::{FaceName, Role};
use crate::sketch::{ElementId, Sketch, SketchEntity};
use crate::workshop::StampForm;
use glam::DVec2;
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::Plane;
use kangal_kernel::profile::{Loop, Seg};
use kangal_kernel::sheet::{
    self as ks, Mark, MarkLine, MarkText, SheetPart, Side, StampPlace, StampShape,
};
use std::f64::consts::TAU;

/// The faces of one stamp are numbered from its base on, so far apart.
const PER_STAMP: u32 = 10_000;

fn placed<'a>(
    doc: &'a Document,
    built: &Build,
    id: FeatureId,
) -> Result<(Plane, &'a Sketch), Failure> {
    let sk = doc.sketch(id).ok_or("err_sm_stamp_no_sketch")?;
    let plane = crate::build::profile_plane(doc, built, id).map_err(|_| "err_upstream")?;
    Ok((plane, sk))
}

/// The points of a sketch, construction points left out. The middle of a circle
/// is none: a circle is an outline here.
fn points(sk: &Sketch) -> Vec<(ElementId, DVec2)> {
    let all = sk.profile_elements().into_iter();
    all.filter_map(|e| match e.curve {
        SketchEntity::Point { p } => Some((e.id, p)),
        _ => None,
    })
    .collect()
}

/// Has the sketch lines beside its points?
fn has_lines(sk: &Sketch) -> bool {
    let all = sk.profile_elements();
    all.iter()
        .any(|e| !matches!(e.curve, SketchEntity::Point { .. }))
}

fn side(params: &SheetMetalParameters, x: &SmStamp) -> Side {
    Side {
        depth: x.depth,
        angle: x.angle,
        foot: x.foot(params),
        top: x.top(params),
    }
}

/// The shape at a point.
fn at_a_point(params: &SheetMetalParameters, x: &SmStamp) -> Result<StampShape, Failure> {
    let side = side(params, x);
    let gap = x.gap(params);
    Ok(match x.form {
        StampForm::Dimple => StampShape::Dimple {
            diameter: x.width,
            side,
        },
        StampForm::Field => {
            let (w, l) = (x.width / 2.0, x.length / 2.0);
            let corners = [(-l, -w), (l, -w), (l, w), (-l, w)];
            let corners = corners.map(|c| DVec2::new(c.0, c.1)).to_vec();
            let sharp = Loop::polygon(corners, vec![0, 1, 2, 3]);
            let run = side.run(params.thickness).map_err(kernel_failure)?;
            // The tightest that can be, and a little.
            let least = run.run + side.top + 1.1 * params.thickness;
            let r = x.corner.unwrap_or(least);
            StampShape::Field {
                outline: ks::rounded(&sharp, r).map_err(kernel_failure)?,
                side,
            }
        }
        StampForm::Bead => {
            let half = 0.5 * (x.length - x.width);
            if half <= 1e-6 {
                return Err("err_sm_stamp_short".into());
            }
            StampShape::Bead {
                points: vec![DVec2::new(-half, 0.0), DVec2::new(half, 0.0)],
                segs: vec![Seg::Line],
                width: x.width,
                side,
            }
        }
        StampForm::Louvre => StampShape::Louvre {
            length: x.length,
            width: x.width,
            corner: x.corner,
            side,
            gap,
        },
        StampForm::Bridge => StampShape::Bridge {
            width: x.width,
            span: x.length,
            side,
            gap,
        },
        StampForm::Tab => {
            let radius = x.foot(params);
            let k = bend_k(params, None, radius, x.angle)?;
            StampShape::Tab {
                width: x.width,
                straight: x.length,
                turn: x.angle,
                radius,
                neutral: radius + k.k * params.thickness,
                gap,
            }
        }
        StampForm::Collar => StampShape::Collar {
            diameter: x.width,
            height: x.depth,
            radius: x.foot(params),
        },
        StampForm::PartWay => StampShape::PartWay {
            points: vec![DVec2::ZERO],
            segs: Vec::new(),
            width: x.width,
            depth: x.depth,
        },
    })
}

/// The shapes the lines of the sketch make, in the coordinates of the sketch,
/// each with the element it is named by; none when only its points count.
fn drawn(
    doc: &Document,
    built: &Build,
    params: &SheetMetalParameters,
    sketch: FeatureId,
    sk: &Sketch,
    x: &SmStamp,
) -> Result<Vec<(ElementId, StampShape)>, Failure> {
    if !has_lines(sk) {
        return Ok(Vec::new());
    }
    let side = side(params, x);
    match x.form {
        StampForm::Field => {
            let profile = crate::extrude::profile(doc, built, sketch)?;
            let one = |r: &kangal_kernel::profile::Region| {
                if !r.holes.is_empty() {
                    return Err(Failure::from("err_sm_stamp_ring"));
                }
                let outline = match x.corner {
                    Some(c) => ks::rounded(&r.outer, c).map_err(kernel_failure)?,
                    None => r.outer.clone(),
                };
                let src = r.outer.src.iter();
                let named = src.filter_map(|i| profile.elements.get(*i).copied()).min();
                let named = named.unwrap_or(ElementId(0));
                Ok((named, StampShape::Field { outline, side }))
            };
            profile.regions.iter().map(one).collect()
        }
        StampForm::Bead | StampForm::PartWay => {
            let line = section(doc, built, sketch)?.ok_or("err_sm_stamp_line")?;
            let named = line.elements.iter().copied().min();
            let (points, segs, width) = (line.points, line.segs, x.width);
            let shape = match x.form {
                StampForm::PartWay => StampShape::PartWay {
                    points,
                    segs,
                    width,
                    depth: x.depth,
                },
                _ => StampShape::Bead {
                    points,
                    segs,
                    width,
                    side,
                },
            };
            Ok(vec![(named.unwrap_or(ElementId(0)), shape)])
        }
        _ => Err("err_sm_stamp_points".into()),
    }
}

/// A Stamp on the sheet `before`.
pub(super) fn stamps(
    doc: &Document,
    built: &Build,
    params: &SheetMetalParameters,
    before: &Sheet,
    id: FeatureId,
    x: &SmStamp,
) -> Result<Sheet, Failure> {
    let sketch = x.sketch.ok_or("err_sm_stamp_no_sketch")?;
    let (plane, sk) = placed(doc, built, sketch)?;
    let mut part = before.part.clone();
    let mut names = before.names.clone();
    let mut solid: Option<Solid> = None;
    // Several places of one shape are pressed at once: the solid is made
    // only then.
    let mut press = |part: &mut SheetPart,
                     elements: Vec<ElementId>,
                     shape: &StampShape,
                     places: &[StampPlace]| {
        let tag = names.stamps.len();
        let made = ks::stamp(part, &plane, shape, places, x.reverse, tag);
        let (next, made) = made.map_err(kernel_failure)?;
        *part = next;
        solid = Some(made);
        for element in elements {
            let base = ElementId(element.0.saturating_mul(PER_STAMP));
            names.stamps.push(FaceName::new(id, Role::Side, base, 0));
        }
        Ok::<(), Failure>(())
    };
    let here = [StampPlace {
        at: DVec2::ZERO,
        turn: 0.0,
    }];
    for (element, shape) in drawn(doc, built, params, sketch, sk, x)? {
        press(&mut part, vec![element], &shape, &here)?;
    }
    let places = points(sk);
    if !places.is_empty() {
        let shape = at_a_point(params, x)?;
        let turn = x.turn;
        let at: Vec<_> = places
            .iter()
            .map(|p| StampPlace { at: p.1, turn })
            .collect();
        let elements = places.iter().map(|p| p.0).collect();
        press(&mut part, elements, &shape, &at)?;
    }
    let solid = solid.ok_or("err_sm_stamp_nothing")?;
    let mut sheet = sheet_of(part, names, id, solid);
    if x.form == StampForm::Tab {
        sheet.note = bend_k(params, None, x.foot(params), x.angle)?.note();
    }
    Ok(sheet)
}

/// The lines of an element of a mark.
fn mark_lines(curve: &SketchEntity) -> Result<Vec<MarkLine>, Failure> {
    let arc = |center: DVec2, radius: f64| Seg::Arc {
        center,
        radius,
        ccw: true,
    };
    Ok(match curve {
        SketchEntity::Point { .. } => Vec::new(),
        SketchEntity::Line { a, b } => vec![MarkLine {
            ends: [*a, *b],
            seg: Seg::Line,
        }],
        SketchEntity::Arc { center, start, end } => vec![MarkLine {
            ends: [*start, *end],
            seg: arc(*center, center.distance(*start)),
        }],
        SketchEntity::Circle { center, radius } => {
            let at = |k: usize| *center + DVec2::from_angle(TAU * k as f64 / 3.0) * *radius;
            let third = |k: usize| MarkLine {
                ends: [at(k), at((k + 1) % 3)],
                seg: arc(*center, *radius),
            };
            (0..3).map(third).collect()
        }
        _ => return Err("err_sm_mark_curve".into()),
    })
}

/// A Sheet Mark on the sheet `before`.
pub(super) fn marks(
    doc: &Document,
    built: &Build,
    before: &Sheet,
    id: FeatureId,
    x: &SmMark,
) -> Result<Sheet, Failure> {
    let sketch = x.sketch.ok_or("err_sm_mark_no_sketch")?;
    let (plane, sk) = placed(doc, built, sketch)?;
    let mut lines = Vec::new();
    let mut areas = Vec::new();
    if x.areas {
        areas = crate::extrude::profile(doc, built, sketch)?.regions;
    } else {
        for e in sk.profile_elements() {
            lines.extend(mark_lines(&e.curve)?);
        }
    }
    let texts = match &x.text {
        Some(t) if !t.text.trim().is_empty() => {
            if !(t.height.is_finite() && t.height > 1e-6) {
                return Err("err_sm_mark_height".into());
            }
            let one = |(_, at): (ElementId, DVec2)| MarkText {
                at,
                along: DVec2::from_angle(t.turn),
                height: t.height,
                text: t.text.trim().to_owned(),
            };
            let all: Vec<MarkText> = points(sk).into_iter().map(one).collect();
            if all.is_empty() {
                return Err("err_sm_mark_no_point".into());
            }
            all
        }
        _ => Vec::new(),
    };
    if lines.is_empty() && areas.is_empty() && texts.is_empty() {
        return Err("err_sm_mark_nothing".into());
    }
    let mut names = before.names.clone();
    let mark = Mark {
        tag: names.marks.len(),
        top: true,
        lines,
        areas,
        texts,
        width: x.width,
        depth: x.depth,
    };
    names
        .marks
        .push(FaceName::new(id, Role::Side, ElementId(0), 0));
    let (part, solid) =
        ks::engrave(&before.part, &plane, &mark, x.reverse).map_err(kernel_failure)?;
    Ok(sheet_of(part, names, id, solid))
}

/// The names of the faces of stamps and marks in the folded solid, by face.
pub(super) fn face_names(
    part: &SheetPart,
    names: &super::Names,
    solid: &Solid,
) -> std::collections::HashMap<usize, FaceName> {
    let mut out = std::collections::HashMap::new();
    for (f, w, n, k) in part.stamp_faces(solid) {
        let tag = part.walls[w].stamps[n].tag;
        if let Some(base) = names.stamps.get(tag) {
            let element = ElementId(base.element.0.saturating_add(1 + k as u32));
            out.insert(f, FaceName { element, ..*base });
        }
    }
    for (f, w, n, floor) in part.mark_faces(solid) {
        let tag = part.walls[w].marks[n].tag;
        if let Some(base) = names.marks.get(tag) {
            let element = ElementId(if floor { 1 } else { 2 });
            out.insert(f, FaceName { element, ..*base });
        }
    }
    out
}

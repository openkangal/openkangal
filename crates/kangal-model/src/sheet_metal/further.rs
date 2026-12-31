// SPDX-License-Identifier: AGPL-3.0-or-later
//! Wall in the core beyond the first plate (docs/design/sheetmetal-walls.md):
//! walls from an open line, and a further Wall in the sheet, which grows the
//! wall whose plane it lies in or is joined to the nearest edge by a bend.
//!
//! The walls of a line are named by the line's elements: the wall of element
//! `e` and the bend that leads to it have the faces `10 e + number`, as the
//! wall and bend of a Wall On Edge have by the place of their edge.

use super::{bend_k, kernel_failure, sheet_of, BendBy, Names, Origin, Sheet, PER_EDGE};
use crate::body::Failure;
use crate::build::Build;
use crate::doc::{Document, FeatureId, SheetMetalParameters, SmWall};
use crate::extrude::Profile;
use crate::naming::{FaceName, Role};
use crate::sketch::{ElementId, SketchEntity};
use glam::DVec2;
use kangal_kernel::profile::Seg;
use kangal_kernel::sheet::{self as ks, BendRelief, KFactor};

/// The open line of a sketch.
pub(super) struct Section {
    plane: kangal_kernel::geom::Plane,
    pub points: Vec<DVec2>,
    pub segs: Vec<Seg>,
    pub elements: Vec<ElementId>,
}

/// The sketch as one open line of lines and arcs; `None` when it is none.
pub(super) fn section(
    doc: &Document,
    built: &Build,
    sketch: FeatureId,
) -> Result<Option<Section>, Failure> {
    let Some(sk) = doc.sketch(sketch) else {
        return Err("err_sm_wall_no_sketch".into());
    };
    let plane = crate::build::profile_plane(doc, built, sketch).map_err(|_| "err_upstream")?;
    let Some(chain) = crate::open_chain::open_chain(&sk.profile_elements()) else {
        return Ok(None);
    };
    let mut points = Vec::with_capacity(chain.len() + 1);
    let mut segs = Vec::with_capacity(chain.len());
    for link in &chain {
        let [a, b] = link.ends();
        if points.is_empty() {
            points.push(a);
        }
        points.push(b);
        segs.push(match link.curve {
            SketchEntity::Line { .. } => Seg::Line,
            SketchEntity::Arc { center, start, .. } => Seg::Arc {
                center: *center,
                radius: center.distance(*start),
                ccw: !link.reversed,
            },
            _ => return Err("err_sm_wall_line_curve".into()),
        });
    }
    Ok(Some(Section {
        plane,
        points,
        segs,
        elements: chain.iter().map(|l| l.element).collect(),
    }))
}

/// Is the wall's sketch one open line, so that its lengths count?
pub fn is_open_line(doc: &Document, sketch: FeatureId) -> bool {
    doc.sketch(sketch)
        .is_some_and(|sk| crate::open_chain::open_chain(&sk.profile_elements()).is_some())
}

/// Does a new Wall, or the Wall `editing`, come after another one of its body?
pub fn follows_a_wall(doc: &Document, editing: Option<FeatureId>) -> bool {
    let body = match editing {
        Some(id) => doc.body_of(id),
        None => doc.in_work_body(),
    };
    let Some(body) = body else { return false };
    let before = doc.members(body).into_iter();
    let before = before.take_while(|id| Some(*id) != editing);
    before.filter_map(|id| doc.feature(id)).any(|f| {
        let wall = matches!(f.kind, crate::doc::FeatureKind::SmWall(_));
        wall && !f.deactivated
    })
}

/// The first walls from an open line; `None` when the sketch is none.
pub(super) fn line_walls(
    doc: &Document,
    built: &Build,
    params: &SheetMetalParameters,
    id: FeatureId,
    w: &SmWall,
) -> Result<Option<Sheet>, Failure> {
    let sketch = w.sketch.ok_or("err_sm_wall_no_sketch")?;
    let Some(section) = section(doc, built, sketch)? else {
        return Ok(None);
    };
    let size = w.line.unwrap_or_default();
    if !(size.length.is_finite() && size.back.is_finite() && size.length + size.back > 1e-6) {
        return Err("err_sm_wall_length".into());
    }
    let radius = own_radius(params, w)?;
    let line = ks::line_bends(
        &section.points,
        &section.segs,
        w.side(),
        params.thickness,
        radius,
    )
    .map_err(kernel_failure)?;
    let mut note = None;
    let mut factors = Vec::with_capacity(line.bends.len());
    for b in &line.bends {
        let k = bend_k(params, None, b.radius, b.turn.abs())?;
        note = note.or(k.note());
        factors.push(k.kernel());
    }
    let count = line.straights().len();
    let root = line.root((size.stays.max(1) as usize - 1).min(count - 1));
    let (plate, walls, _) = ks::bent_line(
        &section.plane,
        &line,
        &factors,
        [-size.back, size.length],
        &params.sheet(),
        root,
    )
    .map_err(kernel_failure)?;
    let sources = line.sources();
    let base = |wall: usize| {
        let element = section.elements[sources[wall]].0;
        element.saturating_mul(PER_EDGE)
    };
    let mut names = Names::default();
    for (i, wall) in walls.iter().enumerate() {
        let base = base(*wall);
        names.walls.push(Origin::OnEdge { feature: id, base });
        if i > 0 {
            names.bends.push(BendBy::new(id, base));
        }
    }
    let mut sheet = sheet_of(plate.part, names, id, plate.solid);
    sheet.note = note;
    Ok(Some(sheet))
}

/// The inner radius of the bends a Wall makes itself.
fn own_radius(params: &SheetMetalParameters, w: &SmWall) -> Result<f64, Failure> {
    let radius = w.radius.unwrap_or(params.bend_radius);
    if radius < params.min_bend_radius - kangal_kernel::tol::LINEAR {
        return Err("err_sm_radius_below_min".into());
    }
    Ok(radius)
}

/// A further Wall in the sheet `before`.
pub(super) fn further_wall(
    doc: &Document,
    built: &Build,
    params: &SheetMetalParameters,
    before: &Sheet,
    id: FeatureId,
    w: &SmWall,
) -> Result<Sheet, Failure> {
    let sketch = w.sketch.ok_or("err_sm_wall_no_sketch")?;
    if is_open_line(doc, sketch) {
        return Err("err_sm_wall_line_second".into());
    }
    let profile: Profile = crate::extrude::profile(doc, built, sketch)?;
    let mut region = match profile.regions.as_slice() {
        [] => return Err("err_open_profile".into()),
        [one] => one.clone(),
        _ => return Err("err_sm_wall_domains".into()),
    };
    let mut names = before.names.clone();
    if ks::lies_in_a_wall(&before.part, &profile.plane) {
        // The new edges are named by the elements of the sketch.
        for l in std::iter::once(&mut region.outer).chain(&mut region.holes) {
            for src in &mut l.src {
                let element = profile.elements.get(*src).copied();
                let element = element.unwrap_or(ElementId(0));
                names.edges.push(FaceName::new(id, Role::Side, element, 0));
                *src = ks::CORNER_SRC + names.edges.len() - 1;
            }
        }
        let made = ks::tab(&before.part, &profile.plane, &region).map_err(kernel_failure)?;
        return Ok(sheet_of(made.0, names, id, made.1));
    }
    let radius = own_radius(params, w)?;
    let elements = profile.elements.clone();
    let cap = (region.outer.src.iter())
        .filter_map(|&i| elements.get(i).copied())
        .min()
        .unwrap_or(ElementId(0));
    let stand = |k: KFactor, relief: BendRelief| {
        ks::stand_plate(
            &before.part,
            &profile.plane,
            &region,
            w.side(),
            radius,
            k,
            relief,
        )
        .map_err(kernel_failure)
    };
    // Its turn follows from the two planes, and the K factor from the turn.
    let turn = stand(KFactor::Value(0.0), BendRelief::None)?.0.bend.angle;
    let k = bend_k(params, None, radius, turn)?;
    let relief = super::SmLimits::default().relief_of(params);
    let (made, _) = stand(k.kernel(), relief)?;
    names.walls.push(Origin::Sketch {
        feature: id,
        cap,
        elements,
    });
    names.bends.push(BendBy::new(id, 0));
    let mut sheet = sheet_of(made.part, names, id, made.solid);
    sheet.note = k.note();
    Ok(sheet)
}

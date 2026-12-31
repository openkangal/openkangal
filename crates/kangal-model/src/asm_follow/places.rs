// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where rows and twins want their components.

use super::{Followed, PlaceKey, Row, RowMotion, Spaced, Twin, TwinWay};
use crate::asm_constraint::{Element, ElementRef};
use crate::asm_flexible::AsBuilt;
use crate::asm_mirror::{across, placed};
use crate::product::{ComponentId, Product};
use glam::DVec3;
use kangal_kernel::geom::Plane;
use kangal_kernel::transform::Transform;

/// A place and where each original of the row goes there, in the frame of the
/// product at the top.
pub type Place = (PlaceKey, Vec<Transform>);

/// The frame of the product that holds component `c`.
pub fn holder(p: &Product, c: ComponentId) -> Option<Transform> {
    match p.parent_of(c) {
        Some(h) => p.world(h),
        None => Some(Transform::identity()),
    }
}

/// Element `e` where its component is now; the view shows it where it was.
pub fn element_now(p: &Product, built: &AsBuilt, e: &ElementRef) -> Option<Element> {
    let shown = built.element(e)?;
    let seat = p.seat(e);
    let was = built.placed.world(seat).unwrap_or_default();
    Some(shown.moved(&was.inverse().then(&p.world(seat)?)))
}

/// The line an element gives: its axis, or the normal of a face.
pub fn line_of(e: &Element) -> Option<(DVec3, DVec3)> {
    match *e {
        Element::Plane { origin, normal } => Some((origin, normal)),
        Element::Frame { origin, z, .. } => Some((origin, z)),
        _ => e.axis(),
    }
}

/// The places of a row with a number and a pitch, the original left out. Axes
/// and motions are those of the product that holds the originals.
pub fn spaced(
    p: &Product,
    of: &[ComponentId],
    s: &Spaced,
    line: Option<Element>,
) -> Result<Vec<Place>, &'static str> {
    let first = *of.first().ok_or("err_asm_mi_component")?;
    let frame = holder(p, first).ok_or("err_asm_mi_component")?;
    let back = frame.inverse();
    let worlds: Option<Vec<Transform>> = of.iter().map(|c| p.world(*c)).collect();
    let worlds = worlds.ok_or("err_asm_mi_component")?;
    let line = match line {
        Some(e) => Some(line_of(&e.moved(&back)).ok_or("err_asm_mi_direction")?),
        None => None,
    };
    let at = back.point(worlds[0].translation);
    let motions = s.settings.places(at, line)?;
    let whole = |m: &Transform| back.then(m).then(&frame);
    Ok(motions
        .into_iter()
        .map(|(key, m)| {
            let m = whole(&m);
            (key, worlds.iter().map(|w| w.then(&m)).collect())
        })
        .collect())
}

/// The places of `row`, but its originals'. `Ok(None)`: the workspace has not
/// looked into the patterned part yet.
pub fn of_row(
    p: &Product,
    row: &Row,
    known: &Followed,
    built: &AsBuilt,
) -> Result<Option<Vec<Place>>, &'static str> {
    let on = match &row.motion {
        RowMotion::Spaced(s) => {
            let line = match &s.line {
                Some(e) => Some(element_now(p, built, e).ok_or("asm_broken_element")?),
                None => None,
            };
            return spaced(p, &row.of, s, line).map(Some);
        }
        RowMotion::Pattern(on) => on,
    };
    let Some((_, found)) = known.patterns.iter().find(|(id, _)| *id == row.id) else {
        return Ok(None);
    };
    let found = found.as_ref().map_err(|key| *key)?;
    let part = p.world(on.component).ok_or("err_asm_reuse_part")?;
    let part = found.inside.then(&part);
    let from = found.places.iter().find(|(n, _)| *n == on.base);
    // The hole the originals sit in is gone: which one they belong to now is
    // for a person to say.
    let from = from.ok_or("err_row_original_gone")?.1.inverse();
    let back = part.inverse();
    let worlds: Option<Vec<Transform>> = row.of.iter().map(|c| p.world(*c)).collect();
    let worlds = worlds.ok_or("err_asm_mi_component")?;
    Ok(Some(
        found
            .places
            .iter()
            .filter(|(n, _)| *n != on.base)
            .map(|(n, motion)| {
                let step = back.then(&from).then(motion).then(&part);
                ([*n, 0], worlds.iter().map(|w| w.then(&step)).collect())
            })
            .collect(),
    ))
}

/// The plane of `twin` as it is now.
fn plane(p: &Product, twin: &Twin, built: &AsBuilt) -> Result<Plane, &'static str> {
    match &twin.on {
        Some(e) => match element_now(p, built, e).ok_or("asm_broken_element")? {
            Element::Plane { origin, normal } => Ok(across(origin, normal)),
            _ => Err("err_asm_sym_pick"),
        },
        None => Ok(across(twin.origin, twin.normal)),
    }
}

/// The mirror of the part in its own frame that belongs to a way.
pub fn own_mirror(way: TwinWay, own: Option<(DVec3, DVec3)>) -> Option<Transform> {
    Some(Transform::mirror(&match way {
        TwinWay::Mirrored => Plane::YZ,
        TwinWay::Moved => Plane::XY,
        TwinWay::Turned => {
            let (origin, normal) = own?;
            across(origin, normal)
        }
    }))
}

/// Where the image of `twin` goes. `Ok(None)`: not known yet.
pub fn of_twin(
    p: &Product,
    twin: &Twin,
    known: &Followed,
    built: &AsBuilt,
) -> Result<Option<Transform>, &'static str> {
    let own = match twin.way {
        TwinWay::Turned => match known.own_planes.iter().find(|(id, _)| *id == twin.id) {
            Some((_, own)) => Some(own.ok_or("err_twin_not_own")?),
            None => return Ok(None),
        },
        _ => None,
    };
    let own = own_mirror(twin.way, own).ok_or("err_twin_not_own")?;
    let over = plane(p, twin, built)?;
    let world = p.world(twin.of).ok_or("err_asm_sym_part")?;
    Ok(Some(placed(&world, &Transform::mirror(&over), &own)))
}

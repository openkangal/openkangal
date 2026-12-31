// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pressures that differ from place to place, and bodies stiffer in one place
//! than in another or with a stress of their own, as the engine takes them
//! (docs/design/values-by-place.md).

use crate::analysis::{AnalysedBody, Item, Load, OffPoints, Ready, Support, Varies, VariesBy};
use crate::analysis_axes::{directions, in_part};
use crate::analysis_case::MM;
use crate::analysis_structure::condition;
use crate::build::Shape;
use crate::units::Quantity;
use glam::DVec3;
use kangal_analysis::structure::{
    BodyFace, ByPlace, Holes, Load as Acting, PlaceValue, Spread, Structure, Sums,
};
use kangal_analysis::{AnalysisError, Meshed};
use std::sync::Arc;

/// The load `item` stands for; `None`: it is the same everywhere. `face_of`
/// finds the face a support is on, and its solid.
pub(crate) fn load<'s>(
    item: &Item<Load>,
    supports: &[Support],
    face_of: impl Fn(&Support) -> Option<(BodyFace, &'s Shape)>,
) -> Result<Option<Acting>, AnalysisError> {
    let (Some(own), Load::Pressure(factor)) = (&item.varies, item.what) else {
        return Ok(None);
    };
    let refused = |why: String| condition(format!("{}: {why}", item.name));
    let mut all: Vec<(BodyFace, &Shape)> = Vec::new();
    for support in supports.iter().filter(|s| s.edge.is_none()) {
        all.extend(face_of(support).filter(|f| all.iter().all(|o| o.0 != f.0)));
    }
    let (ready, axes) = on_faces(own, &all, Quantity::Pressure).map_err(refused)?;
    let sums = own.sums.map(|[a, b, c, d, e, f]| Sums {
        force: in_part(axes, [a, b, c]),
        about: own.at.map_or(DVec3::ZERO, DVec3::from),
        moment: in_part(axes, [d, e, f]) * MM,
    });
    Ok(Some(Acting::Spread(Arc::new(Spread {
        name: item.name.clone(),
        faces: all.iter().map(|f| f.0).collect(),
        pressure: PlaceValue::new(move |p| ready.at(p)),
        factor,
        sums,
    }))))
}

/// The values of `own` on `faces`, and the directions they are told along; or
/// why there are none.
fn on_faces(
    own: &Varies,
    faces: &[(BodyFace, &Shape)],
    quantity: Quantity,
) -> Result<(Ready, [DVec3; 3]), String> {
    let &(first, solid) = faces.first().ok_or("it is on no face")?;
    let axes = directions(solid, own.axes, Some(first.face))
        .ok_or("it takes the directions of its first face, which is neither flat nor round")?;
    let ready = own.ready(axes, quantity)?;
    if matches!(own.by, VariesBy::Points { beyond, .. } if beyond == OffPoints::Refused) {
        if let Some(unit) = ready.other_unit(&corners(faces)) {
            return Err(format!(
                "the places of its table seem to be in {unit}, not in mm: turn them into mm"
            ));
        }
    }
    Ok((ready, axes))
}

/// The values a load of heat takes on `faces`; `None`: it is the same everywhere.
pub(crate) fn of_heat(
    item: &Item<Load>,
    faces: &[(BodyFace, &Shape)],
) -> Result<Option<Ready>, AnalysisError> {
    let (Some(own), Some(quantity)) = (&item.varies, item.what.varies_in()) else {
        return Ok(None);
    };
    let refused = |why: String| condition(format!("{}: {why}", item.name));
    let (ready, _) = on_faces(own, faces, quantity).map_err(refused)?;
    Ok(Some(ready))
}

/// The corners of the drawn triangles of `faces`.
fn corners(faces: &[(BodyFace, &Shape)]) -> Vec<DVec3> {
    let mut out = Vec::new();
    for (face, solid) in faces {
        let own = solid.mesh.tris.iter();
        let own = own.filter(|t| t.face as usize == face.face);
        out.extend(own.flat_map(|t| t.p));
    }
    out
}

/// How many times as stiff body `b` is at a place, when it says so.
pub(crate) fn stiffer(b: &AnalysedBody) -> Result<Option<PlaceValue>, AnalysisError> {
    let own = b.stiffer.as_ref().map(times).transpose();
    own.map_err(|why| condition(format!("{}: {why}", b.name)))
}

/// `law` as body `b` says: stiffer by the place, and with its stress.
pub(crate) fn placed(mut law: ByPlace, b: &AnalysedBody) -> Result<ByPlace, AnalysisError> {
    if let Some(own) = stiffer(b)? {
        law = law.stiffer(own);
    }
    if let Some(stress) = b.locked {
        law = law.locked(stress);
    }
    if let Some(own) = &b.flaws {
        law = law.holed(Arc::new(Holes {
            places: own.places().map(DVec3::from).collect(),
            each: own.each(),
            widest: own.widest(),
        }));
    }
    Ok(law)
}

fn times(own: &Varies) -> Result<PlaceValue, String> {
    let axes = own.axes.directions().ok_or(
        "how stiff it is takes the directions of a face, which a body does not have: take those \
         of the part",
    )?;
    let ready = own.ready(axes.map(DVec3::from), Quantity::Real)?;
    Ok(PlaceValue::new(move |p| ready.at(p)))
}

/// What the holes in the bodies of `structure` make of the meshes `on`, a line
/// for each.
pub(crate) fn holes_told(
    structure: &Structure,
    on: &[&Meshed],
) -> Result<Vec<String>, AnalysisError> {
    let mut out = Vec::new();
    for (body, mesh) in structure.bodies.iter().zip(on) {
        let own = body.by_place.as_ref().map(|law| law.holes_told(mesh));
        if let Some(told) = own.transpose()?.flatten() {
            out.push(format!("{}: {told}", body.name));
        }
    }
    Ok(out)
}

/// What the pressures of `loads` that differ from place to place come to on
/// the meshes `on`, a line for each.
pub(crate) fn told(loads: &[Acting], on: &[&Meshed]) -> Result<Vec<String>, AnalysisError> {
    let mut out = Vec::new();
    for l in loads {
        let Acting::Spread(own) = l else { continue };
        let told = own.told_on(on)?;
        let (force, moment) = (told.sums.force, told.sums.moment / MM);
        let about = told.sums.about;
        let mut line = format!(
            "{} comes to {:.6} N ({:.6}, {:.6}, {:.6}) and ({:.6}, {:.6}, {:.6}) N\u{b7}m about \
             ({}, {}, {}) mm",
            own.name,
            force.length(),
            force.x,
            force.y,
            force.z,
            moment.x,
            moment.y,
            moment.z,
            about.x,
            about.y,
            about.z
        );
        if told.mended > 0.0 {
            line += &format!(
                "; its pressures were changed by up to {:.2} % for that",
                100.0 * told.mended
            );
        }
        if told.missing {
            line += "; its faces cannot give all of the force and moment asked for";
        }
        if told.coarse {
            line += "; the mesh is coarse for how fast it changes: the force changes by more than \
                     1 % with more places";
        }
        out.push(line);
    }
    Ok(out)
}

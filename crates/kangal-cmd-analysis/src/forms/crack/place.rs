// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the Crack Place of a study is, read from the stresses of the case
//! that goes in.

use super::why;
use crate::analysis::{Filled, Load, LoadForm, CRACK_PLACE, LOADED, SOLUTION};
use crate::analysis_case::faces;
use crate::engines::{BodyOf, Job};
use glam::DVec3;
use kangal_analysis::AnalysisError;
use kangal_crack::{Place, Stressed};

/// The Crack Place of the study and the faces it is on, for each body.
pub(super) fn asked(
    job: &Job,
    bodies: &[BodyOf],
) -> Result<Option<(Filled<LoadForm>, usize, Vec<usize>)>, AnalysisError> {
    let own = job.study.loads.iter().filter_map(|l| match l.what {
        Load::Form(f) if f.of.id == CRACK_PLACE.id => Some((l, f)),
        _ => None,
    });
    let all: Vec<_> = own.collect();
    let (item, form) = match all.as_slice() {
        [] => return Ok(None),
        [one] => *one,
        _ => return Err(why("a case is about one crack: make a case for each place")),
    };
    let on = job.a.with_groups(&item.supports, &item.groups);
    let mut found = (bodies.iter().enumerate())
        .map(|(i, b)| (i, faces(b.solid, &on)))
        .filter(|(_, f)| !f.is_empty());
    let (body, faces) = found
        .next()
        .ok_or_else(|| why(format!("{} is on no face of the bodies", item.name)))?;
    match found.next() {
        Some(_) => Err(why(format!(
            "{} is on faces of several bodies: a crack is in one",
            item.name
        ))),
        None => Ok(Some((form, body, faces))),
    }
}

/// The body the crack is in; the first one when nothing says it.
pub(super) fn body_of(job: &Job, bodies: &[BodyOf]) -> Result<usize, AnalysisError> {
    Ok(asked(job, bodies)?.map_or(0, |a| a.1))
}

/// The wall under the crack with the stress of the case that goes in.
pub(super) fn read(job: &Job, bodies: &[BodyOf]) -> Result<Place, AnalysisError> {
    let fed = job
        .fed
        .iter()
        .find(|f| [SOLUTION, LOADED].contains(&f.input.what.as_str()));
    let fed = fed.ok_or_else(|| {
        why("choose the case with the stresses, or type the stress in the settings of this one")
    })?;
    let (form, body, on) = asked(job, bodies)?
        .ok_or_else(|| why("say where the crack is with a Crack Place on its faces"))?;
    let gone = || why("the case with the stresses has none here: compute that one again");
    let skin = &fed.fields.skin;
    let stress = &fed.fields.steps.first().ok_or_else(gone)?.stress;
    let solved = &fed.solution.bodies;
    let (nodes, triangles) = match bodies[body].id {
        None => ([0, skin.nodes.len()], [0, skin.triangles.len()]),
        Some(id) => {
            let own = solved.iter().find(|b| b.body == id).ok_or_else(gone)?;
            (own.nodes, own.skin)
        }
    };
    let stress = stress.get(nodes[0]..nodes[1]).ok_or_else(gone)?;
    let stress: Vec<[f64; 6]> = stress
        .iter()
        .map(|s| s.map(|v| fed.input.factor * v))
        .collect();
    let own = skin.triangles.get(triangles[0]..triangles[1]);
    let own: Vec<[u32; 3]> = own
        .ok_or_else(gone)?
        .iter()
        .map(|t| t.map(|n| n - nodes[0] as u32))
        .collect();
    let part = Stressed {
        nodes: &skin.nodes[nodes[0]..nodes[1]],
        stress: &stress,
        triangles: &own,
    };
    let s = &form.settings;
    let spot = if s.chosen("at") == "point" {
        part.nearest(DVec3::new(s.get("x"), s.get("y"), s.get("z")))
    } else {
        let of_faces = skin.faces.get(triangles[0]..triangles[1]);
        let of_faces = of_faces.ok_or_else(gone)?.iter().enumerate();
        let on: Vec<usize> = of_faces
            .filter(|(_, f)| on.contains(&(**f as usize)))
            .map(|(t, _)| t)
            .collect();
        part.hardest_pulled(&on)
    };
    let opens = match s.chosen("opens") {
        "x" => Some(DVec3::X),
        "y" => Some(DVec3::Y),
        "z" => Some(DVec3::Z),
        _ => None,
    };
    Ok(part.wall(spot?, opens)?)
}

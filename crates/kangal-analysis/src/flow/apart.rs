// SPDX-License-Identifier: AGPL-3.0-or-later
//! Several fluids in passages of their own: which passage has which.

use super::case::{Does, FlowCase, Passes, Stirred};
use super::conditions::Closed;
use super::skins::Rows;
use super::zones::ZoneDoes;
use crate::AnalysisError;
use kangal_flow::{Mesh, Other, Place, Swells};
use std::collections::BTreeMap;

fn refused(why: String) -> AnalysisError {
    AnalysisError::Condition(why)
}

/// What does not go together with fluids that change or with several, by name.
pub(super) fn check(case: &FlowCase) -> Result<(), AnalysisError> {
    let matter = &case.matter;
    let swells = matter.changes.swells != Swells::No
        || (matter.others.iter()).any(|o| o.changes.swells != Swells::No);
    let drawn = |p: &Passes| matches!(p, Passes::Speed(v) | Passes::Volume(v) if *v < 0.0);
    if swells && case.ends.iter().any(|e| drawn(&e.passes)) {
        return Err(refused(
            "the density follows the temperature, so how much is drawn out by a speed or a volume \
             is not told before it is known how warm it is: give that end as a mass or as an opening"
                .into(),
        ));
    }
    let holds = |z: &super::InZone| matches!(z.does, ZoneDoes::Holds { .. });
    let shears = matter.changes.shear.is_some();
    if shears && case.time.is_some() {
        return Err(refused(
            "a liquid that thins or thickens with shear is computed in its steady flow only: \
             switch the steps in time off"
                .into(),
        ));
    }
    if shears && case.turbulence == Stirred::Always {
        return Err(refused(
            "a liquid that thins or thickens with shear is computed in laminar flow only: how its \
             eddies rub is not known"
                .into(),
        ));
    }
    if shears && case.zones.iter().any(holds) {
        return Err(refused(
            "how a filter holds up a liquid that thins or thickens with shear is not known: take \
             one of them away"
                .into(),
        ));
    }
    if (swells || shears) && case.grains.is_some() {
        return Err(refused(
            "grains are followed in a fluid of one density and one viscosity: switch them off, or \
             that its density follows its temperature or its viscosity its shear"
                .into(),
        ));
    }
    if matter.others.is_empty() {
        return Ok(());
    }
    let with = |what: &str| {
        Err(refused(format!(
            "with several fluids {what}: compute each fluid by itself for that"
        )))
    };
    if case.walls.iter().any(|w| matches!(w.does, Does::Blows(_))) {
        return with("no wall blows");
    }
    if case.zones.iter().any(holds) {
        return with("there are no filters");
    }
    if case.grains.is_some() {
        return with("no grains are followed");
    }
    if let Some(o) = matter.others.iter().find(|o| o.faces.is_empty()) {
        return Err(refused(format!(
            "{}: pick a wall or an end of the passage it fills",
            o.name
        )));
    }
    Ok(())
}

/// The walls and openings that belong to `number` of the other fluids.
fn places(case: &FlowCase, closed: &Closed, rows: &Rows, number: usize) -> Vec<Place> {
    let faces = &case.matter.others[number].faces;
    let mut out: Vec<Place> = (faces.iter())
        .filter_map(|f| rows.wall(f.body, f.face))
        .map(Place::Wall)
        .collect();
    let of_end = |end: usize| case.ends[end].faces.iter().any(|f| faces.contains(f));
    let own = closed.openings.iter().filter(|o| of_end(o.end));
    out.extend(own.map(|o| Place::Opening(o.plane.id)));
    out
}

/// The other fluids for the solver. Of the places picked only those count that touch the
/// fluid: a flat face with a hole stands for the hole.
pub(super) fn others(
    case: &FlowCase,
    closed: &Closed,
    rows: &Rows,
    mesh: &Mesh,
) -> Result<Vec<Other>, AnalysisError> {
    let touched = mesh.places();
    (case.matter.others.iter().enumerate())
        .map(|(k, o)| {
            let mut at = places(case, closed, rows, k);
            at.retain(|p| touched.binary_search(p).is_ok());
            if at.is_empty() {
                return Err(refused(format!(
                    "{}: none of its faces touches a passage",
                    o.name
                )));
            }
            Ok(Other {
                at,
                fluid: o.fluid,
                changes: o.changes.clone(),
            })
        })
        .collect()
}

/// Tells each opening which fluid passes it.
pub(super) fn tell(closed: &mut Closed, others: &[Other], mesh: &Mesh) {
    if others.is_empty() {
        return;
    }
    let mut of: Vec<u32> = (0..mesh.fluid as u32).collect();
    fn first(of: &mut [u32], mut i: u32) -> u32 {
        while of[i as usize] != i {
            of[i as usize] = of[of[i as usize] as usize];
            i = of[i as usize];
        }
        i
    }
    for f in &mesh.faces {
        let (a, b) = (first(&mut of, f.from), first(&mut of, f.to));
        of[a.max(b) as usize] = a.min(b);
    }
    // The rooms of each place; one is enough for an opening.
    let mut rooms: BTreeMap<Place, Vec<u32>> = BTreeMap::new();
    for b in &mesh.bounds {
        let room = first(&mut of, b.cell);
        let own = rooms.entry(b.place).or_default();
        if !own.contains(&room) {
            own.push(room);
        }
    }
    let at = |p: &Place| rooms.get(p).map_or(&[][..], |r| &r[..]);
    for o in &mut closed.openings {
        let own = at(&Place::Opening(o.plane.id));
        let fills = |other: &Other| {
            let mut all = other.at.iter().flat_map(at);
            all.any(|r| own.contains(r))
        };
        o.fluid = others.iter().position(fills).map_or(0, |k| k + 1);
    }
}

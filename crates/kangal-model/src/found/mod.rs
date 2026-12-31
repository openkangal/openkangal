// SPDX-License-Identifier: AGPL-3.0-or-later
//! Features found in a solid that has none (docs/design/found-features.md):
//! holes, pockets, bosses, rounds and chamfers are taken out of it one after the
//! other, and each is made again as an ordinary feature. Only what then gives the
//! very same solid counts as found; the rest stays faces of the solid, with the
//! reason.
//!
//! What is left after all of them went is a plain solid. Put on it in the
//! opposite order, the features give the solid that was read: **a** way it can
//! have been drawn, not the one it was.

mod place;
mod plan;
#[cfg(test)]
mod tests;

pub use plan::Plan;

use crate::body::Body;
use crate::build::build_cached;
use crate::doc::{Document, FeatureId, FeatureKind};
use crate::import::{DatumSolid, StoredSolid};
use crate::naming::{FaceName, SubName, SubRef};
use crate::update::UpdateCache;
use kangal_kernel::brep::{FaceId, Solid};
use kangal_kernel::defeature::{remove_faces, HealedFace};
use kangal_kernel::detail::{area_of, find_features, is_same, Detail, Kind, Odd};
use kangal_kernel::tess::tessellate;

/// Sizes that differ by less are one, mm.
const SAME: f64 = 1e-4;

/// A length or an angle (radians) of what was found, with the key of its word.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub key: &'static str,
    pub value: f64,
    pub is_angle: bool,
}

/// One row of what was found.
#[derive(Clone, Debug, PartialEq)]
pub struct One {
    /// The key of its name.
    pub what: &'static str,
    /// So many alike, made by one feature.
    pub count: usize,
    pub sizes: Vec<Size>,
    /// Its faces in the solid that was looked at.
    pub faces: Vec<FaceName>,
    /// Why it stays faces of the solid; `None`: proved.
    pub stays: Option<&'static str>,
}

/// What [`find`] saw.
#[derive(Clone, Debug)]
pub struct Found {
    /// Those proved, in the order they were taken out, then those that stay.
    pub list: Vec<One>,
    /// How to make those proved, in the same order.
    plans: Vec<Plan>,
    /// The solid without them.
    rest: Solid,
}

/// The solid without what was taken out so far, and which face of the first
/// solid each of its faces is.
struct Now {
    solid: Solid,
    was: Vec<FaceId>,
}

/// Those alike that go together.
type Group = Vec<Detail>;

/// A quarter of the smallest side of the box around the solid: larger rounds
/// belong to its outline.
pub fn largest_round(body: &Body) -> f64 {
    let room = crate::body::extents(&body.solid);
    room.map_or(1.0, |(lo, hi)| 0.25 * (hi - lo).min_element())
}

/// The features of `body`, rounds and chamfers up to `round`. `only`: of these
/// alone, each by its faces, as an earlier list gave them. `goes_on` is asked
/// before each and stops the search when false; `None` then.
pub fn find(
    body: &Body,
    round: f64,
    only: Option<&[Vec<FaceName>]>,
    goes_on: &mut dyn FnMut() -> bool,
) -> Option<Found> {
    let mut now = Now {
        solid: body.solid.clone(),
        was: (0..body.solid.faces.len()).collect(),
    };
    let names = |was: &[FaceId]| -> Vec<FaceName> {
        let name = |f: &FaceId| match body.named().name_of(SubRef::Face(*f)) {
            SubName::Face(name) => Some(name),
            _ => None,
        };
        was.iter().filter_map(name).collect()
    };
    let is_wanted = |was: &[FaceId]| {
        only.is_none_or(|sets| {
            let own = names(was);
            sets.iter().any(|s| own.iter().all(|n| s.contains(n)))
        })
    };
    let mut proved: Vec<One> = Vec::new();
    let mut plans = Vec::new();
    // What stays as things are, by its faces in the first solid.
    let mut stay: Vec<(Vec<FaceId>, One)> = Vec::new();
    loop {
        let (mut went, mut tried) = (false, false);
        let start = now.was.clone();
        let whole = now.solid.clone();
        let mesh = tessellate(&whole);
        let was = |faces: &[FaceId]| sorted(faces.iter().map(|f| start[*f]).collect());
        let looked_into: Vec<Vec<FaceId>> = (stay.iter())
            .map(|(own, _)| {
                (0..start.len())
                    .filter(|f| own.contains(&start[*f]))
                    .collect()
            })
            .collect();
        let fresh = |d: &Detail| !stay.iter().any(|(own, _)| *own == was(&d.faces));
        let mut all = find_features(&whole, &mesh, round, &looked_into);
        all.retain(fresh);
        // Each face of the start of this round, as it is now.
        let mut at: Vec<Vec<FaceId>> = (0..start.len()).map(|f| vec![f]).collect();
        let (wanted, left): (Vec<_>, Vec<_>) =
            all.into_iter().partition(|d| is_wanted(&was(&d.faces)));
        for d in left {
            let own = was(&d.faces);
            let one = plan::row(
                &whole,
                std::slice::from_ref(&d),
                names(&own),
                Some("found_left"),
            );
            stay.push((own, one));
            tried = true;
        }
        let mut queue: Vec<Group> = groups(&whole, wanted);
        queue.reverse();
        while let Some(group) = queue.pop() {
            if !goes_on() {
                return None;
            }
            let as_now = |d: &Detail| Detail {
                faces: sorted(d.faces.iter().flat_map(|f| at[*f].clone()).collect()),
                ..d.clone()
            };
            let today: Vec<Detail> = group.iter().map(as_now).collect();
            if today.iter().any(|d| d.faces.is_empty()) {
                // It went with another.
                continue;
            }
            match take(&now, &today) {
                Ok((plan, next, became)) => {
                    let own = was(&group
                        .iter()
                        .flat_map(|d| d.faces.clone())
                        .collect::<Vec<_>>());
                    proved.push(plan::row(&now.solid, &today, names(&own), None));
                    plans.push(plan);
                    for f in &mut at {
                        *f = f.iter().flat_map(|g| became[*g].clone()).collect();
                    }
                    now = next;
                    went = true;
                }
                Err(_) if group.len() > 1 => {
                    queue.extend(group.into_iter().rev().map(|d| vec![d]));
                }
                Err(why) => {
                    let own = was(&group[0].faces);
                    let one = plan::row(&now.solid, &today, names(&own), Some(why));
                    stay.push((own, one));
                    tried = true;
                }
            }
        }
        if went {
            // Another may go now that these are gone; what the person left
            // stays left.
            stay.retain(|(_, one)| one.stays == Some("found_left"));
        } else if !tried {
            break;
        }
    }
    let list = proved.into_iter().chain(stay.into_iter().map(|s| s.1));
    Some(Found {
        list: list.collect(),
        plans,
        rest: now.solid,
    })
}

fn sorted(mut faces: Vec<FaceId>) -> Vec<FaceId> {
    faces.sort_unstable();
    faces.dedup();
    faces
}

/// Holes alike on one face, rounds of one radius and chamfers of one width go
/// together: one value then changes them all.
fn groups(solid: &Solid, all: Vec<Detail>) -> Vec<Group> {
    let hollow = |d: &Detail| solid.faces[d.faces[0]].reversed;
    let near = |a: f64, b: f64| (a - b).abs() < SAME;
    let alike = |a: &Detail, b: &Detail| {
        a.kind == b.kind
            && near(a.size, b.size)
            && match a.kind {
                Kind::Hole => plan::are_alike(solid, a, b),
                Kind::Round => hollow(a) == hollow(b),
                Kind::Chamfer => true,
                Kind::Sunk | Kind::Raised | Kind::Sliver => false,
            }
    };
    let mut out: Vec<Group> = Vec::new();
    for d in all {
        match out.iter_mut().find(|g| alike(&g[0], &d)) {
            Some(g) => g.push(d),
            None => out.push(vec![d]),
        }
    }
    out
}

/// Takes `group` out of the solid and tries to make it again. The way to make
/// it, the solid without it and what each face became; else why not.
fn take(now: &Now, group: &[Detail]) -> Result<(Plan, Now, Vec<Vec<FaceId>>), &'static str> {
    let whole = &now.solid;
    let faces = sorted(group.iter().flat_map(|d| d.faces.clone()).collect());
    let read = plan::read(whole, group)?;
    let healed = remove_faces(whole, &faces).map_err(|_| "found_open")?;
    let from = |o: &HealedFace| match *o {
        HealedFace::Input { face, .. } => face,
        HealedFace::Extended { neighbour } => neighbour,
        HealedFace::Replacing { face } => face,
    };
    let from: Vec<FaceId> = healed.faces.iter().map(from).collect();
    let area = area_of(whole, &faces);
    let plans = plan::plans(whole, &healed.solid, &from, read)?;
    let plan = plans
        .into_iter()
        .find(|p| is_proved(p, &healed.solid, whole, area))
        .ok_or("found_other")?;
    let mut became = vec![Vec::new(); whole.faces.len()];
    for (i, o) in healed.faces.iter().enumerate() {
        if let HealedFace::Input { face, .. } = *o {
            became[face].push(i);
        }
    }
    let next = Now {
        was: from.iter().map(|f| now.was[*f]).collect(),
        solid: healed.solid,
    };
    Ok((plan, next, became))
}

/// Does `plan` make `whole` out of `rest`? It is tried with the very features the
/// part will have. `area`: of the faces that went.
fn is_proved(plan: &Plan, rest: &Solid, whole: &Solid, area: f64) -> bool {
    let mut doc = Document::new();
    let home = doc.add_body();
    let Some(datum) = datum(rest, String::new()) else {
        return false;
    };
    doc.add_to(Some(home), "Solid", datum);
    let mut cache = UpdateCache::default();
    if place::add(plan, &mut doc, home, &mut cache).is_none() {
        return false;
    }
    let built = build_cached(&doc, &mut cache);
    let made = built.body(home).filter(|_| !built.any_failed());
    made.is_some_and(|b| is_same(whole, &b.solid, area))
}

fn datum(solid: &Solid, source: String) -> Option<FeatureKind> {
    Some(FeatureKind::DatumSolid(DatumSolid {
        source,
        solid: StoredSolid::of(solid)?.into(),
        link: None,
    }))
}

/// Puts a body into `doc`: the plain solid and the features on it, compared once
/// more with `whole`, the solid that was read. On an error the document holds a
/// part of it: the caller goes back to its last undo step.
pub fn make(
    doc: &mut Document,
    found: &Found,
    whole: &Solid,
    source: String,
) -> Result<FeatureId, &'static str> {
    let home = doc.add_body();
    let datum = datum(&found.rest, source).ok_or("err_found_store")?;
    doc.add_to(Some(home), "Solid", datum);
    let mut cache = UpdateCache::default();
    for plan in found.plans.iter().rev() {
        place::add(plan, doc, home, &mut cache).ok_or("err_found_together")?;
    }
    let built = build_cached(doc, &mut cache);
    let sound = !doc.members(home).iter().any(|f| built.failed(*f));
    let every: Vec<FaceId> = (0..whole.faces.len()).collect();
    let made = built.body(home).filter(|_| sound);
    match made.is_some_and(|b| is_same(whole, &b.solid, area_of(whole, &every))) {
        true => Ok(home),
        false => Err("err_found_together"),
    }
}

impl Found {
    /// How many are proved.
    pub fn proved(&self) -> usize {
        self.plans.len()
    }

    /// The solid without them.
    pub fn rest(&self) -> &Solid {
        &self.rest
    }
}

/// Why faces are no feature, in a word of the list.
fn reason(odd: Odd) -> &'static str {
    match odd {
        Odd::Shape => "found_shape",
        Odd::Steps => "found_steps",
        Odd::Crossed => "found_crossed",
        Odd::Leans(_) => "found_leans",
        Odd::Drafted => "found_drafted",
        Odd::RoundFace => "found_round_face",
    }
}

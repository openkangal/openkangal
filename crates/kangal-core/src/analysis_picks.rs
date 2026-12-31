// SPDX-License-Identifier: AGPL-3.0-or-later
//! Whether what a study stands on is still there and still the same
//! (docs/design/naming.md, "Picks that rest on a number"): faces that are
//! lost stop it, and one that is found under another number is told.

use crate::analysis::{Analysis, MeshPart, Region, Shared, Study, Support};
use crate::analysis_bodies as bodies;
use crate::analysis_session::name_of_support as name;
use crate::analysis_source::Source;
use crate::analysis_state::{corner_of, edge_of, face_of, Missing, Warning};
use crate::build::Shape;
use crate::i18n::Lang;
use crate::naming::{FaceName, SubName, SubRef};

/// What `s` stands on, if `solid` still has it.
fn element(solid: &Shape, s: &Support) -> Option<SubRef> {
    match s.edge {
        Some(_) if s.is_corner() => corner_of(solid, s).map(SubRef::Vertex),
        Some(_) => edge_of(solid, s).map(SubRef::Edge),
        None => face_of(solid, s).map(SubRef::Face),
    }
}

/// Hands on all that `study` stands on, by the name of the item. `true`: it
/// is an item of the study, not of its mesh or of a connection.
fn each(a: &Analysis, study: &Study, see: &mut dyn FnMut(&str, &[Support], bool)) {
    for i in &a.mesh_of(study).local_sizes {
        see(&i.name, &a.with_groups(&i.supports, &i.groups), false);
    }
    for i in study.supported() {
        see(i.name, &a.with_groups(i.supports, i.groups), true);
    }
    if bodies::is_structure(a) {
        for c in a.connections.iter().filter(|c| c.on) {
            for side in [&c.first, &c.second] {
                see(&c.name, &a.faces_of_side(side), false);
            }
            see(&c.name, &c.line, false);
        }
    }
}

/// `Side.4 (12, 0, 30 mm)`: what `s` stood on and where it lay.
fn described(s: &Support) -> String {
    let Some(seen) = name(s).seen().copied() else {
        return s.label.clone();
    };
    let at = seen.at.map(|v| crate::command::number_text(v, 3));
    format!("{} ({} mm)", s.label, at.join(", "))
}

/// The faces and edges that are gone, not certain or on a body that takes no
/// part, of all that `study` stands on.
pub(crate) fn missing(a: &Analysis, study: &Study, source: &Source) -> Vec<Missing> {
    let mut out = Vec::new();
    if !bodies::is_structure(a) && source.solid(a.mesh_of(study).body).is_none() {
        return out;
    }
    each(a, study, &mut |item, supports, of_study| {
        for s in supports {
            let entry = a.body_shown(s.shown());
            if let Some(b) = entry.filter(|b| !b.on) {
                // A connection to a body left out is only not computed with.
                if of_study {
                    out.push(Missing::LeftOut {
                        item: item.to_owned(),
                        body: b.name.clone(),
                    });
                }
                continue;
            }
            let solid = source.solid(Some(s.shown()));
            let found = solid.and_then(|solid| Some((solid, element(solid, s)?)));
            let (item, face) = (item.to_owned(), described(s));
            match found {
                None => out.push(Missing::Face { item, face }),
                Some((solid, sub)) if is_unsure(solid, sub, s) => {
                    out.push(Missing::Unsure { item, face })
                }
                Some(_) => {}
            }
        }
    });
    out
}

/// The sizes in other bodies that are gone.
pub(crate) fn missing_of_sizes(a: &Analysis, study: &Study, source: &Source) -> Vec<Missing> {
    if !study.kind.is_sized() || study.is_open(Shared::Mesh) {
        return Vec::new();
    }
    let shared = a.mesh_of(study);
    let own = (a.bodies.iter()).filter_map(|b| b.mesh);
    let own = (a.meshes.iter()).filter(|m| m.id != shared.id && own.clone().any(|id| id == m.id));
    let all: Vec<&MeshPart> = std::iter::once(shared).chain(own).collect();
    let gone = |r: Region| match r {
        Region::Body { body, .. } => source.solid(Some(body)).is_none(),
        _ => false,
    };
    let sizes = all.into_iter().flat_map(|m| &m.local_sizes);
    sizes
        .filter(|i| i.what.region.is_some_and(gone))
        .map(|i| Missing::SizeBody(i.name.clone()))
        .collect()
}

/// Does the name of `s` rest on a number now, and says nothing of what it was,
/// or that it was whole?
fn is_unsure(solid: &Shape, sub: SubRef, s: &Support) -> bool {
    let says_which = name(s).seen().is_some() && name(s).rests_on_number();
    !says_which && solid.name_of(sub).rests_on_number()
}

/// What stands on a face, edge or corner that has another number now.
pub(crate) fn followed(a: &Analysis, study: &Study, source: &Source) -> Vec<Warning> {
    let mut out = Vec::new();
    each(a, study, &mut |item, supports, _| {
        for s in supports.iter().filter(|s| name(s).seen().is_some()) {
            let Some(solid) = source.solid(Some(s.shown())) else {
                continue;
            };
            let Some(sub) = element(solid, s) else {
                continue;
            };
            let (was, now) = (name(s), solid.name_of(sub));
            if is_renumbered(&was, &now) {
                out.push(Warning::Followed {
                    item: item.to_owned(),
                    was: s.label.clone(),
                    now: label(source, solid, &now),
                });
            }
        }
    });
    out
}

/// Is `now` the name of the same element under another number?
fn is_renumbered(was: &SubName, now: &SubName) -> bool {
    let in_list = match (was, now) {
        (SubName::Face(a), SubName::Face(b)) => a.is_of_one_make(b),
        _ => false,
    };
    was != now && (in_list || was.is_kin(now))
}

fn label(source: &Source, solid: &Shape, name: &SubName) -> String {
    let of = |face: &FaceName| source.label(Lang::En, solid.feature, face);
    match name {
        SubName::Face(face) => of(face),
        SubName::Edge(m) | SubName::Vertex(m) => {
            let all: Vec<String> = m.faces.iter().map(of).collect();
            all.join(" / ")
        }
    }
}

/// `s` as it is now: with the number and description of what it stands on.
/// One that has both already stays as it is.
pub(crate) fn renewed(solid: &Shape, name: &SubName) -> Option<SubName> {
    let now = solid.name_of(solid.resolve(name).ok()?);
    let says_which = name.seen().is_some() && name.rests_on_number();
    let is_cut = !says_which && now.is_kin(name) && now.rests_on_number();
    (is_cut || is_renumbered(name, &now)).then_some(now)
}

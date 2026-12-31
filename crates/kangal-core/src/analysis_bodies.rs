// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bodies a study is computed on, brought together from the document
//! and its part or product as they are now (docs/design/analysis-bodies.md):
//! which take part, with which material and mesh, and which connections
//! join them.

use crate::analysis::{
    AnalysedBody, Analysis, Connection, Grain, Item, ItemId, MeshPart, Restraint, Study, Support,
    LOADED, SOLUTION,
};
use crate::analysis_source::Source;
use crate::analysis_state::{face_of, resolved};
use crate::build::Shape;
use crate::doc::FeatureId;
use crate::material::Material;
use kangal_matdata::Property;
use std::borrow::Cow;

/// A body that takes part, with its solid.
#[derive(Clone, Copy, Debug)]
pub struct Taking<'a> {
    pub entry: &'a AnalysedBody,
    pub solid: &'a Shape,
}

/// Are several bodies computed together? Without a list there is the one
/// solid of old.
pub fn is_structure(a: &Analysis) -> bool {
    !a.bodies.is_empty()
}

/// The solids bolts stand for: computed as beams, not as bodies.
pub fn replaced_by_bolts(a: &Analysis) -> Vec<FeatureId> {
    let bolts = a.connections.iter().filter_map(Connection::replaces_bolt);
    bolts
        .flat_map(|b| b.fasteners.iter().map(|f| f.shown()))
        .collect()
}

/// The bodies that take part, in the order of the list.
pub fn taking<'a>(a: &'a Analysis, source: &'a Source) -> Vec<Taking<'a>> {
    let bolts = replaced_by_bolts(a);
    let on = a.bodies.iter().filter(|b| b.on);
    on.filter_map(|entry| {
        let shown = entry.shown();
        let solid = source.solid(Some(shown))?;
        (!bolts.contains(&shown)).then_some(Taking { entry, solid })
    })
    .collect()
}

/// The listed bodies the document no longer has.
pub fn lost_bodies<'a>(a: &'a Analysis, source: &Source) -> Vec<&'a AnalysedBody> {
    let gone = |b: &&AnalysedBody| b.on && source.placed_as(b.shown()).is_none();
    a.bodies.iter().filter(gone).collect()
}

/// The solids of the document that are not listed.
pub fn unlisted_bodies<'a>(a: &Analysis, source: &'a Source) -> Vec<&'a str> {
    if a.bodies.is_empty() {
        return Vec::new();
    }
    (source.placed().iter())
        .filter(|p| a.body_shown(p.shown).is_none())
        .map(|p| p.name.as_str())
        .collect()
}

/// The material of the analysis' own that body `b` is given.
pub fn own_material<'a>(a: &'a Analysis, b: &AnalysedBody) -> Option<&'a Material> {
    let id = b.material?;
    (a.materials.iter().find(|m| m.id == id)).map(|m| &m.material)
}

/// The material `study` takes for body `b`: its own, that of the study, or
/// the one it has in its part, with its values at the temperature of the
/// analysis.
pub fn material_of_body<'a>(
    a: &'a Analysis,
    study: &Study,
    source: &'a Source,
    b: &AnalysedBody,
) -> Option<Cow<'a, Material>> {
    let own = own_material(a, b).or_else(|| a.material_of(study));
    let m = resolved(own, source.material(b.shown()), a.temperature)?;
    Some(source.with_its_mass(b.shown(), m))
}

/// Do some values of `m` differ along its axes?
pub fn has_directions(m: &Material) -> bool {
    let data = m.full_data();
    let of = [
        Property::Elasticity,
        Property::Expansion,
        Property::Conductivity,
    ];
    of.into_iter().any(|p| data.is_directional(p))
}

/// The axes of the material of body `b`, where they count in `study`: not for a
/// material alike in every direction.
pub fn grain_of(a: &Analysis, study: &Study, source: &Source, b: &AnalysedBody) -> Option<Grain> {
    let own = b.grain.filter(|_| study.kind.follows_the_axes())?;
    material_of_body(a, study, source, b).filter(|m| has_directions(m))?;
    Some(own)
}

/// Does one stiffness and strength not hold for a whole body in `study`, or in
/// one whose solution goes into it: do they follow the temperature or the axes
/// of the material?
pub fn has_values_by_place(a: &Analysis, study: &Study, source: Option<&Source>) -> bool {
    let laid = source.is_some_and(|source| {
        let own = |b: &AnalysedBody| b.on && grain_of(a, study, source, b).is_some();
        a.bodies.iter().any(own)
    });
    laid || a.has_values_by_place(study)
        || study.inputs.iter().any(|i| {
            let passed_on = [SOLUTION, LOADED].contains(&i.what.as_str());
            let from = a.study(i.from).filter(|_| passed_on);
            from.is_some_and(|s| has_values_by_place(a, s, source))
        })
}

/// `mesh` with the faces of the groups its local sizes stand on and, when it joins
/// faces, with what must stay for the studies on it.
pub fn mesh_with_groups(a: &Analysis, mesh: &MeshPart) -> MeshPart {
    let mut mesh = mesh.clone();
    for i in &mut mesh.local_sizes {
        i.supports = a.with_groups(&i.supports, &std::mem::take(&mut i.groups));
    }
    if mesh.keeps_conditions() {
        mesh.conditions = conditions(a, Some(mesh.id));
    }
    mesh
}

/// What each restraint and load of the studies on `mesh`, or of all studies, and
/// each side of a connection stands on.
fn conditions(a: &Analysis, mesh: Option<ItemId>) -> Vec<Vec<Support>> {
    let on = |s: &&Study| mesh.is_none_or(|m| s.mesh == m);
    let of_studies = a.studies.iter().filter(on).flat_map(Study::supported);
    let of_studies = of_studies.map(|i| a.with_groups(i.supports, i.groups));
    let of_connections = a.connections.iter().flat_map(|c| {
        let sides = [&c.first, &c.second].map(|s| a.with_groups(&s.faces, &s.groups));
        sides.into_iter().chain([c.line.clone()])
    });
    let mut out: Vec<Vec<Support>> = of_studies.chain(of_connections).collect();
    out.retain(|on| !on.is_empty());
    out
}

/// The mesh settings of body `b` in `study`: those of its own mesh or of
/// the study's, with its own size, the local sizes of both and the order
/// of the study's.
pub fn mesh_of_body(a: &Analysis, study: &Study, b: &AnalysedBody) -> MeshPart {
    let shared = mesh_with_groups(a, a.mesh_of(study));
    let own = (b.mesh).and_then(|id| a.meshes.iter().find(|m| m.id == id));
    let mut mesh = own.map_or_else(|| shared.clone(), |m| mesh_with_groups(a, m));
    if own.is_some_and(|m| m.id != shared.id) {
        mesh.local_sizes.extend(shared.local_sizes.iter().cloned());
    }
    mesh.body = Some(b.shown());
    // One order for all: the elements of one field are of one kind.
    mesh.order = shared.order;
    mesh.size = b.size.or(mesh.size);
    // The studies share the meshes of the bodies, whichever mesh they name.
    mesh.conditions.clear();
    if mesh.keeps_conditions() {
        mesh.conditions = conditions(a, None);
        let of_it = |on: &mut Vec<Support>| {
            on.retain(|s| s.shown() == b.shown());
            !on.is_empty()
        };
        mesh.conditions.retain_mut(of_it);
    }
    mesh
}

/// The solid `s` stands on and the face, whether it takes part or not.
pub fn face_of_source<'a>(source: &'a Source, s: &Support) -> Option<(&'a Shape, usize)> {
    let solid = source.solid(Some(s.shown()))?;
    Some((solid, face_of(solid, s)?))
}

/// A connection that joins bodies taking part.
#[derive(Clone, Debug)]
pub struct Joining<'a> {
    pub connection: &'a Connection,
    /// The faces of its sides, each as the number of its body in
    /// [`taking`] and the number of the face.
    pub sides: [Vec<(usize, usize)>; 2],
}

/// Which of `bodies` holds the face `s` stands on, and the face.
pub fn face_among(bodies: &[Taking], s: &Support) -> Option<(usize, usize)> {
    let shown = s.shown();
    let body = bodies.iter().position(|t| t.solid.feature == shown)?;
    Some((body, face_of(bodies[body].solid, s)?))
}

/// The connections of `a` that are on and have faces on bodies taking part
/// on both sides; a spring or a joint of a mechanism may have none on the
/// second.
pub fn joining<'a>(a: &'a Analysis, bodies: &[Taking]) -> Vec<Joining<'a>> {
    let faces = |side| -> Vec<(usize, usize)> {
        let supports = a.faces_of_side(side);
        supports
            .iter()
            .filter_map(|s| face_among(bodies, s))
            .collect()
    };
    let on = a.connections.iter().filter(|c| c.on);
    on.filter_map(|connection| {
        let sides = [faces(&connection.first), faces(&connection.second)];
        let to_ground = connection.behaviour.takes_ground() && connection.second.is_empty();
        let joins = !sides[0].is_empty() && (to_ground || !sides[1].is_empty());
        joins.then_some(Joining { connection, sides })
    })
    .collect()
}

/// The bodies nothing holds: neither a restraint of `study` nor a
/// connection, directly or through others.
pub fn loose_bodies<'a>(a: &'a Analysis, study: &Study, bodies: &[Taking<'a>]) -> Vec<&'a str> {
    let ground = bodies.len();
    let mut group: Vec<usize> = (0..=ground).collect();
    let mut join = |x: usize, y: usize| {
        let (from, to) = (group[x], group[y]);
        group
            .iter_mut()
            .filter(|g| **g == from)
            .for_each(|g| *g = to);
    };
    let joins = joining(a, bodies).into_iter();
    for j in joins.filter(|j| !j.connection.behaviour.is_damper()) {
        let first = j.sides[0][0].0;
        let all = j.sides.iter().flatten().map(|f| f.0);
        all.for_each(|b| join(first, b));
        if j.sides[1].is_empty() {
            join(first, ground);
        }
    }
    let idle = |r: &&Item<Restraint>| r.what.is_idle() && study.given_to(r.id).is_none();
    for r in study.restraints.iter().filter(|r| !idle(r)) {
        let supports = a.with_groups(&r.supports, &r.groups);
        for (b, _) in supports.iter().filter_map(|s| face_among(bodies, s)) {
            join(b, ground);
        }
    }
    let held = group[ground];
    (bodies.iter().zip(&group))
        .filter(|(_, g)| **g != held)
        .map(|(t, _)| t.entry.name.as_str())
        .collect()
}

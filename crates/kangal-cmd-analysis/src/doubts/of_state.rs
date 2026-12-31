// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the state of the document says of itself (`analysis_state`), as
//! doubts: each with its weight and the dialog that mends it.

use super::{Doubt, Mend, Weight, Words};
use crate::analysis::{Analysis, Shared, Study};
use crate::analysis_source::Source;
use crate::analysis_state::{material_warnings, structure_warnings, warnings, Missing, Warning};

/// The item of `study` or its analysis with this name.
fn named(a: &Analysis, study: &Study, name: &str) -> Option<Mend> {
    let restraints = study.restraints.iter().map(|r| (&r.name, r.id));
    let loads = study.loads.iter().map(|l| (&l.name, l.id));
    let joined = a.connections.iter().map(|c| (&c.name, c.id));
    let bodies = a.bodies.iter().map(|b| (&b.name, b.id));
    let groups = a.groups.iter().map(|g| (&g.name, g.id));
    let studies = a.studies.iter().map(|s| (&s.name, s.id));
    let mut all = (restraints.chain(loads))
        .chain(joined)
        .chain(bodies)
        .chain(groups)
        .chain(studies);
    all.find(|(own, _)| *own == name)
        .map(|(_, id)| Mend::Item(id))
}

pub(super) fn lacks(a: &Analysis, study: &Study, m: &Missing, words: Words) -> Doubt {
    const PART: Option<Mend> = Some(Mend::Command("ana_part"));
    const BODIES: Option<Mend> = Some(Mend::Command("ana_bodies"));
    const MATERIAL: Option<Mend> = Some(Mend::Command("ana_material"));
    let own = Some(Mend::Item(study.id));
    let of = |name: &str| named(a, study, name);
    // A size is an item of its mesh.
    let size = |name: &str| {
        let own = a.meshes.iter().flat_map(|m| &m.local_sizes);
        let found = own.into_iter().find(|s| s.name == name);
        found.map(|s| Mend::Item(s.id))
    };
    let (id, mend) = match m {
        Missing::Open(Shared::Geometry) => ("open_geometry", own),
        Missing::Open(Shared::Material) => ("open_material", own),
        Missing::Open(Shared::Mesh) => ("open_mesh", own),
        Missing::Part => ("no_part", PART),
        Missing::PartNotFound(_) => ("part_not_found", PART),
        Missing::PartNotUpdated(_) => ("part_not_updated", None),
        Missing::Solid => ("no_solid", PART),
        Missing::SolidFailed(_) => ("solid_failed", None),
        Missing::Material => ("no_material", MATERIAL),
        Missing::MaterialOf(body) => ("no_material", of(body).or(MATERIAL)),
        Missing::Body(body) => ("no_body", of(body).or(BODIES)),
        Missing::NoBody => ("no_body", BODIES),
        Missing::LeftOut { item, .. } => ("left_out", of(item)),
        Missing::BoltMoved(name) => ("bolt_moved", of(name)),
        Missing::NotTaken(name) => ("not_taken", of(name)),
        Missing::OwnState(body) => ("own_state", of(body)),
        Missing::PliesOwnState(body) => ("plies_own_state", of(body)),
        Missing::Restraint => ("no_restraint", Some(Mend::Command("ana_clamp"))),
        Missing::Feed(_) => ("no_feed", own),
        Missing::Load(_) => ("no_load", None),
        Missing::Shaking => ("no_table", own),
        Missing::Face { item, .. } => ("face_gone", of(item)),
        Missing::SizeBody(item) => ("size_body_gone", size(item)),
        Missing::Unsure { item, .. } => ("face_unsure", of(item)),
        Missing::Input(name) => ("no_input", of(name)),
        Missing::Answer(name) => ("no_answer", of(name)),
    };
    Doubt {
        id,
        weight: Weight::Stops,
        text: m.text(words.lang),
        mend,
    }
}

/// What computes and is doubtful.
pub(super) fn warned(
    a: &Analysis,
    study: &Study,
    source: Option<&Source>,
    words: Words,
) -> Vec<Doubt> {
    let of_source = source.into_iter().flat_map(|s| {
        let own = material_warnings(a, study, s).into_iter();
        own.chain(structure_warnings(a, study, s))
    });
    let all = warnings(a, study).into_iter().chain(of_source);
    all.map(|w| warning(a, study, &w, words)).collect()
}

fn warning(a: &Analysis, study: &Study, w: &Warning, words: Words) -> Doubt {
    use Weight::{LikelyWrong, Look};
    let of = |name: &str| named(a, study, name);
    let own = Some(Mend::Item(study.id));
    let mesh = Some(Mend::Item(a.mesh_of(study).id));
    let (id, weight, mend) = match w {
        Warning::Followed { item, .. } => ("followed", Look, of(item)),
        Warning::GroupChanged(name, ..) => ("group_changed", LikelyWrong, of(name)),
        Warning::GroupLost(name, _) => ("group_lost", LikelyWrong, of(name)),
        Warning::NoLoad => ("no_load", LikelyWrong, None),
        Warning::LoadsAtRest => ("loads_at_rest", LikelyWrong, own),
        Warning::ZeroLoad(name) => ("zero_load", LikelyWrong, of(name)),
        Warning::LinearElements => ("linear_elements", Look, mesh),
        Warning::Free => ("free", Look, None),
        Warning::IdleRestraint(name) => ("idle_restraint", LikelyWrong, of(name)),
        Warning::NoExpansion => (
            "no_expansion",
            LikelyWrong,
            Some(Mend::Command("ana_material")),
        ),
        Warning::OneStiffness(_) => ("one_stiffness", Look, None),
        Warning::OneTemperature(_) => ("one_temperature", Look, None),
        Warning::LooseBody(name) => ("loose_body", LikelyWrong, of(name)),
        Warning::NewBody(_) => ("new_body", Look, Some(Mend::Command("ana_bodies"))),
        Warning::NotHere(_) => ("not_here", LikelyWrong, None),
        Warning::Apart(name, _) => ("apart", LikelyWrong, of(name)),
        Warning::JoinsNothing(name) => ("joins_nothing", LikelyWrong, of(name)),
        Warning::StaysTogether(name, _) => ("stays_together", Look, of(name)),
        Warning::JoinedTwice(name, _) => ("joined_twice", LikelyWrong, of(name)),
        Warning::Friction(name) => ("friction", Look, of(name)),
        Warning::IdleDamper(name) => ("idle_damper", Look, of(name)),
    };
    Doubt {
        id,
        weight,
        text: w.text(words.lang),
        mend,
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a mesh and a solution depend on, as a short text
//! (docs/design/analysis-document.md, "States"): a stored solution holds
//! while the stamp of the document now is the one it was computed from. Not
//! in it: the names of anything, bodies that are left out, connections that
//! are off.
//!
//! What is written for a study must not change from one version of the
//! program to the next.

use crate::analysis::{
    AnalysedBody, Analysis, Behaviour, CountedStress, Family, FlowHeat, Load, MeshPart, Moment,
    Region, Repeating, Shared, Shows, Study, StudyKind, Support, TEMPERATURE, WHEEL,
};
use crate::analysis_bodies as bodies;
use crate::analysis_bolts::{axis_of_bolt, bearing_of, diameter_of, material_of_bolt};
use crate::analysis_source::Source;
use crate::analysis_state::material;
use crate::material::Material;
use kangal_matdata::{LawKind, Needs, Property};

/// A face as a stamp writes it.
type Stamped = (crate::doc::FeatureId, crate::naming::FaceName);

fn faces(s: &[Support]) -> Vec<Stamped> {
    s.iter().map(|s| (s.shown(), s.face)).collect()
}

/// An edge or corner as a stamp writes it.
fn edge(s: &Support) -> Option<crate::naming::Meet> {
    s.edge.clone()
}

/// The settings of a mesh as the stamps write them.
pub(crate) fn mesh_values(a: &Analysis, m: &MeshPart) -> impl serde::Serialize {
    let local: Vec<_> = (m.local_sizes.iter())
        .map(|i| (faces(&a.with_groups(&i.supports, &i.groups)), i.what))
        .collect();
    (m.size, m.sag, m.order, local)
}

/// What is given for single places of a mesh: nothing for a mesh without
/// it.
pub(crate) fn mesh_details(m: &MeshPart) -> String {
    let mut text = String::new();
    if !m.detail.is_usual() {
        text += &serde_json::to_string(&m.detail).unwrap_or_default();
    }
    for (i, size) in m.local_sizes.iter().enumerate() {
        for s in size.supports.iter().filter(|s| s.edge.is_some()) {
            text += &format!(
                "{i} {}",
                serde_json::to_string(&edge(s)).unwrap_or_default()
            );
        }
    }
    text
}

/// Where faces are joined, what a load stands on is kept whole, so the mesh depends
/// on it; nothing for a mesh that joins none. `m`: with its conditions.
fn kept_whole(m: &MeshPart) -> String {
    if m.conditions.is_empty() {
        return String::new();
    }
    let on =
        |c: &Vec<Support>| -> Vec<_> { c.iter().map(|s| (s.shown(), s.face, edge(s))).collect() };
    let all: Vec<_> = m.conditions.iter().map(on).collect();
    serde_json::to_string(&all).unwrap_or_default()
}

/// What the mesh of `study` depends on: the part's geometry, the body and
/// the mesh settings. Studies with the same one share the mesh.
#[doc(hidden)]
pub fn mesh_stamp(a: &Analysis, study: &Study, source: &Source) -> String {
    if bodies::is_structure(a) {
        return mesh_stamp_of_bodies(a, study, source);
    }
    let mesh = a.mesh_of(study);
    let body = source.solid(mesh.body).map(|s| s.feature);
    let text = serde_json::to_string(&(body, mesh_values(a, mesh))).unwrap_or_default();
    let kept = kept_whole(&bodies::mesh_with_groups(a, mesh));
    let own = mesh_details(mesh) + &kept + &sides_alike(a, study);
    crate::drawing::fingerprint(&(text + &source.fingerprint + &own))
}

/// The two sides of a sector of a wheel get the same surface mesh, so its mesh
/// depends on which they are; nothing for other studies.
fn sides_alike(a: &Analysis, study: &Study) -> String {
    let Some(form) = study.kind.form().filter(|_| study.kind.is_on_sector()) else {
        return String::new();
    };
    let cuts = (study.loads.iter()).filter(|l| l.what.is_form(WHEEL.loads[0].id));
    let cuts: Vec<_> = cuts
        .map(|l| faces(&a.with_groups(&l.supports, &l.groups)))
        .collect();
    let turn = ["sectors", "axis"].map(|s| form.settings.count(s));
    serde_json::to_string(&(turn, cuts)).unwrap_or_default()
}

/// What the solution of `study` depends on, as a short text: the part's
/// geometry, the body, the elastic values, the mesh, the restraints and
/// the loads; for a frequency case the density and the number of modes;
/// the solutions that go into it. Not the names of anything.
///
/// Stored solutions are compared with it: what it writes for a study must
/// not change from one version of the program to the next.
#[doc(hidden)]
pub fn stamp(a: &Analysis, study: &Study, source: &Source) -> String {
    if bodies::is_structure(a) {
        return stamp_of_bodies(a, study, source);
    }
    if study.kind.flowing().is_some() {
        return stamp_of_flow(a, study, source);
    }
    let own = material(a, study, source);
    let own = own.as_deref();
    let elastic = own.map(|m| (m.young_modulus, m.poisson_ratio));
    let (restraints, loads) = held_and_loaded(a, study);
    let mesh = a.mesh_of(study);
    let body = source.solid(mesh.body).map(|s| s.feature);
    let sized = study.kind.is_sized();
    let values = sized.then(|| mesh_values(a, mesh));
    let text = serde_json::to_string(&(body, elastic, values, restraints, loads));
    let mut text = text.unwrap_or_default() + &source.fingerprint + &held_edges(study);
    let kind = study.kind.about();
    if study.needs_mesh() {
        text += &(kind.settings)(study.kind);
    }
    if kind.reads_density {
        text += &format!("{:?}", own.map(|m| m.density));
    }
    text += &needed_values(study, own, a.temperature);
    if sized {
        text += &mesh_details(mesh);
        text += &kept_whole(&bodies::mesh_with_groups(a, mesh));
    }
    if study.loads.iter().any(|l| l.what.needs_density()) {
        text += &format!("density {:?}", own.map(|m| m.density));
    }
    if study
        .loads
        .iter()
        .any(|l| matches!(l.what, Load::Temperature(_)))
    {
        text += &format!("expansion {:?}", own.map(|m| m.thermal_expansion));
    }
    text += &refined(study);
    if study.kind.makes_cells() {
        text += &sizes_of_flow(a, study);
    }
    text += &inputs(a, study, source);
    crate::drawing::fingerprint(&text)
}

/// How the mesh is made finer until the error is small; nothing for one that stays as
/// it is.
fn refined(study: &Study) -> String {
    let Some(r) = study.refine else {
        return String::new();
    };
    let mut text = format!("refine {} {}", r.target, r.passes);
    // Said only when asked for: older solutions still hold.
    if r.has_more() {
        text += &format!(" {:?}", (r.settles, r.by_stress, r.most_nodes, r.coarser));
    }
    text
}

/// What the solution of a flow in or around a single solid depends on: all but
/// the settings of the volume mesh, which it does not use.
fn stamp_of_flow(a: &Analysis, study: &Study, source: &Source) -> String {
    let body = source.solid(a.mesh_of(study).body).map(|s| s.feature);
    let held = serde_json::to_string(&(body, held_and_loaded(a, study)));
    let mut text = held.unwrap_or_default() + &source.fingerprint;
    if study.kind.reads_material() {
        text += &material_values(study, material(a, study, source).as_deref(), a.temperature);
    }
    text += &sizes_of_flow(a, study);
    text += &inputs(a, study, source);
    crate::drawing::fingerprint(&text)
}

/// What the cells of a flow depend on of its mesh and those of the bodies: nothing where these
/// have no sizes in single places and no thin layers.
fn sizes_of_flow(a: &Analysis, study: &Study) -> String {
    if study.is_open(Shared::Mesh) {
        return String::new();
    }
    let own = std::iter::once(a.mesh_of(study).clone());
    let each = own.chain((a.bodies.iter()).map(|b| bodies::mesh_of_body(a, study, b)));
    let of = |m: MeshPart| {
        let sizes = (m.local_sizes.iter()).filter(|i| i.what.is_size() || i.what.layers.is_some());
        let all: Vec<_> = sizes
            .map(|i| (faces(&a.with_groups(&i.supports, &i.groups)), i.what))
            .collect();
        match all.is_empty() {
            true => String::new(),
            false => serde_json::to_string(&all).unwrap_or_default(),
        }
    };
    each.map(of).collect()
}

/// The values of `m` a study reads beside the plain numbers, and the temperature (`celsius`,
/// °C) it reads them at.
fn needed_values(study: &Study, m: Option<&Material>, celsius: Option<f64>) -> String {
    let mut text = data_values(study, m);
    // The plain numbers in a stamp are those of the temperature already. Tables stand in it
    // whole, so it has to say where they are read. A described kind may read the
    // temperature by itself, as light in glass does.
    let reads_it = !text.is_empty() || study.kind.form().is_some();
    if let Some(t) = celsius.filter(|_| reads_it) {
        text += &format!(" at {t} C");
    }
    text
}

fn data_values(study: &Study, m: Option<&Material>) -> String {
    let on_wheel = study.kind.follows_the_place() && study.input(TEMPERATURE).is_some();
    let warmed = (study.is_warmed() || on_wheel).then(|| {
        Needs::of(kangal_matdata::StudyKind::Static).with(kangal_matdata::Extra::Temperature)
    });
    let driven = study.loads.iter().any(|l| l.what.is_electric());
    let own = (study.kind.about().needing)(study.kind).map(|needs| match driven {
        true => needs.with(kangal_matdata::Extra::Current),
        false => needs,
    });
    let Some(m) = m else {
        return String::new();
    };
    let data = m.full_data();
    let corrected = (own.iter()).any(|needs| corrects_mean_stress(study.kind, needs, &data));
    let all = own.into_iter().chain(warmed);
    let mut text: String = all.map(|needs| data.stamp_text(&needs)).collect();
    if corrected {
        text += " mean stress by its own data";
    }
    if study.kind.shaking().is_some_and(|s| s.by_material) {
        text += &format!(" damping {:?}", data.damping);
        // One without a damping of its own loses by it.
        if data.damping.is_none() && data.has(Property::Relaxation) {
            text += &data.stamp_text(&Needs::reading(&[Property::Relaxation]));
        }
    }
    if counts_the_pull(study.kind, &data) {
        text += " by the pull of a brittle material";
    }
    if study.kind == StudyKind::Static {
        text += &judged_by(&data);
    }
    // A Clear Body of its material is found by the name of the glass.
    if study.kind.about().family == Family::Light {
        text += &format!(" glass {}", m.name);
    }
    // Its notes say of which body nobody knows whether it yields first.
    if matches!(study.kind, StudyKind::Buckling { .. }) && m.yield_strength <= 0.0 {
        text += " no yield strength";
    }
    text
}

/// What a static result of a material that breaks without yielding is judged by:
/// its notes are kept with the solution, so a new strength asks for new ones.
/// Nothing for the others, whose solutions stay up to date.
fn judged_by(data: &kangal_matdata::Material) -> String {
    let law = data.special_law.as_ref().map(|l| l.law);
    let mut read = Needs::default();
    if matches!(law, Some(LawKind::Concrete | LawKind::Glass)) {
        read = read.refine(Property::SpecialLaw);
    }
    if data.is_brittle() {
        read = read.refine(Property::TensileStrength);
    }
    match read == Needs::default() {
        true => String::new(),
        false => format!(" judged by {}", data.stamp_text(&read)),
    }
}

/// Does a fatigue case take the largest pull because its material is brittle?
/// Otherwise it goes by von Mises.
fn counts_the_pull(kind: StudyKind, data: &kangal_matdata::Material) -> bool {
    let proposed = |r: Repeating| r.judged.stress == CountedStress::Proposed;
    matches!(kind, StudyKind::Fatigue(r) if proposed(r)) && data.is_brittle()
}

/// Does the material's own data correct the mean stress in a study by S-N
/// curves? Otherwise Goodman's line takes its place. On planes of shear no correction is used.
fn corrects_mean_stress(kind: StudyKind, needs: &Needs, data: &kangal_matdata::Material) -> bool {
    let on_planes = matches!(kind, StudyKind::Fatigue(r) if r.comes.has_several());
    needs.reads(Property::SnCurve) && !on_planes && data.corrects_mean_stress()
}

/// The edges and corners the restraints stand on: nothing for a study
/// without them.
fn held_edges(study: &Study) -> String {
    let mut text = String::new();
    for (i, r) in study.restraints.iter().enumerate() {
        if !r.over_time.is_empty() {
            text += &format!("{i} over time {:?}", r.over_time);
        }
        let edges = r.supports.iter().filter(|s| s.edge.is_some());
        for s in edges {
            text += &format!(
                "{i} {}",
                serde_json::to_string(&edge(s)).unwrap_or_default()
            );
        }
    }
    text
}

/// The restraints and loads as the stamps write them.
fn held_and_loaded(a: &Analysis, study: &Study) -> (impl serde::Serialize, impl serde::Serialize) {
    let on = |supports: &[Support], groups: &[_]| faces(&a.with_groups(supports, groups));
    let restraints: Vec<_> = (study.restraints.iter())
        .map(|i| (on(&i.supports, &i.groups), i.what))
        .collect();
    let loads: Vec<_> = (study.loads.iter())
        .map(|i| (on(&i.supports, &i.groups), i.what))
        .collect();
    (restraints, loads)
}

/// Of the loads: the edges they stand on and their values over time; nothing
/// without them.
fn load_details(a: &Analysis, study: &Study) -> String {
    let mut text = String::new();
    for l in &study.loads {
        let on = a.with_groups(&l.supports, &l.groups);
        let edges: Vec<_> = on.iter().filter_map(edge).collect();
        if !edges.is_empty() {
            text += &format!(
                "edges {}",
                serde_json::to_string(&edges).unwrap_or_default()
            );
        }
        if !l.over_time.is_empty() {
            text += &format!("over time {:?}", l.over_time);
        }
        if !l.rows.is_empty() {
            text += &format!("rows {:?}", l.rows);
        }
        if let Some(own) = &l.varies {
            text += &own.stamp();
        }
    }
    text
}

/// The solutions that go into `study`.
fn inputs(a: &Analysis, study: &Study, source: &Source) -> String {
    let mut text = load_details(a, study);
    if let Some(s) = study.slice {
        text += &s.stamp();
    }
    if !study.needs_mesh() {
        text += &(study.kind.about().settings)(study.kind);
    }
    if let Some(form) = study.kind.form().map(|f| f.of) {
        if let Some(list) = form.list.as_ref().filter(|_| !study.entries.is_empty()) {
            text += &list.stamp(&study.entries);
        }
        if form.joints {
            source.mechanisms.iter().for_each(|m| text += &m.print);
        }
    }
    if !study.curve.is_empty() {
        text += &format!("curve {:?}", study.curve);
    }
    let asked = study.kind.takes_recording();
    if let Some(r) = study.recording.as_ref().filter(|_| asked) {
        text += &r.stamp();
    }
    if !study.courses.is_empty() {
        text += &format!("courses {:?}", study.courses);
    }
    // Where its blocks stand does not count.
    if let Some(drawn) = &study.diagram {
        text += &format!("diagram {:?} {:?}", drawn.graph, drawn.layout.names);
    }
    text += &study.steps_print(a);
    text += &study.swings_print();
    text += &study.scheme_print();
    for input in &study.inputs {
        let from = a.study(input.from).map(|s| stamp(a, s, source));
        text += &format!("{} {}", input.what, from.unwrap_or_default());
        if input.factor != 1.0 {
            text += &format!(" {}", input.factor);
        }
        if input.moment != Moment::Last {
            text += &format!(" {:?}", input.moment);
        }
        if let Some(celsius) = input.free_at {
            text += &format!(" free at {celsius}");
        }
        if input.by_place {
            text += " by place";
        }
        if input.both_ways {
            text += " both ways";
        }
        if let Some(to) = input.to {
            // Ids are not in a stamp: which one of them it is.
            let at = study.supported().position(|i| i.id == to);
            text += &format!(" to {at:?}");
        }
        if let Some(course) = &input.course {
            text += &format!(" {course:?}");
        }
    }
    text + &answers(a, study, source)
}

/// What the studies that `study` is computed together with depend on, and
/// when they agree; nothing for one that nothing answers.
fn answers(a: &Analysis, study: &Study, source: &Source) -> String {
    let ring = a.ring_of(study.id);
    if ring.len() < 2 && study.back.is_empty() {
        return String::new();
    }
    // Each by itself: with what leads back they would ask for each other.
    let alone = a.without_back();
    let mut text = String::new();
    for member in ring.iter().filter_map(|id| a.study(*id)) {
        if member.id != study.id {
            text += &format!("answered by {}", by_itself(&alone, member.id, source));
        }
        for b in &member.back {
            let from = by_itself(&alone, b.from, source);
            let how = (b.limit, b.most, b.way, b.part);
            text += &format!("{} back {from} {how:?}", b.what);
        }
    }
    text
}

/// The stamp of study `id` of `alone`, where nothing leads back.
pub(crate) fn by_itself(alone: &Analysis, id: crate::analysis::ItemId, source: &Source) -> String {
    let study = alone.study(id);
    study.map_or_else(String::new, |s| stamp(alone, s, source))
}

/// The values of `m` that count for `study`.
pub(crate) fn material_values(study: &Study, m: Option<&Material>, celsius: Option<f64>) -> String {
    let mut text = format!("{:?}", m.map(|m| (m.young_modulus, m.poisson_ratio)));
    if study.kind.about().reads_density || study.loads.iter().any(|l| l.what.needs_density()) {
        text += &format!(" density {:?}", m.map(|m| m.density));
    }
    let warmer = |l: &Load| matches!(l, Load::Temperature(_));
    if study.loads.iter().any(|l| warmer(&l.what)) {
        text += &format!(" expansion {:?}", m.map(|m| m.thermal_expansion));
    }
    text += &needed_values(study, m, celsius);
    text
}

/// What the mesh of body `t` in `study` depends on: its shape, its place
/// and the settings that reach it.
fn meshed_body(a: &Analysis, study: &Study, source: &Source, t: &bodies::Taking) -> String {
    let print = source.placed_as(t.solid.feature).map(|p| &p.fingerprint);
    if !study.kind.is_sized() {
        return format!("{:?} {print:?}", t.solid.feature);
    }
    let mut mesh = bodies::mesh_of_body(a, study, t.entry);
    mesh.local_sizes.retain(|i| {
        let on = a.with_groups(&i.supports, &i.groups);
        i.what.region.is_some() || on.iter().any(|s| s.shown() == t.solid.feature)
    });
    let values = serde_json::to_string(&mesh_values(a, &mesh)).unwrap_or_default();
    let details = mesh_details(&mesh) + &kept_whole(&mesh) + &bodies_of_sizes(&mesh, source);
    format!("{:?} {print:?} {values}{details}", t.solid.feature)
}

/// The shape and place of the bodies the sizes of `mesh` hold in; nothing without
/// such a size.
fn bodies_of_sizes(mesh: &MeshPart, source: &Source) -> String {
    let of = |r: Region| match r {
        Region::Body { body, .. } => {
            let print = source.placed_as(body).map(|p| &p.fingerprint);
            Some(format!("{print:?}"))
        }
        _ => None,
    };
    let regions = mesh.local_sizes.iter().filter_map(|i| i.what.region);
    regions.filter_map(of).collect()
}

/// What the meshes of several bodies depend on, together.
fn mesh_stamp_of_bodies(a: &Analysis, study: &Study, source: &Source) -> String {
    let taking = bodies::taking(a, source);
    let of = |t| meshed_body(a, study, source, t);
    let mut text: String = taking.iter().map(of).collect();
    let joining = bodies::joining(a, &taking).into_iter();
    for j in joining.filter(|j| j.connection.has_same_size()) {
        text += &format!("{:?}", j.sides);
        if j.connection.has_same_mesh() {
            text += "same mesh";
        }
    }
    crate::drawing::fingerprint(&text)
}

/// The strengths the rules for welds and bolts judge connection `j` by.
fn strengths(
    a: &Analysis,
    study: &Study,
    source: &Source,
    taking: &[bodies::Taking],
    j: &bodies::Joining,
) -> String {
    let of =
        |m: Option<std::borrow::Cow<Material>>| m.map(|m| (m.yield_strength, m.tensile_strength()));
    let mut on: Vec<usize> = j.sides.iter().flatten().map(|f| f.0).collect();
    on.sort_unstable();
    on.dedup();
    let on = on.into_iter().map(|b| taking[b].entry);
    let on: Vec<_> = (on.map(|b| of(bodies::material_of_body(a, study, source, b)))).collect();
    let bolt = matches!(j.connection.behaviour, Behaviour::Bolt(_))
        .then(|| of(material_of_bolt(a, study, source, j.connection)));
    // Strengths that are known only cold are the same at any temperature, but what is said
    // of them is not.
    let at = a.temperature.map(|t| format!(" at {t} C"));
    format!("{on:?} {bolt:?}{}", at.unwrap_or_default())
}

/// What a body whose material has axes, or that has a state of its own, reads of its
/// material: its values along every axis, not only the plain numbers. Nothing for the
/// others.
pub(crate) fn laid_values(
    a: &Analysis,
    study: &Study,
    source: &Source,
    b: &AnalysedBody,
) -> String {
    let has_state = study.kind.takes_own_state() && b.has_own_state();
    if !has_state && bodies::grain_of(a, study, source, b).is_none() {
        return String::new();
    }
    let Some(m) = bodies::material_of_body(a, study, source, b) else {
        return String::new();
    };
    let read = Needs::reading(&[
        Property::Elasticity,
        Property::Expansion,
        Property::YieldStrength,
        Property::StrengthByDirection,
    ]);
    let at = a.temperature.map(|t| format!(" at {t} C"));
    format!(
        "along its axes {}{}",
        m.full_data().stamp_text(&read),
        at.unwrap_or_default()
    )
}

/// What differs from place to place in a body, and its stress before the loads;
/// nothing without them.
pub(crate) fn own_state(b: &AnalysedBody) -> String {
    let mut text = b.stiffer.as_ref().map_or_else(String::new, |v| v.stamp());
    if let Some(stress) = b.locked {
        // Along its axes, also where nothing else asks for them.
        text += &format!("locked {stress:?} {:?}", b.grain);
    }
    if let Some(flaws) = &b.flaws {
        text += &format!(
            "holes {}",
            crate::drawing::fingerprint(&format!("{flaws:?}"))
        );
    }
    text
}

/// Does `study` follow heat through bodies in a flow? Only then it reads of their
/// connections what lets it through.
pub(crate) fn passes_in_flow(study: &Study) -> bool {
    let flow = study.kind.flowing();
    flow.is_some_and(|f| f.heat != FlowHeat::None)
}

/// What the solution of several bodies depends on: each body that takes
/// part with its place, material and mesh, the connections between them,
/// the restraints and the loads. A body or connection that takes no part
/// can change without putting it out of date.
fn stamp_of_bodies(a: &Analysis, study: &Study, source: &Source) -> String {
    let taking = bodies::taking(a, source);
    let mut text = format!("bodies {:?}", study.kind);
    for t in &taking {
        text += &meshed_body(a, study, source, t);
        if study.kind.reads_material() {
            let own = bodies::material_of_body(a, study, source, t.entry);
            text += &material_values(study, own.as_deref(), a.temperature);
        } else if study.loads.iter().any(|l| l.what.needs_density()) {
            let own = bodies::material_of_body(a, study, source, t.entry);
            text += &format!("density {:?}", own.map(|m| m.density));
        }
        if let Some(grain) = bodies::grain_of(a, study, source, t.entry) {
            text += &format!("{grain:?}");
        }
        text += &laid_values(a, study, source, t.entry);
        if study.kind.takes_own_state() {
            text += &own_state(t.entry);
        }
    }
    let joins = bodies::joining(a, &taking).into_iter();
    if passes_in_flow(study) {
        let slow = joins.clone().filter(|j| !j.connection.heat.is_usual());
        for c in slow.map(|j| j.connection) {
            let sides = [&c.first, &c.second].map(|s| faces(&a.faces_of_side(s)));
            let on = serde_json::to_string(&(sides, c.behaviour.is_contact()));
            text += &format!("passes {} {:?}", on.unwrap_or_default(), c.heat);
        }
    }
    // How they hold on to each other does not count in a flow.
    let holds = study.kind.flowing().is_none();
    for j in joins.filter(|_| holds) {
        let c = j.connection;
        let sides = [&c.first, &c.second].map(|s| faces(&a.faces_of_side(s)));
        let bolt = matches!(c.behaviour, Behaviour::Bolt(_)).then(|| {
            let own = material_of_bolt(a, study, source, c);
            let place = (axis_of_bolt(a, c, source), diameter_of(c), bearing_of(c));
            format!(
                "{place:?} {}",
                material_values(study, own.as_deref(), a.temperature)
            )
        });
        let how = (sides, c.behaviour, c.start, c.reach, c.has_same_size());
        text += &serde_json::to_string(&how).unwrap_or_default();
        text += &bolt.unwrap_or_default();
        if c.has_same_mesh() {
            text += "same mesh";
        }
        if !c.line.is_empty() {
            let edges = c.line.iter().map(|s| (s.shown(), s.face, edge(s)));
            let edges: Vec<_> = edges.collect();
            text += &serde_json::to_string(&edges).unwrap_or_default();
        }
        if matches!(c.behaviour, Behaviour::Bolt(_) | Behaviour::Weld(_)) {
            text += &strengths(a, study, source, &taking, &j);
        }
        if let (Behaviour::Friction(_), Some(most)) = (c.behaviour, c.most_friction) {
            text += &format!("up to {most}");
        }
        if matches!(study.kind, StudyKind::Nonlinear(_)) {
            if let Some(wear) = c.wear {
                text += &format!("wears {wear:?}");
            }
            if let Some(factor) = c.enters {
                text += &format!("lets in below {factor}");
            }
        }
        // A described kind may carry heat as well: the shape by its ways for heat does.
        let warms = study.kind.about().shows == Shows::Heat || study.kind.form().is_some();
        if warms && !c.heat.is_usual() {
            text += &format!("{:?}", c.heat);
        }
        if let Some(own) = c.contact_resistance {
            if study.loads.iter().any(|l| l.what.is_electric()) {
                text += &format!("resists {own}");
            }
        }
    }
    let on = serde_json::to_string(&held_and_loaded(a, study));
    text += &on.unwrap_or_default();
    text += &held_edges(study);
    text += &refined(study);
    if study.kind.makes_cells() {
        text += &sizes_of_flow(a, study);
    }
    text += &inputs(a, study, source);
    crate::drawing::fingerprint(&text)
}

#[cfg(test)]
#[path = "analysis_stamp_tests.rs"]
mod every_kind;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Repeats;
    use kangal_matdata::StudyKind as Needing;

    #[test]
    fn a_life_of_a_brittle_material_is_out_of_date_unless_the_stress_is_chosen() {
        let find = |name| kangal_matdata::builtin::find(name).unwrap();
        let grey = find("Cast iron EN-GJL-250");
        let mut asked = Repeating::USUAL;
        assert!(counts_the_pull(StudyKind::Fatigue(asked), &grey));
        assert!(!counts_the_pull(
            StudyKind::Fatigue(asked),
            &find("Steel S355")
        ));
        assert!(!counts_the_pull(StudyKind::Static, &grey));
        asked.judged.stress = CountedStress::VonMises;
        assert!(!counts_the_pull(StudyKind::Fatigue(asked), &grey));
    }

    /// A static result of concrete, glass and what else is brittle holds a verdict on
    /// its strength; one of steel does not.
    #[test]
    fn a_static_result_is_out_of_date_with_the_strength_it_is_judged_by() {
        let find = |name| kangal_matdata::builtin::find(name).unwrap();
        assert_eq!(judged_by(&find("Steel S355")), "");
        let grey = judged_by(&find("Cast iron EN-GJL-250"));
        assert!(!grey.is_empty());
        let mut m = find("Steel S355");
        let mut with = |kind| {
            m.special_law = Some(kangal_matdata::SpecialLaw::new(kind));
            judged_by(&m)
        };
        let (concrete, glass) = (with(LawKind::Concrete), with(LawKind::Glass));
        assert!(!concrete.is_empty() && !glass.is_empty());
        assert_ne!(concrete, glass);
    }

    /// Only the lives that the material's own data change go out of date.
    #[test]
    fn a_life_is_out_of_date_where_the_material_corrects_the_mean_stress() {
        let of = |comes, m: &kangal_matdata::Material| {
            let kind = StudyKind::Fatigue(Repeating {
                comes,
                ..Repeating::USUAL
            });
            corrects_mean_stress(kind, &Needs::of(Needing::Fatigue), m)
        };
        let mut m = kangal_matdata::builtin::find("Steel S355").unwrap();
        let mut other = m.sn_curve.clone().unwrap();
        other.stress_ratio = Some(0.0);
        m.sn_curve.as_mut().unwrap().stress_ratio = Some(-1.0);
        assert!(!of(Repeats::ZeroToMax, &m));
        m.sn_other_ratios.push(other);
        assert!(of(Repeats::ZeroToMax, &m));
        assert!(!of(Repeats::Between, &m));
        let by_strain = Needs::of(Needing::StrainFatigue);
        let kind = StudyKind::Fatigue(Repeating::USUAL);
        assert!(!corrects_mean_stress(kind, &by_strain, &m));
        m.sn_curve.as_mut().unwrap().stress_ratio = None;
        assert!(!of(Repeats::ZeroToMax, &m));
    }
}

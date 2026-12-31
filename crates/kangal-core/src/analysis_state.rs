// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where an analysis stands (docs/design/analysis-document.md, "States"):
//! for each study what is missing before it can be computed, what is
//! doubtful, and whether the stored solution still holds. Worked out from the document
//! and its part every time, never stored, so a value of an earlier state
//! is never shown as the current one.

use crate::analysis::{
    AnalysedBody, Analysis, Basis, Behaviour, Connection, Filled, Held, Item, ItemId, Load,
    MeshPart, ParameterStudy, Restraint, Shared, Solution, Study, StudyForm, StudyKind, Support,
    CONDENSED, FILM, LEFT, PLIES_IN_BODY, TEMPERATURE, THIN,
};
use crate::analysis_bodies as bodies;
use crate::analysis_bolts::{bolt_moved, material_of_bolt};
use crate::analysis_fields::Fields;
use crate::analysis_rules;
use crate::analysis_source::{Source, Sources};
use crate::build::Shape;
use crate::doc::FeatureId;
use crate::i18n::{tr, Lang};
use crate::material::Material;
use crate::naming::{SubName, SubRef};
use kangal_matdata::Property;
use std::borrow::Cow;

#[doc(hidden)]
pub use crate::analysis_stamp::{mesh_stamp, stamp};

/// Something without which a study cannot be computed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Missing {
    /// Nothing was led to this input.
    Open(Shared),
    /// No part was chosen.
    Part,
    /// The part (its name) is not open and was not found.
    PartNotFound(String),
    /// The part is not up to date, or an update of it failed.
    PartNotUpdated(String),
    /// The part has no solid, or the body chosen is gone.
    Solid,
    /// It has none because a feature failed: which one, and why.
    SolidFailed(String),
    Material,
    /// This body of several has no material, or none with a Young's
    /// modulus.
    MaterialOf(String),
    /// The document no longer has this body.
    Body(String),
    /// Every body is left out.
    NoBody,
    /// What stands on a body that is left out: the name of the restraint or
    /// load, and of the body.
    LeftOut {
        item: String,
        body: String,
    },
    /// The bolt no longer is where the connection of this name has it.
    BoltMoved(String),
    /// The restraint or load of this name cannot act in this kind of study.
    NotTaken(String),
    /// This body is stiffer in some places or carries a stress of its own, which the
    /// study does not know.
    OwnState(String),
    /// The same of a body that is computed with its plies, whose stiffness and
    /// stress are those of each ply.
    PliesOwnState(String),
    Restraint,
    /// A result of another study without which it cannot be computed: the
    /// text key that says so.
    Feed(&'static str),
    /// A load without which nothing is decided: the text key that says so.
    Load(&'static str),
    /// The table a response case is shaken by.
    Shaking,
    /// The part no longer has a face: the name of what stands on it, and
    /// the face's name.
    Face {
        item: String,
        face: String,
    },
    /// The body this size of the mesh holds in is gone: the name of the size.
    SizeBody(String),
    /// It is not known which face or edge is meant: the name rests on a
    /// number, and what it stood for is not in the file, or it was cut in
    /// several since.
    Unsure {
        item: String,
        face: String,
    },
    /// The study (its name) whose result goes into this one has none that
    /// is up to date.
    Input(String),
    /// The study (its name) that answers this one is not complete itself.
    Answer(String),
}

impl Missing {
    /// Is it left out of the study itself, so that no other value of a
    /// dimension brings it?
    pub fn is_of_setup(&self) -> bool {
        matches!(
            self,
            Missing::Open(_)
                | Missing::Material
                | Missing::Restraint
                | Missing::Feed(_)
                | Missing::Load(_)
                | Missing::Shaking
                | Missing::NotTaken(_)
                | Missing::OwnState(_)
                | Missing::PliesOwnState(_)
        )
    }

    pub fn text(&self, lang: Lang) -> String {
        let (key, args): (_, &[&String]) = match self {
            Missing::Open(Shared::Geometry) => ("ana_open_geometry", &[]),
            Missing::Open(Shared::Material) => ("ana_open_material", &[]),
            Missing::Open(Shared::Mesh) => ("ana_open_mesh", &[]),
            Missing::Part => ("ana_missing_part", &[]),
            Missing::PartNotFound(name) => ("ana_missing_not_found", &[name]),
            Missing::PartNotUpdated(name) => ("ana_missing_update", &[name]),
            Missing::Solid => ("ana_missing_solid", &[]),
            Missing::SolidFailed(why) => ("ana_missing_solid_failed", &[why]),
            Missing::Material => ("ana_missing_material", &[]),
            Missing::MaterialOf(body) => ("ana_missing_material_of", &[body]),
            Missing::Body(body) => ("ana_missing_body", &[body]),
            Missing::NoBody => ("ana_missing_bodies", &[]),
            Missing::LeftOut { item, body } => ("ana_missing_left_out", &[item, body]),
            Missing::BoltMoved(name) => ("ana_missing_bolt", &[name]),
            Missing::NotTaken(name) => ("ana_missing_not_taken", &[name]),
            Missing::OwnState(name) => ("ana_missing_own_state", &[name]),
            Missing::PliesOwnState(name) => ("ana_missing_plies_own_state", &[name]),
            Missing::Restraint => ("ana_missing_restraint", &[]),
            Missing::Feed(key) | Missing::Load(key) => (key, &[]),
            Missing::Shaking => ("ana_missing_table", &[]),
            Missing::Input(study) => ("ana_missing_input", &[study]),
            Missing::Answer(study) => ("ana_missing_answer", &[study]),
            Missing::Face { item, face } => ("ana_missing_face", &[item, face]),
            Missing::SizeBody(item) => ("ana_missing_size_body", &[item]),
            Missing::Unsure { item, face } => ("ana_unsure_face", &[item, face]),
        };
        args.iter()
            .fold(tr(lang, key).to_owned(), |t, a| t.replacen("{}", a, 1))
    }
}

/// Something that computes but is probably not meant.
#[derive(Clone, Debug, PartialEq)]
pub enum Warning {
    /// What this item stands on has another number now: its name, and the
    /// face or edge as it was called and as it is.
    Followed {
        item: String,
        was: String,
        now: String,
    },
    /// The rule of this group finds so many faces it does not hold, and so
    /// many it holds are none of them any more.
    GroupChanged(String, usize, usize),
    /// The rule of this group cannot be asked, and why.
    GroupLost(String, String),
    NoLoad,
    /// Its base is shaken: its loads do nothing.
    LoadsAtRest,
    /// The load of this name is zero.
    ZeroLoad(String),
    /// Linear elements.
    LinearElements,
    /// Nothing holds the part of a frequency case.
    Free,
    /// The restraint of this name holds nothing.
    IdleRestraint(String),
    /// The part is warmer, but its material does not expand.
    NoExpansion,
    /// The material of this name is stiffer one way than another, but is
    /// computed as alike in every direction.
    OneStiffness(String),
    /// Temperatures strain a body of this material, whose stiffness and
    /// strength are taken at one temperature.
    OneTemperature(String),
    /// Nothing holds this body to the others or to the ground.
    LooseBody(String),
    /// The document has got a body the analysis does not list.
    NewBody(String),
    /// This component of the product is not in the analysis, or not as it
    /// should be: its name and why.
    NotHere(String),
    /// The faces of this connection were further apart when it was found
    /// than it reaches, mm.
    Apart(String, f64),
    /// The connection of this name joins nothing: a side is empty or on a
    /// body that is left out.
    JoinsNothing(String),
    /// The faces of this connection can part, but not in a vibration; do
    /// they slide there?
    StaysTogether(String, bool),
    /// These two connections join the same faces: the stiffer one takes it all.
    JoinedTwice(String, String),
    /// Friction in the connection of this name takes many steps.
    Friction(String),
    /// The damper of this name counts only where parts are shaken.
    IdleDamper(String),
}

impl Warning {
    pub fn text(&self, lang: Lang) -> String {
        match self {
            Warning::Followed { item, was, now } => [item, now, was]
                .into_iter()
                .fold(tr(lang, "ana_warn_followed").to_owned(), |t, a| {
                    t.replacen("{}", a, 1)
                }),
            Warning::GroupChanged(name, new, gone) => tr(lang, "ana_warn_group_changed")
                .replacen("{}", name, 1)
                .replacen("{}", &new.to_string(), 1)
                .replacen("{}", &gone.to_string(), 1),
            Warning::GroupLost(name, why) => tr(lang, "ana_warn_group_lost")
                .replacen("{}", name, 1)
                .replacen("{}", why, 1),
            Warning::LooseBody(name) => tr(lang, "ana_warn_loose").replace("{}", name),
            Warning::NewBody(name) => tr(lang, "ana_warn_new_body").replace("{}", name),
            Warning::NotHere(what) => tr(lang, "ana_warn_not_here").replacen("{}", what, 1),
            Warning::JoinsNothing(name) => tr(lang, "ana_warn_joins_nothing").replace("{}", name),
            Warning::StaysTogether(name, slides) => {
                let key = match slides {
                    true => "ana_warn_together_slides",
                    false => "ana_warn_together",
                };
                tr(lang, key).replace("{}", name)
            }
            Warning::JoinedTwice(one, other) => tr(lang, "ana_warn_joined_twice")
                .replacen("{}", one, 1)
                .replacen("{}", other, 1),
            Warning::Friction(name) => tr(lang, "ana_warn_friction").replace("{}", name),
            Warning::IdleDamper(name) => tr(lang, "ana_warn_damper").replace("{}", name),
            Warning::Apart(name, gap) => tr(lang, "ana_warn_apart")
                .replacen("{}", name, 1)
                .replacen("{}", &crate::command::number_text(*gap, 3), 1),
            Warning::NoLoad => tr(lang, "ana_warn_no_load").to_owned(),
            Warning::LoadsAtRest => tr(lang, "ana_warn_loads_at_rest").to_owned(),
            Warning::ZeroLoad(name) => tr(lang, "ana_warn_zero_load").replace("{}", name),
            Warning::IdleRestraint(name) => tr(lang, "ana_warn_idle").replace("{}", name),
            Warning::NoExpansion => tr(lang, "ana_warn_expansion").to_owned(),
            Warning::OneStiffness(name) => tr(lang, "ana_warn_directions").replace("{}", name),
            Warning::OneTemperature(name) => {
                tr(lang, "ana_warn_one_temperature").replace("{}", name)
            }
            Warning::Free => tr(lang, "ana_warn_free").to_owned(),
            Warning::LinearElements => tr(lang, "ana_warn_linear").to_owned(),
        }
    }
}

/// The state of the solution.
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// Cannot be computed yet: everything that is missing.
    Incomplete(Vec<Missing>),
    /// The last computation of exactly this failed, with the reason.
    Failed(String),
    /// Never computed, or changed since it was.
    OutOfDate { computed: bool },
    /// The stored solution is the one of this document.
    UpToDate,
}

impl Status {
    /// The studies whose results go in and are not up to date.
    fn waiting_for(&self) -> Vec<&str> {
        let missing = match self {
            Status::Incomplete(m) => m.as_slice(),
            _ => &[],
        };
        let of = |m| match m {
            &Missing::Input(ref name) => Some(name.as_str()),
            _ => None,
        };
        missing.iter().filter_map(of).collect()
    }

    /// Is it complete in itself and only waits for the results of others?
    /// Compute then runs these first.
    pub fn waits(&self) -> bool {
        let Status::Incomplete(missing) = self else {
            return false;
        };
        !missing.is_empty() && self.waiting_for().len() == missing.len()
    }

    pub fn text(&self, lang: Lang) -> String {
        match self {
            Status::Incomplete(_) if self.waits() => {
                let names = self.waiting_for().join(", ");
                tr(lang, "ana_status_waiting").replace("{}", &names)
            }
            Status::Incomplete(m) => {
                let list: Vec<String> = m.iter().map(|m| m.text(lang)).collect();
                tr(lang, "ana_status_incomplete").replace("{}", &list.join("; "))
            }
            Status::Failed(why) => tr(lang, "ana_status_failed").replace("{}", why),
            Status::OutOfDate { computed: true } => tr(lang, "ana_status_changed").to_owned(),
            Status::OutOfDate { computed: false } => tr(lang, "ana_status_not_computed").to_owned(),
            Status::UpToDate => tr(lang, "ana_status_up_to_date").to_owned(),
        }
    }
}

/// The face of `solid` that `support` stands on, if it is still there.
#[doc(hidden)]
pub fn face_of(solid: &Shape, support: &Support) -> Option<usize> {
    if solid.feature != support.shown() {
        return None;
    }
    match solid.resolve(&SubName::Face(support.face)) {
        Ok(SubRef::Face(i)) => Some(i),
        _ => None,
    }
}

/// The edge of `solid` that `support` stands on, if it stands on one that
/// is still there.
#[doc(hidden)]
pub fn edge_of(solid: &Shape, support: &Support) -> Option<usize> {
    let edge = support.edge.as_ref().filter(|_| !support.is_corner())?;
    if solid.feature != support.shown() {
        return None;
    }
    match solid.resolve(&SubName::Edge(edge.clone())) {
        Ok(SubRef::Edge(i)) => Some(i),
        _ => None,
    }
}

/// The corner of `solid` that `support` stands on, if it stands on one that
/// is still there.
#[doc(hidden)]
pub fn corner_of(solid: &Shape, support: &Support) -> Option<usize> {
    let corner = support.edge.as_ref().filter(|_| support.is_corner())?;
    if solid.feature != support.shown() {
        return None;
    }
    match solid.resolve(&SubName::Vertex(corner.clone())) {
        Ok(SubRef::Vertex(i)) => Some(i),
        _ => None,
    }
}

/// The study the commands work on: the one last chosen in the tree, else
/// the first. An analysis may have none.
pub fn current<'a>(a: &'a Analysis, sources: &Sources) -> Option<&'a Study> {
    let chosen = sources.current.and_then(|id| a.study(id));
    chosen.or(a.studies.first())
}

/// The current study, or while there is none a blank one on the materials of
/// the parts: what the bodies then show of themselves.
#[doc(hidden)]
pub fn current_or_blank<'a>(a: &'a Analysis, sources: &Sources) -> Cow<'a, Study> {
    match current(a, sources) {
        Some(study) => Cow::Borrowed(study),
        None => Cow::Owned(a.blank_study()),
    }
}

/// The mesh the commands work on: that of the current study, or the one
/// there is while the analysis has no study.
pub fn current_mesh<'a>(a: &'a Analysis, sources: &Sources) -> &'a MeshPart {
    current(a, sources).map_or(&a.meshes[0], |s| a.mesh_of(s))
}

/// The id of that mesh, to change it. A study without a mesh is given one
/// ([`Analysis::mesh_to_edit`]): changing a mesh for a study says it uses it.
#[doc(hidden)]
pub fn mesh_to_edit(a: &mut Analysis, sources: &Sources) -> Result<ItemId, &'static str> {
    match current(a, sources).map(|s| s.id) {
        Some(study) => a.mesh_to_edit(study),
        None => Ok(a.meshes[0].id),
    }
}

/// The material `study` is computed with: the analysis' own, else the
/// part's, with its values at the temperature of the analysis.
pub fn material<'a>(
    a: &'a Analysis,
    study: &Study,
    source: &'a Source,
) -> Option<Cow<'a, Material>> {
    let body = source.solid(a.mesh_of(study).body)?.feature;
    let m = resolved(a.material_of(study), source.material(body), a.temperature)?;
    Some(source.with_its_mass(body, m))
}

/// The material that counts, of the analysis' own and the part's, with its
/// values at `celsius` (`None`: room temperature).
pub fn resolved<'a>(
    own: Option<&'a Material>,
    of_part: Option<&'a Material>,
    celsius: Option<f64>,
) -> Option<Cow<'a, Material>> {
    let material = own.or(of_part)?;
    Some(match celsius {
        Some(t) => Cow::Owned(material.at(t)),
        None => Cow::Borrowed(material),
    })
}

/// The mass of the body of `study`, or of all its bodies, kg: the volume
/// as it is now times the density.
pub fn mass(a: &Analysis, study: &Study, source: &Source) -> Option<f64> {
    if bodies::is_structure(a) {
        let mass = |t: &bodies::Taking| {
            let own = bodies::material_of_body(a, study, source, t.entry)?;
            Some(source.volume(t.solid.feature)? * own.density_per_mm3())
        };
        return bodies::taking(a, source).iter().map(mass).sum();
    }
    let solid = source.solid(a.mesh_of(study).body)?;
    let density = material(a, study, source)?.density_per_mm3();
    Some(source.volume(solid.feature)? * density)
}

/// Do the walls of the solid shown under `body` come from plies, which bring
/// their own material?
fn of_plies(study: &Study, source: &Source, body: FeatureId) -> bool {
    let layup = |f: Filled<StudyForm>| f.of.id == THIN.id && f.settings.chosen("walls") == "layup";
    study.kind.form().is_some_and(layup) && source.layup(body).is_some()
}

/// Does a load of `study` say that body `b` is made of the plies of its
/// layup? One on no face stands for every body that has some.
fn is_laid_in(a: &Analysis, study: &Study, source: &Source, b: &AnalysedBody) -> bool {
    let plies = |l: &&Item<Load>| l.what.is_form(PLIES_IN_BODY.id);
    study.loads.iter().filter(plies).any(|l| {
        let on = a.with_groups(&l.supports, &l.groups);
        match on.is_empty() {
            true => source.layup(b.shown()).is_some(),
            false => on.iter().any(|s| s.shown() == b.shown()),
        }
    })
}

/// Is there no material, or one without the values `study` needs? A kind that
/// is content with one without any values needs none.
fn lacks_values(study: &Study, m: Option<Cow<Material>>) -> bool {
    let m = m.unwrap_or(Cow::Owned(Material::BLANK));
    study.kind.reads_material() && !(study.kind.about().has_values)(&m)
}

/// What a study on a single solid lacks of it.
fn missing_of_solid(a: &Analysis, study: &Study, source: &Source, out: &mut Vec<Missing>) {
    if study.kind.about().basis == Basis::Numbers {
        return;
    }
    let Some(solid) = source.solid(a.mesh_of(study).body) else {
        out.push(Missing::Solid);
        return;
    };
    let has_input = study.needs_bodies() && !study.is_open(Shared::Material);
    let needed = has_input && !of_plies(study, source, solid.feature);
    if needed && lacks_values(study, material(a, study, source)) {
        out.push(Missing::Material);
    }
}

/// What a study on several bodies lacks of them.
fn missing_of_bodies(a: &Analysis, study: &Study, source: &Source, out: &mut Vec<Missing>) {
    let lost = bodies::lost_bodies(a, source).into_iter();
    out.extend(lost.map(|b| Missing::Body(b.name.clone())));
    let taking = bodies::taking(a, source);
    if taking.is_empty() && study.kind.about().basis != Basis::Numbers {
        out.push(Missing::NoBody);
    }
    if !study.needs_bodies() || study.is_open(Shared::Material) {
        return;
    }
    for t in &taking {
        let own = bodies::material_of_body(a, study, source, t.entry);
        if !of_plies(study, source, t.solid.feature) && lacks_values(study, own) {
            out.push(Missing::MaterialOf(t.entry.name.clone()));
        }
    }
    for c in a.connections.iter().filter(|c| c.on) {
        if !matches!(c.behaviour, Behaviour::Bolt(_)) {
            continue;
        }
        if bolt_moved(a, c, source) {
            out.push(Missing::BoltMoved(c.name.clone()));
        } else if lacks_values(study, material_of_bolt(a, study, source, c)) {
            out.push(Missing::MaterialOf(c.name.clone()));
        }
    }
}

/// Everything `study` lacks to be computed, in the order of the tree.
pub fn missing(a: &Analysis, study: &Study, sources: &Sources) -> Vec<Missing> {
    let mut out = lacks_itself(a, study, sources);
    if a.document.is_none() || sources.source.is_none() {
        return out;
    }
    // The links make no circle: a checked document (analysis/graph.rs).
    for from in study.inputs.iter().filter_map(|i| a.study(i.from)) {
        if status(a, from, sources) != Status::UpToDate {
            out.push(Missing::Input(from.name.clone()));
        }
    }
    // Those that answer it are computed with it: they may have no result yet,
    // but have to be complete.
    let ring = a.ring_of(study.id).into_iter();
    let others = ring.filter(|id| *id != study.id && !study.takes(*id));
    for other in others.filter_map(|id| a.study(id)) {
        if !lacks_itself(a, other, sources).is_empty() {
            out.push(Missing::Answer(other.name.clone()));
        }
    }
    out
}

/// What `study` lacks beside the results of others.
fn lacks_itself(a: &Analysis, study: &Study, sources: &Sources) -> Vec<Missing> {
    let Some(link) = &a.document else {
        return vec![Missing::Part];
    };
    let Some(source) = &sources.source else {
        return vec![Missing::PartNotFound(link.name.clone())];
    };
    let mut out = Vec::new();
    if source.not_updated {
        out.push(Missing::PartNotUpdated(source.link.name.clone()));
    }
    // A flow makes its own cells: without a mesh it has no sizes in single places.
    let needed = |w: &Shared| *w != Shared::Mesh || study.kind.is_sized();
    out.extend(study.open_inputs().filter(needed).map(Missing::Open));
    let has_bodies = !study.is_open(Shared::Geometry);
    match bodies::is_structure(a) {
        _ if !has_bodies => {}
        true => missing_of_bodies(a, study, source, &mut out),
        false => missing_of_solid(a, study, source, &mut out),
    }
    if let (Some(why), None) = (&source.failed, source.solids().next()) {
        for m in &mut out {
            if matches!(m, Missing::Solid | Missing::NoBody) {
                *m = Missing::SolidFailed(why.clone());
            }
        }
    }
    out.extend(
        study
            .not_taken()
            .map(|i| Missing::NotTaken(i.name.to_owned())),
    );
    if takes_one_stiffness(study.kind) || study.kind.form().is_some() {
        let own = |b: &&AnalysedBody| b.on && b.has_own_state();
        let refused = !study.kind.takes_own_state() || study.slice.is_some();
        for b in a.bodies.iter().filter(own) {
            if refused {
                out.push(Missing::OwnState(b.name.clone()));
            } else if is_laid_in(a, study, source, b) {
                out.push(Missing::PliesOwnState(b.name.clone()));
            }
        }
    }
    let kind = study.kind.about();
    let bearing = |r: &Restraint| *r != Restraint::Wheel;
    let needs_support = kind.held == Held::Must || study.lacks_base();
    let held = study.restraints.iter().any(|r| bearing(&r.what));
    if needs_support && !held && !study.is_let_free() {
        out.push(Missing::Restraint);
    }
    if let Some((fits, key)) = kind.needs_load {
        // A flow knows how warm it is; a chain brings results of another study.
        let cooled = study.input(FILM).is_some();
        // What another case leaves behind is an unbalance as well.
        let unbalanced = study.input(LEFT).is_some();
        let brought = sources.brought.contains_key(&study.id);
        if !cooled && !brought && !unbalanced && !study.loads.iter().any(|l| fits(&l.what)) {
            out.push(Missing::Load(key));
        }
    }
    if study.lacks_shaking_load() {
        out.push(Missing::Load("ana_missing_shaking_load"));
    }
    if study.lacks_curve() {
        out.push(Missing::Shaking);
    }
    if study.lacks_recording() {
        out.push(Missing::Feed("ana_missing_recording"));
    }
    let lacking = kind.feeds.iter().filter(|f| study.input(f.what).is_none());
    let lacking = lacking.filter(|f| !study.has_instead(f.what));
    out.extend(lacking.filter_map(|f| f.needed.map(Missing::Feed)));
    if has_bodies {
        out.extend(crate::analysis_picks::missing(a, study, source));
        out.extend(crate::analysis_picks::missing_of_sizes(a, study, source));
    }
    out
}

/// Do the joints of the product hold its bodies, and not what the analysis
/// has?
fn is_of_joints(study: &Study) -> bool {
    study.kind.form().is_some_and(|f| f.of.joints)
}

/// What is doubtful in `study`.
pub fn warnings(a: &Analysis, study: &Study) -> Vec<Warning> {
    let mut out = Vec::new();
    let loads = &study.loads;
    let kind = study.kind.about();
    if kind.loads.is_some()
        && kind.needs_load.is_none()
        && study.kind.shaking().is_none()
        && study.kind.blow().is_none()
        && !is_of_joints(study)
        && study.acting_loads().next().is_none()
        && study.inputs.is_empty()
    {
        out.push(Warning::NoLoad);
    }
    if !study.loads_count() && study.acting_loads().next().is_some() {
        out.push(Warning::LoadsAtRest);
    }
    // What flies is not meant to be held.
    let flies = study.kind.blow().is_some();
    // One that is shaken says itself what a free part does.
    let shaken = study.kind.shaking().is_some();
    // A condensed part is held by what it is joined to later.
    let joined = study.kind.form().is_some_and(|f| f.of.id == CONDENSED.id);
    let meant = flies || shaken || joined;
    if kind.held == Held::CanFloat && !meant && study.restraints.is_empty() {
        out.push(Warning::Free);
    }
    let idle = study.restraints.iter();
    let idle = idle.filter(|r| r.what.is_idle() && study.given_to(r.id).is_none());
    out.extend(idle.map(|r| Warning::IdleRestraint(r.name.clone())));
    out.extend(
        loads
            .iter()
            .filter(|l| study.is_idle_load(l))
            .map(|l| Warning::ZeroLoad(l.name.clone())),
    );
    let linear = a.mesh_of(study).order == crate::analysis::ElementOrder::Linear;
    if linear && study.kind.is_sized() {
        out.push(Warning::LinearElements);
    }
    out
}

/// What is doubtful about the bodies of `study` and what joins them.
pub fn structure_warnings(a: &Analysis, study: &Study, source: &Source) -> Vec<Warning> {
    let mut out = crate::analysis_picks::followed(a, study, source);
    let used = analysis_rules::groups_of(a, study);
    for change in analysis_rules::changes(a, source) {
        let Some(group) = a.group(change.group).filter(|g| used.contains(&g.id)) else {
            continue;
        };
        let name = group.name.clone();
        out.push(match change.now {
            Ok(_) => Warning::GroupChanged(name, change.new.len(), change.gone),
            Err(why) => Warning::GroupLost(name, why),
        });
    }
    if study.needs_bodies() {
        let away = source.absent.iter().map(|a| a.text(Lang::En));
        out.extend(away.map(Warning::NotHere));
    }
    if !bodies::is_structure(a) || !study.needs_bodies() {
        return out;
    }
    let new = bodies::unlisted_bodies(a, source).into_iter();
    out.extend(new.map(|n| Warning::NewBody(n.to_owned())));
    // How bodies hold on to each other does not count in a flow.
    if study.kind.flowing().is_some() || is_of_joints(study) {
        return out;
    }
    let taking = bodies::taking(a, source);
    // Every body of a study that can float or takes no restraints and that nothing holds moves freely with
    // what it is joined to: only what falls apart is doubtful there.
    let loose = bodies::loose_bodies(a, study, &taking);
    let kind = study.kind.about();
    let floats = matches!(kind.held, Held::CanFloat | Held::Not) || study.is_let_free();
    let free = floats && loose.len() == taking.len();
    if !free {
        out.extend(loose.into_iter().map(|n| Warning::LooseBody(n.to_owned())));
    }
    let joins = bodies::joining(a, &taking);
    for c in a.connections.iter().filter(|c| c.on) {
        if !joins.iter().any(|j| j.connection.id == c.id) {
            out.push(Warning::JoinsNothing(c.name.clone()));
        } else if let (Some(m), Some(reach)) = (&c.measured, c.reach) {
            if c.behaviour.is_contact() && m.gap[0] > reach {
                out.push(Warning::Apart(c.name.clone(), m.gap[0]));
            }
        }
    }
    let touching = joins.iter().filter(|j| j.connection.behaviour.is_contact());
    let touching: Vec<&bodies::Joining> = touching.collect();
    for (i, one) in touching.iter().enumerate() {
        for other in &touching[i + 1..] {
            let share =
                |a: usize, b: usize| one.sides[a].iter().any(|f| other.sides[b].contains(f));
            if (share(0, 0) && share(1, 1)) || (share(0, 1) && share(1, 0)) {
                let [one, other] = [one, other].map(|j| j.connection.name.clone());
                out.push(Warning::JoinedTwice(one, other));
            }
        }
    }
    if study.kind.shaking().is_none() {
        let hits = study.kind.blow().is_some();
        let slows = |b: Behaviour| matches!(b, Behaviour::Strut(s) if s.damping > 0.0);
        let on = joins.iter().map(|j| j.connection);
        let idle = on.filter(|c| slows(c.behaviour) && (hits || c.behaviour.is_damper()));
        out.extend(idle.map(|c| Warning::IdleDamper(c.name.clone())));
    }
    let joining = joins.iter().map(|j| j.connection);
    out.extend(joining.filter_map(|c| opening_warning(c, kind.joints_open)));
    out
}

/// What to know of a connection whose sides can part: friction takes long,
/// and in a vibration, which is small, the faces that touch stay together.
fn opening_warning(c: &Connection, can_open: bool) -> Option<Warning> {
    let rubs = matches!(c.behaviour, Behaviour::Friction(mu) if mu > 0.0);
    let name = c.name.clone();
    if can_open {
        return rubs.then_some(Warning::Friction(name));
    }
    let slides = !rubs && !matches!(c.behaviour, Behaviour::Rough | Behaviour::Glued(_));
    let together = Warning::StaysTogether(name, slides);
    c.behaviour.opens().then_some(together)
}

/// What is doubtful about the materials of `study`.
pub fn material_warnings(a: &Analysis, study: &Study, source: &Source) -> Vec<Warning> {
    let warmer = |l: &Load| matches!(l, Load::Temperature(t) if *t != 0.0);
    let still = material(a, study, source).is_some_and(|m| m.thermal_expansion == 0.0);
    let warmed = study.loads.iter().any(|l| warmer(&l.what)) || study.is_warmed();
    let still = (still && warmed).then_some(Warning::NoExpansion);
    let mut out: Vec<Warning> = still.into_iter().collect();
    let mut evened: Vec<String> = Vec::new();
    for m in evened_materials(a, study, source) {
        let directions = m.full_data().is_directional(Property::Elasticity);
        if directions && !evened.contains(&m.name) {
            evened.push(m.name.clone());
        }
    }
    out.extend(evened.into_iter().map(Warning::OneStiffness));
    let fed = study.input(TEMPERATURE).is_some_and(|i| !i.by_place);
    if fed && study.kind.follows_the_place() {
        let mut named: Vec<String> = Vec::new();
        for m in materials_of(a, study, source) {
            let data = m.full_data();
            let over = |p| data.points_of(p).len() > 1;
            let changes = over(Property::Elasticity) || over(Property::YieldStrength);
            if changes && !named.contains(&m.name) {
                named.push(m.name.clone());
            }
        }
        out.extend(named.into_iter().map(Warning::OneTemperature));
    }
    out
}

/// Is `kind` a study of solids, whose engines know one stiffness for every
/// direction?
fn takes_one_stiffness(kind: StudyKind) -> bool {
    match kind {
        StudyKind::Static
        | StudyKind::Frequency { .. }
        | StudyKind::Nonlinear(_)
        | StudyKind::Drop(_)
        | StudyKind::Impact(_)
        | StudyKind::Buckling { .. }
        | StudyKind::Rotor(_)
        | StudyKind::Harmonic(_)
        | StudyKind::Random(_)
        | StudyKind::Shock(_)
        | StudyKind::MotionOverTime(_) => true,
        StudyKind::Combined
        | StudyKind::HeatSteady
        | StudyKind::HeatOverTime(_)
        | StudyKind::FlowThrough(_)
        | StudyKind::FlowAround(_)
        | StudyKind::Fatigue(_)
        | StudyKind::Form(_) => false,
    }
}

/// The materials `study` takes as alike in every direction whatever they are:
/// of bodies whose axes are not given, or do not count in it.
fn evened_materials<'a>(
    a: &'a Analysis,
    study: &Study,
    source: &'a Source,
) -> Vec<Cow<'a, Material>> {
    let solid = takes_one_stiffness(study.kind);
    if !bodies::is_structure(a) {
        let own = material(a, study, source).filter(|_| solid);
        return own.into_iter().collect();
    }
    // Studies of other kinds are told only where axes were given in vain.
    let form = study.kind.form().is_some() && study.kind.reads_material();
    let on = bodies::taking(a, source).into_iter().map(|t| t.entry);
    let on = on.filter(|b| match b.grain {
        Some(_) => (solid || form) && !study.kind.follows_the_axes(),
        None => solid,
    });
    on.filter_map(|b| bodies::material_of_body(a, study, source, b))
        .collect()
}

/// The materials of all bodies `study` is about.
fn materials_of<'a>(a: &'a Analysis, study: &Study, source: &'a Source) -> Vec<Cow<'a, Material>> {
    if !bodies::is_structure(a) {
        return material(a, study, source).into_iter().collect();
    }
    let on = bodies::taking(a, source);
    let of = |t: &bodies::Taking| bodies::material_of_body(a, study, source, t.entry);
    on.iter().filter_map(of).collect()
}

/// Where the solution of `study` stands. A condition the study cannot take (from
/// a file) bars a new Compute, not the solution computed with it there.
pub fn status(a: &Analysis, study: &Study, sources: &Sources) -> Status {
    let mut missing = missing(a, study, sources);
    let only_not_taken =
        !missing.is_empty() && missing.iter().all(|m| matches!(m, Missing::NotTaken(_)));
    if let (Some(solution), Some(source), true) = (&study.solution, &sources.source, only_not_taken)
    {
        if solution.stamp == stamp(a, study, source) {
            missing.clear();
        }
    }
    let source = match &sources.source {
        Some(s) if missing.is_empty() => s,
        _ => return Status::Incomplete(missing),
    };
    let now = stamp(a, study, source);
    if let Some((_, why)) = sources.failed.get(&study.id).filter(|f| f.0 == now) {
        return Status::Failed(why.clone());
    }
    match &study.solution {
        Some(s) if s.stamp == now => Status::UpToDate,
        s => Status::OutOfDate {
            computed: s.is_some(),
        },
    }
}

/// The stored solution of `study`, only while it is up to date.
pub fn current_solution<'a>(
    a: &Analysis,
    study: &'a Study,
    sources: &Sources,
) -> Option<&'a Solution> {
    (status(a, study, sources) == Status::UpToDate)
        .then_some(study.solution.as_ref())
        .flatten()
}

/// The fields of the current solution of `study`: computed in this session
/// or read from the results file.
pub fn current_fields(
    a: &Analysis,
    study: &Study,
    sources: &Sources,
) -> Option<std::sync::Arc<Fields>> {
    let solution = current_solution(a, study, sources)?;
    sources.fields(study.id, &solution.stamp)
}

/// Has `study` a solution whose picture was kept and is not at hand: the results
/// file was not found? Not when there never was one to draw.
pub fn is_picture_lost(a: &Analysis, study: &Study, sources: &Sources) -> bool {
    current_solution(a, study, sources).is_some()
        && study.has_picture()
        && current_fields(a, study, sources).is_none()
}

/// What the numbers of a design depend on when the cases `cases` are computed
/// for it.
#[doc(hidden)]
pub fn design_stamp(a: &Analysis, cases: &[ItemId], source: &Source) -> String {
    let studies = cases.iter().filter_map(|id| a.study(*id));
    let all: Vec<String> = studies.map(|s| stamp(a, s, source)).collect();
    crate::drawing::fingerprint(&all.join(" "))
}

/// Do the numbers of `study` hold for the analysis and its design as they
/// are now?
#[doc(hidden)]
pub fn designs_hold(a: &Analysis, study: &ParameterStudy, source: &Source) -> bool {
    let table = study.outcome.as_ref();
    table.is_some_and(|t| t.stamps.contains(&design_stamp(a, &t.cases, source)))
}

/// The first study with a current solution, the current one before others.
#[doc(hidden)]
pub fn solved(a: &Analysis, sources: &Sources) -> Option<ItemId> {
    let first = current(a, sources);
    (first.into_iter())
        .chain(&a.studies)
        .find(|s| status(a, s, sources) == Status::UpToDate)
        .map(|s| s.id)
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a study of shells or beams refuses of its connections, restraints and
//! loads, all at once and without a mesh (docs/design/told-before.md, "Refused
//! before the mesh"). Compute lists it, and a computation asks before it makes
//! its first mesh, which takes a minute.

use super::conditions::{not_bonded, OnEach};
use super::thin::{refused_far, Taken};
use crate::analysis::{
    Analysis, Behaviour, ItemId, Settings, Study, Support, FRAME, THIN, THIN_BLOW,
};
use crate::analysis_bodies::{is_structure, taking};
use crate::analysis_run::reason;
use crate::analysis_source::Source;
use crate::build::Shape;
use crate::engines::{bodies_of, Job};
use crate::i18n::Lang;
use kangal_analysis::AnalysisError;
use std::collections::BTreeSet;

/// One thing that cannot be computed as it is set.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Refused {
    /// The connection, restraint or load.
    pub item: Option<ItemId>,
    /// With its name and what it stands on.
    pub why: String,
}

/// Do bodies hold on to each other in `study` only where they are bonded?
pub(crate) fn only_bonds(study: &Study) -> bool {
    let of = study.kind.form().map(|f| f.of.id);
    of.is_some_and(|id| [THIN.id, FRAME.id, THIN_BLOW.id].contains(&id))
}

/// The connections `study` refuses since they are not bonded.
pub(crate) fn to_bond(a: &Analysis, study: &Study, source: &Source) -> Vec<ItemId> {
    match only_bonds(study) {
        true => not_bonded(a, source).map(|c| c.id).collect(),
        false => Vec::new(),
    }
}

/// `a` with the connections `of` bonded.
pub(crate) fn bonded(a: &Analysis, of: &[ItemId]) -> Analysis {
    let mut next = a.clone();
    for id in of {
        if let Some(c) = next.connection_mut(*id) {
            c.behaviour = Behaviour::Bonded;
            // The next search leaves it so.
            c.origin = crate::analysis::Origin::Changed;
        }
    }
    next
}

/// All that `study` refuses, as far as it is known without a mesh.
pub(crate) fn refused(a: &Analysis, study: &Study, source: &Source, lang: Lang) -> Vec<Refused> {
    let Some(form) = study.kind.form().filter(|_| only_bonds(study)) else {
        return Vec::new();
    };
    let mut out: Vec<Refused> = not_bonded(a, source)
        .map(|c| Refused {
            item: Some(c.id),
            why: format!(
                "{}: shells and beams can only be bonded; use a Static study for contacts, bolts \
                 and springs",
                c.name
            ),
        })
        .collect();
    let Ok(bodies) = bodies_of(a, study, source) else {
        return out;
    };
    let on = OnEach::about(a, study, source, &bodies);
    let mut tell = |item, e: &AnalysisError| {
        out.push(Refused {
            item: Some(item),
            why: reason(lang, e),
        });
    };
    for r in &study.restraints {
        if let Err(e) = on.held(r) {
            tell(r.id, &e);
        }
    }
    let asked = &form.settings;
    let is_blow = form.of.id == THIN_BLOW.id;
    // A frequency does not depend on the loads, and a blow takes none.
    let loads = !is_blow && asked.chosen("seeks") != "frequencies";
    for l in study.loads.iter().filter(|_| loads) {
        if let Err(e) = on.acts(l) {
            tell(l.id, &e);
        }
    }
    if form.of.id == THIN.id {
        out.extend(of_thin(a, study, source, asked, &on, loads));
    }
    out
}

/// Why `job` is not computed, before it makes its first mesh: nothing acts in it,
/// or all that is refused as one error.
pub(crate) fn refusal(job: &Job, lang: Lang) -> Option<AnalysisError> {
    if let Some(why) = crate::nothing_acts::refusal(job) {
        return Some(why);
    }
    let all = refused(job.a, job.study, job.source, lang);
    let all: Vec<String> = all.into_iter().map(|r| r.why).collect();
    (!all.is_empty()).then(|| AnalysisError::Condition(all.join("; ")))
}

/// What only a Thin Part study asks of its bodies and faces.
fn of_thin(
    a: &Analysis,
    study: &Study,
    source: &Source,
    asked: &Settings,
    on: &OnEach,
    loads: bool,
) -> Vec<Refused> {
    let mut out = Vec::new();
    let solids: Vec<&Shape> = match is_structure(a) {
        true => taking(a, source).into_iter().map(|t| t.solid).collect(),
        false => source.solid(a.mesh_of(study).body).into_iter().collect(),
    };
    let is_wall = |s: &Shape| Taken::asked(study, s).chosen("taken") == "wall";
    let of_plies = asked.chosen("walls") == "layup";
    let laid = |s: &&Shape| of_plies && is_wall(s) && source.layup(s.feature).is_some();
    let walls = solids.iter().all(|s| is_wall(s));
    if let Some(why) = refused_far(asked, walls, solids.iter().any(|s| laid(s))) {
        out.push(Refused {
            item: Some(study.id),
            why: why.to_owned(),
        });
    }
    let laid: Vec<(&Shape, BTreeSet<usize>)> = (solids.iter().copied())
        .filter(laid)
        .filter_map(|s| Some((s, taken_faces(source, s)?)))
        .collect();
    let mut look = |item: ItemId, name: &str, on: &[Support]| {
        let faces = off_walls(on, &laid);
        if !faces.is_empty() {
            out.push(Refused {
                item: Some(item),
                why: beside_walls(name, &faces),
            });
        }
    };
    for r in &study.restraints {
        look(r.id, &r.name, &a.with_groups(&r.supports, &r.groups));
    }
    // What acts on the whole body, and the axis it turns about, stand on no wall.
    let acting = study.loads.iter();
    for l in acting.filter(|l| loads && !matches!(on.acts(l), Ok(None))) {
        look(l.id, &l.name, &a.with_groups(&l.supports, &l.groups));
    }
    out
}

/// The words for faces that no wall ends or lies on.
pub(super) fn beside_walls(name: &str, faces: &[String]) -> String {
    format!(
        "{name}: {} {} neither a side nor an end of a thin wall; take off such faces, as the \
         small ends of single plies, and choose the large face beside them",
        faces.join(", "),
        if faces.len() == 1 { "is" } else { "are" }
    )
}

/// The labels of the faces among `on` that the walls of their body do not take.
fn off_walls(on: &[Support], laid: &[(&Shape, BTreeSet<usize>)]) -> Vec<String> {
    let off = |s: &&Support| {
        let own = laid.iter().find(|(b, _)| b.feature == s.shown());
        own.is_some_and(|(solid, taken)| {
            let face = crate::analysis_state::face_of(solid, s);
            face.is_some_and(|f| !taken.contains(&f))
        })
    };
    let own = on.iter().filter(|s| s.edge.is_none()).filter(off);
    own.map(|s| s.label.clone()).collect()
}

/// The faces of a laid body that can be held and loaded: those the plies lie on,
/// those over them, and those that go up from the rim, where the walls end.
/// `None`: only its mesh can tell.
fn taken_faces(source: &Source, solid: &Shape) -> Option<BTreeSet<usize>> {
    let body = source.layup(solid.feature)?;
    let plies = body.laid.as_ref().ok()?;
    let thick: Vec<f64> = (plies.plies.iter())
        .map(|p| (p.layer.thickness).unwrap_or(plies.materials[p.layer.material].thickness))
        .collect();
    let all: f64 = thick.iter().sum();
    let least = thick.iter().copied().fold(f64::INFINITY, f64::min);
    // Among so many plies the end of the second one is as near to the rim as the
    // engine asks for (`kangal_analysis::thin`, a twentieth of the thickness).
    if least <= 0.05 * all {
        return None;
    }
    let [under, over] = body.faces(solid)?;
    let faces = &solid.solid.faces;
    let edges = |f: usize| faces[f].loops.iter().flatten().map(|c| c.edge);
    let rim: BTreeSet<usize> = under.iter().flat_map(|f| edges(*f)).collect();
    let ends = (0..faces.len()).filter(|f| edges(*f).any(|e| rim.contains(&e)));
    Some(ends.chain(under.iter().copied()).chain(over).collect())
}

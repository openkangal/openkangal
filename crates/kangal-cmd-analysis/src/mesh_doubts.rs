// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a mesh cannot follow, seen before a study is computed and said with its
//! result (docs/design/solution-quality.md, "Said with the result"): a sheet in
//! one layer of flat elements, linear elements of a body that keeps its volume,
//! more elements than can be computed; why a safety factor is missing, and what
//! of plies is not judged since a strength is not known.

use crate::analysis::{
    Analysis, Blow, Connection, Family, SolvedBody, Start, Study, StudyKind, Values,
};
use crate::analysis_bodies::{is_structure, joining, material_of_body, taking};
use crate::analysis_body_meshes::plan;
use crate::analysis_case::mesh_spec;
use crate::analysis_fields::Fields;
use crate::analysis_source::Source;
use crate::analysis_state::material;
use crate::build::Shape;
use crate::i18n::tr;
use crate::material::Material;
use crate::picture::Words;
use crate::units::Quantity as Q;
use kangal_analysis::structure::nonlinear::{is_too_stiff, times_in_bending};
use kangal_analysis::MeshSpec;
use std::borrow::Cow;

/// A sheet is this many times as long as thick.
const LONG: f64 = 20.0;
/// And its middle so many times as large as a strip as wide as it is thick: a
/// bar is long and thin too.
const WIDE: f64 = 20.0;
/// Elements longer than this many thicknesses are plates lying in the wall.
const FLAT: f64 = 1.5;
/// Percent of the energy norm: with less than this the flat layer followed.
const FOLLOWED: f64 = 5.0;
/// mm: a gap that is drawn and not only the rounding of faces.
const SEEN: f64 = 0.02;

/// Something the mesh of a study cannot follow.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Doubt {
    /// The name of the body when there are several, its wall and the size of
    /// the elements, mm.
    Sheet(Option<String>, f64, f64),
    /// A sheet that is hit, taken as a solid: the same, and whether the elements
    /// lie flat in it or are small enough to follow it, at a cost.
    Struck(Option<String>, [f64; 2], bool),
    /// Linear elements of this material, which hardly changes its volume.
    Locks(String),
    /// Layers of linear bricks and wedges in a study that has no inner bending
    /// modes for them: the name of the body when there are several, and how
    /// many times too stiffly they bend, about.
    Stiff(Option<String>, f64),
    /// About so many elements: more than are computed.
    TooMany(usize),
    /// A material of plies has no strength against this: its name, and what is
    /// not judged.
    NotJudged(String, &'static str),
}

impl Doubt {
    pub(crate) fn text(&self, words: &Words) -> String {
        let (lang, f) = (words.lang, words.format);
        let fill = |key: &str, parts: &[&str]| {
            let text = tr(lang, key).to_owned();
            parts.iter().fold(text, |t, p| t.replacen("{}", p, 1))
        };
        match self {
            Doubt::Sheet(name, wall, size) => {
                let two = |v: f64| f.result(Q::Length, two_digits(v));
                let text = fill("ana_doubt_sheet", &[&two(*wall), &two(*size)]);
                (name.as_ref()).map_or(text.clone(), |n| format!("{n}: {text}"))
            }
            Doubt::Struck(name, sizes, flat) => {
                let [wall, size] = sizes.map(|v| f.result(Q::Length, two_digits(v)));
                let key = match flat {
                    true => "ana_doubt_struck_flat",
                    false => "ana_doubt_struck_slow",
                };
                let text = fill(key, &[&wall, &size]);
                (name.as_ref()).map_or(text.clone(), |n| format!("{n}: {text}"))
            }
            Doubt::Locks(name) => fill("ana_doubt_locks", &[name]),
            Doubt::NotJudged(name, what) => fill("ana_doubt_not_judged", &[what, name]),
            Doubt::Stiff(name, times) => {
                let text = fill("ana_doubt_stiff", &[&format!("{times:.1}")]);
                (name.as_ref()).map_or(text.clone(), |n| format!("{n}: {text}"))
            }
            Doubt::TooMany(count) => fill("ana_doubt_too_many", &[&count.to_string()]),
        }
    }

    pub(crate) fn is_sheet(&self) -> bool {
        matches!(self, Doubt::Sheet(..))
    }
}

/// What a drop or an impact asks of its blow.
fn blow(study: &Study) -> Option<&Blow> {
    match &study.kind {
        StudyKind::Drop(f) => Some(&f.blow),
        StudyKind::Impact(h) => Some(&h.blow),
        _ => None,
    }
}

/// The names of the bodies of `study` that do not bend.
fn stiff_bodies(a: &Analysis, study: &Study, source: &Source) -> Vec<String> {
    let Some(rigid) = blow(study).map(|b| b.rigid).filter(|r| !r.is_empty()) else {
        return Vec::new();
    };
    let on = taking(a, source).into_iter().map(|t| t.entry);
    let on = on.filter(|e| rigid.contains(e.id));
    on.map(|e| e.name.clone()).collect()
}

fn two_digits(v: f64) -> f64 {
    let ten = 10f64.powi(v.abs().max(1e-9).log10().floor() as i32 - 1);
    (v / ten).round() * ten
}

/// The thickness of `solid` when it is a sheet, flat or folded: twice its
/// volume over its surface.
fn sheet(solid: &Shape) -> Option<f64> {
    let p = crate::measure::solid_properties(&solid.solid)?;
    let (lo, hi) = solid.mesh.bounds()?;
    let long = (hi - lo).length();
    let thick = 2.0 * p.volume / (p.area + p.cavity_area);
    let thin = long >= LONG * thick && p.volume >= WIDE * thick * thick * long;
    thin.then_some(thick)
}

/// Is `study` one of the strength of solids on a mesh, which a Thin Part study
/// could take the place of?
fn is_of_strength(study: &Study) -> bool {
    let family = study.kind.about().family;
    study.needs_mesh() && matches!(family, Family::Structure | Family::Vibration)
}

/// Is `study` one that yields, bends far or is hit? Linear bricks have no inner
/// bending modes there (docs/design/nonlinear.md, "Too stiff").
fn has_plain_bricks(study: &Study) -> bool {
    matches!(
        study.kind,
        StudyKind::Nonlinear(_) | StudyKind::Drop(_) | StudyKind::Impact(_)
    )
}

/// How many times too stiffly the layers of linear elements that `spec` asks
/// for bend in `solid`, when that is worth a word. The wall is taken from volume
/// and surface: the result says it from the mesh itself.
fn too_stiff_layers(solid: &Shape, spec: &MeshSpec, poisson: f64) -> Option<f64> {
    let sweep = spec.detail.method.sweep().filter(|_| !spec.parabolic)?;
    let p = crate::measure::solid_properties(&solid.solid)?;
    let wall = 2.0 * p.volume / (p.area + p.cavity_area);
    let by_size = ((wall / spec.size).round() as usize).max(1);
    let layers = match (sweep.layers, sheet(solid)) {
        (Some(n), Some(_)) => n,
        _ => by_size,
    };
    let times = times_in_bending(poisson, spec.size / wall, layers);
    is_too_stiff(times).then_some(times)
}

/// Does a layer of elements of `size` lie flat in a wall of `thick`? A mesh
/// asked for elements across walls has them.
fn lies_flat(thick: f64, size: f64, spec: &MeshSpec) -> bool {
    size > FLAT * thick && spec.detail.across.is_none_or(|n| n < 2)
}

/// The bodies of `study` with the names of several, their mesh and material.
fn bodies<'a>(
    a: &'a Analysis,
    study: &Study,
    source: &'a Source,
) -> Vec<(
    Option<String>,
    &'a Shape,
    MeshSpec,
    Option<Cow<'a, Material>>,
)> {
    if !is_structure(a) {
        let mesh = a.mesh_of(study);
        let solid = source.solid(mesh.body).into_iter();
        let of = |s| {
            (
                None,
                s,
                mesh_spec(mesh, s, source),
                material(a, study, source),
            )
        };
        return solid.map(of).collect();
    }
    let plan = plan(a, study, source).unwrap_or_default();
    let on = taking(a, source).into_iter().zip(plan);
    on.map(|(t, p)| {
        let own = material_of_body(a, study, source, t.entry);
        (Some(t.entry.name.clone()), t.solid, p.spec, own)
    })
    .collect()
}

/// What the mesh `study` is to have cannot follow.
pub(crate) fn of_mesh(a: &Analysis, study: &Study, source: &Source) -> Vec<Doubt> {
    if !is_of_strength(study) {
        // Plies have no mesh to doubt here, but strengths that may be missing.
        return crate::forms::plies_not_judged(study, a, source);
    }
    let stiff = stiff_bodies(a, study, source);
    let mut out = Vec::new();
    for (name, solid, spec, material) in bodies(a, study, source) {
        if name.as_ref().is_some_and(|n| stiff.contains(n)) {
            continue;
        }
        if let Some(thick) = sheet(solid) {
            let flat = lies_flat(thick, spec.size, &spec);
            match blow(study) {
                Some(_) => out.push(Doubt::Struck(name.clone(), [thick, spec.size], flat)),
                None if flat => out.push(Doubt::Sheet(name.clone(), thick, spec.size)),
                None => {}
            }
        }
        if has_plain_bricks(study) {
            let poisson = material.as_ref().map_or(0.3, |m| m.poisson_ratio);
            let times = too_stiff_layers(solid, &spec, poisson);
            out.extend(times.map(|times| Doubt::Stiff(name, times)));
        }
        let keeps =
            |m: &Cow<Material>| !spec.parabolic && crate::engines::elastic(m).keeps_volume();
        let locks = material.filter(keeps).map(|m| Doubt::Locks(m.name.clone()));
        if let Some(own) = locks.filter(|l| !out.contains(l)) {
            out.push(own);
        }
    }
    out
}

/// More elements than are computed?
pub(crate) fn too_many(a: &Analysis, study: &Study, source: &Source) -> Option<Doubt> {
    if !study.needs_mesh() {
        return None;
    }
    // Decision: the mesh as the study is computed on, which is also what its time
    // is told from, so that both ask for one estimate.
    let most = match is_structure(a) {
        true => {
            let plan = plan(a, study, source).unwrap_or_default();
            plan.iter().filter_map(|p| p.elements()).max()?
        }
        false => {
            let (solid, spec) = crate::told_before::single(a, study, source)?;
            crate::worked_out::elements(solid, &spec)?
        }
    };
    kangal_analysis::is_too_many(most).then_some(Doubt::TooMany(most))
}

/// What is said with the result `values` of `study`.
pub(crate) fn of_result(
    a: &Analysis,
    study: &Study,
    source: &Source,
    (values, fields, bodies): (&Values, &Fields, &[SolvedBody]),
    words: &Words,
) -> Vec<String> {
    let error = match values {
        Values::Static(v) => v.error,
        _ => None,
    };
    let followed = error.is_some_and(|e| e < FOLLOWED);
    let doubts = of_mesh(a, study, source).into_iter();
    // The engine has said it from the mesh itself.
    let doubts = doubts.filter(|d| !matches!(d, Doubt::Stiff(..)));
    let doubts = doubts.filter(|d| !(followed && d.is_sheet()));
    // What it costs is of no use any more.
    let doubts = doubts.filter(|d| !matches!(d, Doubt::Struck(_, _, false)));
    let mut out: Vec<String> = doubts.map(|d| d.text(words)).collect();
    out.extend(closed_gaps(a, study, source, words));
    if matches!(values, Values::Static(_)) {
        out.extend(crate::brittle::said(
            a, study, source, fields, bodies, words,
        ));
    }
    out
}

/// The connections that pull faces together which are drawn apart: the result has
/// no gap there.
fn closed_gaps(a: &Analysis, study: &Study, source: &Source, words: &Words) -> Vec<String> {
    if !is_structure(a) || !is_of_strength(study) {
        return Vec::new();
    }
    let on = taking(a, source);
    let joins = joining(a, &on).into_iter().map(|j| j.connection);
    let said = |c: &Connection| {
        let gap = c.measured?.gap[1];
        let closes = c.behaviour.is_contact() && c.start == Start::Closed && gap > SEEN;
        let gap = words.format.result(Q::Length, two_digits(gap));
        let text = tr(words.lang, "ana_said_closed_gap");
        closes.then(|| text.replacen("{}", &c.name, 1).replacen("{}", &gap, 1))
    };
    joins.filter_map(said).collect()
}

#[cfg(test)]
#[path = "mesh_doubts_tests.rs"]
mod tests;

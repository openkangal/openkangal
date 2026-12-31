// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a study will take of the computer, told before it is computed, and
//! what it took, kept for the next one (docs/design/told-before.md). The
//! mathematics is in `kangal_core::runs::past`.

use crate::analysis::{Analysis, ElementOrder, Study, StudyKind};
use crate::analysis_bodies::{is_structure, mesh_with_groups};
use crate::analysis_body_meshes::plan;
use crate::analysis_case::{mesh_spec_of, size_of};
use crate::analysis_source::{Source, Sources};
use crate::analysis_state::mesh_stamp;
use crate::build::Shape;
use crate::commands::analysis_mesh::rounded;
use crate::engines::{Computed, Engine};
use crate::i18n::{tr, Lang};
use crate::options::computing::{threads, MEMORY};
use crate::options::Options;
use crate::platform::now_ms;
use crate::runs::past::{about, Ask, History, Past, Told};
use crate::units::Quantity;
use crate::worked_out;
use kangal_analysis::{solved, MeshSpec, Stage};
use std::cell::Cell;

const GB: f64 = (1u64 << 30) as f64;

/// The kind of `study` as its times are kept under.
fn kind_of(a: &Analysis, study: &Study) -> String {
    let order = match a.mesh_of(study).order {
        ElementOrder::Linear => "linear",
        ElementOrder::Parabolic => "parabolic",
    };
    format!("{} {order}", study.kind.command())
}

/// Does nobody know before how many rounds `study` takes?
fn is_in_rounds(study: &Study) -> bool {
    study.refine.is_some() || matches!(study.kind, StudyKind::Nonlinear(_))
}

/// The time of the study at work.
#[derive(Default)]
pub(crate) struct Clock {
    began: Option<f64>,
    /// When the mesh at work began, and what all of them took, ms.
    mesh: Cell<(Option<f64>, f64)>,
}

impl Clock {
    pub(crate) fn begin() -> Clock {
        Clock {
            began: now_ms(),
            mesh: Cell::default(),
        }
    }

    /// A stage begins, and the one before it is over.
    pub(crate) fn stage(&self, now: Stage) {
        let Some(time) = now_ms() else { return };
        let (began, took) = self.mesh.get();
        let took = took + began.map_or(0.0, |b| time - b);
        self.mesh.set(((now == Stage::Mesh).then_some(time), took));
    }

    /// What `study` took, now that `computed` came out of it. None of a kind
    /// without a mesh, and none that made finer meshes on its way: its last
    /// mesh does not say what it took.
    pub(crate) fn took(
        &self,
        a: &Analysis,
        study: &Study,
        source: &Source,
        computed: &Computed,
    ) -> Option<Past> {
        let made = solved::factors();
        let on_mesh = matches!(Engine::of(study), Engine::Mesh(_));
        if !on_mesh || !computed.meshes.is_empty() {
            return None;
        }
        let all = now_ms()? - self.began?;
        let mesh = self.mesh.get().1;
        Some(Past {
            kind: kind_of(a, study),
            part: source.link.id.clone(),
            elements: computed.elements,
            threads: threads(),
            seconds: (all - mesh) / 1000.0,
            mesh_seconds: (mesh > 0.0).then_some(mesh / 1000.0),
            factors: made.factors,
            bytes: made.bytes,
            work: made.work,
        })
    }
}

/// What is known of a study before it is computed.
#[derive(Clone, Debug)]
pub(crate) struct Foretold {
    elements: usize,
    told: Option<Told>,
    in_rounds: bool,
    /// Its equations need more memory than they may have.
    too_large: bool,
    /// An element size, mm, whose equations would fit into the memory, when
    /// these do not.
    fits: Option<f64>,
}

/// The one solid of `study` and how it will be meshed.
pub(crate) fn single<'a>(
    a: &Analysis,
    study: &Study,
    source: &'a Source,
) -> Option<(&'a Shape, MeshSpec)> {
    let mesh = mesh_with_groups(a, a.mesh_of(study));
    let solid = source.solid(mesh.body)?;
    let spec = mesh_spec_of(a, study, &mesh, solid, source);
    Some((solid, spec))
}

/// The elements `study` will have, and whether a mesh has to be made for it.
fn elements(
    a: &Analysis,
    study: &Study,
    source: &Source,
    sources: &Sources,
) -> Option<(usize, bool)> {
    if is_structure(a) {
        let (mut all, mut meshes) = (0, false);
        for body in plan(a, study, source).ok()? {
            all += match sources.body_meshes.get(&body.stamp) {
                Some(there) => there.elements(),
                None => {
                    meshes = true;
                    body.elements()?
                }
            };
        }
        return Some((all, meshes));
    }
    let stamp = mesh_stamp(a, study, source);
    if let Some((_, there)) = sources.mesh.as_ref().filter(|m| m.0 == stamp) {
        return Some((there.elements(), false));
    }
    let (solid, spec) = single(a, study, source)?;
    Some((worked_out::elements(solid, &spec)?, true))
}

/// What computing `study` with `threads` will take after the runs in `past`;
/// `None` for a kind that has no mesh, or a mesh that cannot be estimated.
pub(crate) fn foretell(
    a: &Analysis,
    study: &Study,
    sources: &Sources,
    options: &Options,
    past: &History,
    threads: usize,
) -> Option<Foretold> {
    if !matches!(Engine::of(study), Engine::Mesh(_)) {
        return None;
    }
    let source = sources.source.as_ref()?;
    let (elements, meshes) = elements(a, study, source, sources)?;
    let in_rounds = is_in_rounds(study);
    let told = past.tell(&Ask {
        kind: &kind_of(a, study),
        part: &source.link.id,
        elements,
        threads,
        meshes,
        by_round: in_rounds,
    });
    let allowed = options.whole(&MEMORY).max(1) as f64 * GB;
    let bytes = told.and_then(|t| t.bytes).filter(|b| *b > allowed);
    let mesh = a.mesh_of(study);
    let size = source.solid(mesh.body).map(|s| size_of(mesh, s));
    // The elements grow with the size to the power -3, the numbers of the
    // factor with the elements to the power 4/3.
    let fits = bytes.zip(size).map(|(b, s)| s * (allowed / b).powf(0.25));
    Some(Foretold {
        elements,
        told,
        in_rounds,
        too_large: bytes.is_some(),
        fits,
    })
}

fn memory_text(bytes: f64) -> String {
    match bytes / GB {
        g if g < 0.95 => format!("{:.0} MB", (bytes / f64::from(1 << 20)).max(1.0)),
        g if g < 9.5 => format!("{g:.1} GB"),
        g => format!("{g:.0} GB"),
    }
}

impl Foretold {
    /// The most likely time of the whole study, s.
    pub(crate) fn seconds(&self) -> Option<f64> {
        let told = self.told.filter(|_| !self.in_rounds && !self.too_large);
        told.map(|t| t.seconds[1])
    }

    /// In words, the memory before the time: what does not fit has none.
    pub(crate) fn text(&self, options: &Options) -> String {
        let lang = options.language;
        let with = |key: &str, all: &[String]| {
            let text = tr(lang, key).to_owned();
            all.iter().fold(text, |t, a| t.replacen("{}", a, 1))
        };
        let mut out = vec![with("told_elements", &[rounded(self.elements)])];
        let Some(told) = self.told else {
            out.push(tr(lang, "told_first").to_owned());
            return out.join(" ");
        };
        if let Some(bytes) = told.bytes {
            let own = memory_text(bytes);
            out.push(match self.fits {
                None => with("told_memory", &[own]),
                Some(size) => {
                    let allowed = memory_text(options.whole(&MEMORY).max(1) as f64 * GB);
                    let size = options.reading_format().result(Quantity::Length, size);
                    with("told_too_large", &[own, allowed, size])
                }
            });
        }
        if !self.too_large {
            let [least, middle, most] = told.seconds.map(about);
            let key = match self.in_rounds {
                true => "told_round",
                false => "told_time",
            };
            out.push(with(key, &[middle, least, most, told.runs.to_string()]));
        }
        out.join(" ")
    }
}

/// What a mesh of `part` with about `elements` will take, in words.
pub(crate) fn mesh_text(past: &History, part: &str, elements: usize, lang: Lang) -> String {
    let Some(told) = past.tell_mesh(part, elements, threads()) else {
        return tr(lang, "told_mesh_none").to_owned();
    };
    let [least, middle, most] = told.seconds.map(about);
    let (key, parts) = match told.own {
        true => ("told_mesh_own", [middle, least, most]),
        false => ("told_mesh_other", [least, most, told.runs.to_string()]),
    };
    let text = tr(lang, key).to_owned();
    parts.iter().fold(text, |t, p| t.replacen("{}", p, 1))
}

/// What `known` of `all` chosen studies will take, in words.
pub(crate) fn together(known: &[Foretold], all: usize, options: &Options) -> Option<String> {
    if let ([one], 1) = (known, all) {
        return Some(one.text(options));
    }
    let times: Vec<f64> = known.iter().filter_map(Foretold::seconds).collect();
    let time = about(times.iter().sum());
    let count = times.len();
    if count == 0 {
        return None;
    }
    Some(match count == all {
        true => tr(options.language, "told_all").replacen("{}", &time, 1),
        false => tr(options.language, "told_some")
            .replacen("{}", &time, 1)
            .replacen("{}", &count.to_string(), 1)
            .replacen("{}", &all.to_string(), 1),
    })
}

pub const TEXTS: &[(&str, &str, &str)] = &[
    ("f_ana_told", "Will take", ""),
    ("told_elements", "About {} elements.", ""),
    (
        "told_first",
        "The time is told once a study of this kind was computed on this computer.",
        "",
    ),
    ("told_memory", "About {} for the equations.", ""),
    (
        "told_too_large",
        "The equations solved at once would need about {}, and {} are allowed: they are solved in steps where that can be done, else the study is refused. Elements of about {} would fit.",
        "",
    ),
    (
        "told_time",
        "About {} ({} to {}), after {} runs of this kind here.",
        "",
    ),
    (
        "told_round",
        "One round of the equations takes about {} ({} to {}), after {} runs of this kind here; a course often takes 10 to 20 steps of 3 to 5 rounds each.",
        "",
    ),
    (
        "told_all",
        "About {} for all of them together.",
        "",
    ),
    (
        "told_some",
        "About {} for {} of the {}; the others are not known yet.",
        "",
    ),
];

// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is said of a mesh (docs/design/analysis-options.md, "Mesh"): the
//! verdict, the measures and their histograms, the worst elements, what the
//! mesher could not do as asked, and why a mesh could not be made, with the
//! faces of the part by the names the tree knows them by.

use crate::analysis::{Analysis, Study};
use crate::analysis_case::restraints;
use crate::analysis_run::reason;
use crate::analysis_source::Source;
use crate::build::Shape;
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity as Q};
use glam::DVec3;
use kangal_analysis::{
    AnalysisError, Failure, Measure, MeasureReport, MeshError, Meshed, QualityLimits,
    QualityReport, Rating, Space, WorstElement,
};

/// The dashes of the longest bar of a histogram.
const LONGEST_BAR: f64 = 16.0;

/// Puts `parts` where the text of `key` has its places.
fn fill(lang: Lang, key: &str, parts: &[&str]) -> String {
    let text = tr(lang, key).to_owned();
    parts.iter().fold(text, |t, p| t.replacen("{}", p, 1))
}

/// A value of `measure` with its unit.
pub(crate) fn value(m: Measure, v: f64, f: &NumberFormat) -> String {
    match m {
        Measure::Volume => f.result(Q::Volume, v),
        m => format!("{}{}", f.result_number(Q::Real, v), m.unit()),
    }
}

fn place(p: DVec3, f: &NumberFormat) -> String {
    let unit = f.result_suffix(Q::Length);
    format!("{}{unit}", f.result_list(Q::Length, &p.to_array()))
}

/// The verdict in a word, and why; by whose limits when they are not the usual
/// ones.
pub(crate) fn verdict(lang: Lang, r: &QualityReport, limits: &QualityLimits) -> String {
    let rating = match r.verdict.rating {
        Rating::Good => "ana_mesh_good",
        Rating::WithCare => "ana_mesh_care",
        Rating::NotUsable => "ana_mesh_bad",
    };
    let text = format!("{}: {}", tr(lang, rating), r.verdict.reason);
    match *limits == QualityLimits::default() {
        true => text,
        false => format!("{text} ({})", tr(lang, "ana_mesh_own_limits")),
    }
}

/// How many elements are good, doubtful and bad.
pub(crate) fn counts(lang: Lang, r: &QualityReport) -> String {
    let (doubtful, bad) = (r.warnings.count - r.errors.count, r.errors.count);
    let good = r.elements - r.warnings.count;
    let parts = [good, doubtful, bad].map(|n| n.to_string());
    fill(
        lang,
        "ana_mesh_counts",
        &parts.each_ref().map(String::as_str),
    )
}

/// A line for each measure: its range, its mean and how many elements are
/// beyond a limit.
pub(crate) fn measures(lang: Lang, r: &QualityReport, f: &NumberFormat) -> Vec<String> {
    let line = |m: &MeasureReport| {
        let shown = |v| value(m.measure, v, f);
        let range = format!("{} ... {}", shown(m.min), shown(m.max));
        let parts = [m.measure.name(), &range, &shown(m.mean)];
        let mut text = fill(lang, "ana_mesh_measure", &parts);
        if m.warnings.count > 0 {
            text += &fill(lang, "ana_mesh_beyond", &[&m.warnings.count.to_string()]);
        }
        text
    };
    r.measures.iter().map(line).collect()
}

/// The histogram of a measure: a row for each step that has elements, or
/// lies between two that have, with a bar and the share of the elements.
pub(crate) fn histogram(m: &MeasureReport, f: &NumberFormat) -> Vec<String> {
    let h = &m.histogram;
    let last = h.counts.len() - 1;
    let shown = |v: f64| value(m.measure, v, f);
    let mut rows: Vec<(String, usize)> = (h.counts.iter().enumerate())
        .map(|(i, n)| {
            let range = format!("{} ... {}", shown(h.edges[i]), shown(h.edges[i + 1]));
            (range, *n)
        })
        .collect();
    rows.insert(0, (format!("< {}", shown(h.edges[0])), h.below));
    rows.push((format!("> {}", shown(h.edges[last + 1])), h.above));
    let used = |r: &(String, usize)| r.1 > 0;
    let from = rows.iter().position(used).unwrap_or(0);
    let to = rows.iter().rposition(used).unwrap_or(0);
    let total: usize = rows.iter().map(|r| r.1).sum();
    let most = rows.iter().map(|r| r.1).max().unwrap_or(0).max(1);
    let line = |(range, n): &(String, usize)| {
        let long = (LONGEST_BAR * *n as f64 / most as f64).ceil() as usize;
        let share = 100.0 * *n as f64 / total.max(1) as f64;
        let bar = "\u{2014}".repeat(long);
        format!("{range}: {n} ({share:.1} %) {bar}")
    };
    rows[from..=to].iter().map(line).collect()
}

pub(crate) fn worst(elements: &[WorstElement], f: &NumberFormat) -> Vec<String> {
    let line = |w: &WorstElement| {
        let shown = value(w.measure, w.value, f);
        let at = place(w.place.into(), f);
        format!("{} {shown} ({at})", w.measure.name())
    };
    elements.iter().map(line).collect()
}

/// What the mesher did differently from what was asked.
pub(crate) fn notes(lang: Lang, m: &Meshed, f: &NumberFormat) -> Vec<String> {
    let thin = m.unmet().iter().map(|u| {
        let key = match (u.sharp, u.thinnest.space) {
            (true, _) => "ana_mesh_sharp",
            (_, Space::Wall) => "ana_mesh_wall",
            (_, Space::Gap) => "ana_mesh_gap",
        };
        let parts = [
            f.result(Q::Length, u.thinnest.value),
            place(u.thinnest.at[0], f),
            u.expected.to_string(),
            u.wanted.to_string(),
        ];
        fill(lang, key, &parts.each_ref().map(String::as_str))
    });
    thin.chain(m.notes().iter().cloned()).collect()
}

/// The place where the mesh of a part failed.
pub(crate) fn failure(e: &AnalysisError) -> Option<&Failure> {
    match e {
        AnalysisError::Mesh(MeshError::At(f)) => Some(f),
        _ => None,
    }
}

/// The ways the restraints of `study` leave to `solid`; `None`: not known.
pub(crate) fn free_ways(lang: Lang, a: &Analysis, study: &Study, solid: &Shape) -> Option<String> {
    let held = restraints(a, study, solid).ok()?;
    let free = kangal_analysis::free_ways(&solid.solid, &held);
    let of = |key: &'static str, axes: &[bool]| -> Option<String> {
        let names = ["X", "Y", "Z"].iter().zip(axes);
        let names: Vec<&str> = names.filter(|(_, f)| **f).map(|(n, _)| *n).collect();
        (!names.is_empty()).then(|| tr(lang, key).replace("{}", &names.join(", ")))
    };
    let ways = [
        of("ana_way_along", &free[..3]),
        of("ana_way_about", &free[3..]),
    ];
    let ways: Vec<String> = ways.into_iter().flatten().collect();
    let text = tr(lang, "ana_why_free_ways");
    (!ways.is_empty()).then(|| text.replace("{}", &ways.join("; ")))
}

/// Why `solid` was not meshed or computed. Where the mesher names faces,
/// they are named as the tree does.
pub(crate) fn why(
    lang: Lang,
    e: &AnalysisError,
    solid: &Shape,
    source: &Source,
    f: &NumberFormat,
) -> String {
    if let AnalysisError::Mesh(MeshError::NotSwept(_)) = e {
        let name = |face: usize| {
            let face = solid.faces.get(face)?;
            Some(source.label(lang, solid.feature, face))
        };
        return named_faces(&reason(lang, e), name);
    }
    let Some(at) = failure(e) else {
        return reason(lang, e);
    };
    let mut names: Vec<String> = Vec::new();
    for face in failed_faces(solid, at) {
        let label = source.label(lang, solid.feature, &solid.faces[face]);
        if !names.contains(&label) {
            names.push(label);
        }
    }
    let point = place(at.point.into(), f);
    fill(
        lang,
        "ana_why_mesh_at",
        &[&names.join(", "), &point, &at.reason],
    )
}

/// `text` with the names of the faces it tells by number (`face 3`).
fn named_faces(text: &str, name: impl Fn(usize) -> Option<String>) -> String {
    let mut words: Vec<String> = Vec::new();
    for word in text.split(' ') {
        let number = word.trim_end_matches(|c: char| !c.is_ascii_digit());
        let after_face = words.last().is_some_and(|w| w == "face");
        let known = (number.parse().ok().filter(|_| after_face)).and_then(&name);
        match known {
            Some(name) => {
                words.pop();
                words.push(name + &word[number.len()..]);
            }
            None => words.push(word.to_owned()),
        }
    }
    words.join(" ")
}

/// The faces a failure names, or without one those at the edges it names.
pub(crate) fn failed_faces(solid: &Shape, at: &Failure) -> Vec<usize> {
    if !at.faces.is_empty() {
        return at.faces.clone();
    }
    let sides = at.edges.iter().flat_map(|e| solid.solid.edge_faces(*e));
    let mut faces: Vec<usize> = sides.collect();
    faces.sort_unstable();
    faces.dedup();
    faces
}

#[cfg(test)]
#[path = "analysis_mesh_words_tests.rs"]
mod tests;

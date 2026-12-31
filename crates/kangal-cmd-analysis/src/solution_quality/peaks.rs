// SPDX-License-Identifier: AGPL-3.0-or-later
//! The highest stresses of a study with stresses of solids, whatever its
//! kind: which of them are false, and the largest one away from these
//! (docs/design/solution-quality.md, "False peaks"). It is looked for when a
//! study is computed and kept with its numbers.

use crate::analysis::{
    self, Analysis, AwayValue, FalseBy, HighPlace, Item, ItemId, SolvedBody, StressPeaks, Study,
    Tried,
};
use crate::analysis_case::{faces, hold, narrow};
use crate::analysis_fields::Fields;
use crate::analysis_source::Source;
use crate::build::Shape;
use crate::i18n::{tr, Lang};
use crate::picture::Words;
use crate::table::{head, Cell, Table};
use crate::units::Quantity as Q;
use glam::DVec3;
use kangal_analysis::false_peaks::{largest_of, SkinOf};
use kangal_analysis::{Cause, Restraint};

/// So many places are looked at.
const COUNT: usize = 10;

/// What a case that adds others up is held by stands in these.
fn restraints<'a>(a: &'a Analysis, study: &'a Study) -> Vec<&'a Item<analysis::Restraint>> {
    let own = study.restraints.iter();
    // A checked document has no circle.
    let from = study.inputs.iter().filter_map(|i| a.study(i.from));
    let from = from.filter(|_| !study.needs_bodies());
    own.chain(from.flat_map(|s| restraints(a, s))).collect()
}

/// What of the restraints stands on `solid`.
fn holding(a: &Analysis, study: &Study, solid: &Shape) -> Vec<Restraint> {
    let of = |r: &Item<analysis::Restraint>| {
        let supports = a.with_groups(&r.supports, &r.groups);
        let (faces, narrow) = (faces(solid, &supports), narrow(solid, &supports));
        let stands = !faces.is_empty() || !narrow.is_empty();
        // A bearing of a rotor holds no face.
        let hold = stands.then(|| hold(&r.what, solid, &supports).ok())??;
        Some(Restraint {
            hold,
            faces,
            narrow,
        })
    };
    restraints(a, study).into_iter().filter_map(of).collect()
}

fn false_by(cause: Cause) -> Option<FalseBy> {
    match cause {
        Cause::InnerCorner { degrees } => Some(FalseBy::InnerCorner(degrees)),
        Cause::SupportBorder => Some(FalseBy::SupportBorder),
        // One body has one material.
        Cause::MaterialBorder => None,
    }
}

/// Looks through the stresses `fields` of `study`; `bodies` are those of its
/// solution. `None` for a kind without stresses of solids.
pub(crate) fn look(
    a: &Analysis,
    study: &Study,
    source: &Source,
    bodies: &[SolvedBody],
    fields: &Fields,
) -> Option<StressPeaks> {
    if !study.kind.has_peaks() {
        return None;
    }
    let skin = &*fields.skin;
    let (most, step) = largest_of(fields.steps.iter().map(|s| s.von_mises.as_slice()));
    if most.is_empty() || most.len() != skin.nodes.len() {
        return None;
    }
    let whole = [(None, [0, most.len()], [0, skin.triangles.len()])];
    let each = |b: &SolvedBody| (Some(b.body), b.nodes, b.skin);
    let all: Vec<(Option<ItemId>, [usize; 2], [usize; 2])> = match bodies {
        [] => whole.to_vec(),
        some => some.iter().map(each).collect(),
    };
    let mut out = StressPeaks::default();
    for (body, nodes, own) in all {
        let shown = match body {
            Some(b) => a.body(b).map(|b| b.shown()),
            None => a.mesh_of(study).body,
        };
        let solid = source.solid(shown);
        let first = nodes[0] as u32;
        let triangles = skin.triangles.get(own[0]..own[1])?.iter();
        let triangles: Vec<[u32; 3]> = triangles.map(|t| t.map(|n| n - first)).collect();
        let on = SkinOf {
            nodes: skin.nodes.get(nodes[0]..nodes[1])?,
            triangles: &triangles,
            parabolic: skin.parabolic,
            faces: skin.faces.get(own[0]..own[1]).unwrap_or_default(),
        };
        let values = &most[nodes[0]..nodes[1]];
        let held = solid.map_or_else(Vec::new, |s| holding(a, study, s));
        let lines = on.endless_lines(solid.map(|s| &s.solid), &held);
        let places = on.highest(values, &lines, COUNT).into_iter();
        out.highest.extend(places.map(|p| HighPlace {
            von_mises: values[p.node],
            at: on.nodes[p.node].to_array(),
            step: step[nodes[0] + p.node],
            body,
            false_by: p.cause.and_then(false_by),
            trial: None,
        }));
        out.away.extend(on.away(values, &lines).map(|v| AwayValue {
            body,
            von_mises: values[v.node],
            at: on.nodes[v.node].to_array(),
            left_out: v.left_out,
            settled: v.settled,
        }));
    }
    let highest = &mut out.highest;
    highest.sort_by(|a, b| b.von_mises.total_cmp(&a.von_mises));
    highest.truncate(COUNT);
    Some(out)
}

/// The peaks of the solution of `study`: those kept, else, in a file without
/// them, looked for now.
pub(crate) fn of(
    a: &Analysis,
    study: &Study,
    source: Option<&Source>,
    fields: &Fields,
) -> Option<StressPeaks> {
    let solution = study.solution.as_ref()?;
    let kept = solution.peaks.clone();
    kept.or_else(|| look(a, study, source?, &solution.bodies, fields))
}

/// Why the highest stress of all may have no limit.
pub(crate) fn cause_of_highest(peaks: Option<&StressPeaks>) -> Vec<Cause> {
    let first = peaks.and_then(|p| p.highest.first());
    let by = first.filter(|p| p.is_false()).and_then(|p| p.false_by);
    by.map(cause).into_iter().collect()
}

pub(crate) fn cause(by: FalseBy) -> Cause {
    match by {
        FalseBy::InnerCorner(degrees) => Cause::InnerCorner { degrees },
        FalseBy::SupportBorder => Cause::SupportBorder,
    }
}

fn fill(lang: Lang, key: &str, parts: &[&str]) -> String {
    let text = tr(lang, key).to_owned();
    parts.iter().fold(text, |t, p| t.replacen("{}", p, 1))
}

/// What finer meshes said of a place.
pub(crate) fn tried(found: Tried, words: &Words) -> String {
    let (lang, f) = (words.lang, words.format);
    match found {
        Tried::Settled { value, band } => {
            let [value, band] = [value, band].map(|v| f.result(Q::Pressure, v));
            fill(lang, "ana_peak_settled", &[&value, &band])
        }
        Tried::Changing => tr(lang, "ana_peak_changing").to_owned(),
        Tried::Endless => tr(lang, "ana_peak_endless").to_owned(),
        Tried::Unknown => tr(lang, "ana_peak_unknown").to_owned(),
    }
}

/// The highest places, the highest first.
pub(crate) fn table(a: &Analysis, peaks: &StressPeaks, words: &Words) -> Table {
    let (lang, f) = (words.lang, words.format);
    let several = peaks.highest.iter().any(|p| p.body.is_some());
    let mut heads = vec![head(tr(lang, "ana_rep_stress"), f, Q::Pressure)];
    if several {
        heads.push(tr(lang, "ana_col_body").to_owned());
    }
    heads.push(head(tr(lang, "ana_col_place"), f, Q::Length));
    heads.push(tr(lang, "ana_col_lies_at").to_owned());
    heads.push(tr(lang, "ana_col_finer_meshes").to_owned());
    let row = |p: &HighPlace| {
        let mut cells = vec![Cell::of(f, Q::Pressure, p.von_mises)];
        if several {
            let body = p.body.and_then(|b| a.body(b));
            cells.push(Cell::text(body.map_or("", |b| &b.name)));
        }
        cells.push(Cell::text(f.result_list(Q::Length, &p.at)));
        cells.push(Cell::text(p.false_by.map_or_else(
            || tr(lang, "ana_peak_plain").to_owned(),
            |by| super::trend::cause(lang, cause(by)),
        )));
        cells.push(Cell::text(p.trial.as_ref().map_or_else(
            || tr(lang, "ana_peak_not_tried").to_owned(),
            |t| tried(t.found, words),
        )));
        cells
    };
    Table {
        rows: peaks.highest.iter().map(row).collect(),
        heads,
    }
}

/// `310 MPa at (1, 2, 3) mm, 1.8 mm around false peaks left out`.
pub(crate) fn away_said(peaks: &StressPeaks, words: &Words) -> Option<String> {
    let (lang, f) = (words.lang, words.format);
    let v = peaks.away()?;
    let value = f.result(Q::Pressure, v.von_mises);
    let at = format!(
        "({}){}",
        f.result_list(Q::Length, &v.at),
        f.result_suffix(Q::Length)
    );
    if v.left_out <= 0.0 {
        return Some(fill(lang, "ana_away_all", &[&value, &at]));
    }
    let left_out = f.result(Q::Length, v.left_out);
    let mut text = fill(lang, "ana_away_said", &[&value, &at, &left_out]);
    if !v.settled {
        text += ". ";
        text += tr(lang, "ana_away_falls");
    }
    Some(text)
}

/// What the highest places say together.
pub(crate) fn said(peaks: &StressPeaks, words: &Words) -> Option<String> {
    let (lang, f) = (words.lang, words.format);
    let first = peaks.highest.first()?;
    let count = peaks.highest.len().to_string();
    let others = peaks.highest.iter().filter(|p| p.is_false()).count();
    if !first.is_false() {
        return Some(match others {
            0 => fill(lang, "ana_find_no_false", &[&count]),
            n => fill(lang, "ana_find_some_false", &[&n.to_string(), &count]),
        });
    }
    let value = f.result(Q::Pressure, first.von_mises);
    let by = match first.false_by {
        Some(by) => super::trend::cause(lang, cause(by)),
        None => tr(lang, "ana_peak_grows").to_owned(),
    };
    Some(fill(lang, "ana_find_false", &[&value, &by]))
}

/// The nodes and triangles of one body among those of the fields.
#[derive(Clone, Copy)]
pub(crate) struct Stretch {
    nodes: [usize; 2],
    skin: [usize; 2],
}

impl Stretch {
    pub(crate) fn whole(fields: &Fields) -> Stretch {
        Stretch {
            nodes: [0, fields.skin.nodes.len()],
            skin: [0, fields.skin.triangles.len()],
        }
    }

    /// Those of `body`; of everything when it is not one of several.
    pub(crate) fn of(
        fields: &Fields,
        bodies: &[SolvedBody],
        body: Option<ItemId>,
    ) -> Option<Stretch> {
        let Some(body) = body else {
            return Some(Stretch::whole(fields));
        };
        let own = bodies.iter().find(|b| b.body == body)?;
        Some(Stretch {
            nodes: own.nodes,
            skin: own.skin,
        })
    }

    /// The largest stress within `reach` of `at`, over all steps.
    pub(crate) fn largest_near(self, fields: &Fields, at: DVec3, reach: f64) -> Option<f64> {
        let (most, _) = largest_of(fields.steps.iter().map(|s| s.von_mises.as_slice()));
        let nodes = self.nodes[0]..self.nodes[1];
        let places = fields.skin.nodes.get(nodes.clone())?.iter();
        let near = places.zip(most.get(nodes)?);
        let near = near.filter(|(p, _)| p.distance(at) <= reach);
        near.map(|(_, v)| *v).reduce(f64::max)
    }

    /// The size of the elements on the skin at `at`, mm.
    pub(crate) fn size_at(self, fields: &Fields, at: DVec3) -> Option<f64> {
        let skin = &*fields.skin;
        let on = SkinOf {
            nodes: &skin.nodes,
            triangles: skin.triangles.get(self.skin[0]..self.skin[1])?,
            parabolic: skin.parabolic,
            faces: &[],
        };
        on.size_at(at)
    }
}

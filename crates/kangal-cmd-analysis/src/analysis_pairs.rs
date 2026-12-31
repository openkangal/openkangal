// SPDX-License-Identifier: AGPL-3.0-or-later
//! The connections of a study looked at on its meshes before it is computed
//! (docs/design/analysis-bodies.md, "Check Contacts"): what the engine finds, by
//! the connections of the document, and in words.

use crate::analysis::{Analysis, ItemId, Study};
use crate::analysis_body_meshes::plan;
use crate::analysis_source::Sources;
use crate::analysis_structure::case_of;
use crate::i18n::{tr, Lang};
use crate::progress;
use crate::units::{NumberFormat, Quantity};
use kangal_analysis::structure::{look_at_joints, JointLook, JointStart, StructureLook};
use kangal_analysis::{AnalysisError, Meshed};
use std::sync::Arc;

/// What was found, with the items of the document.
#[derive(Clone, Default)]
pub(crate) struct Pairs {
    pub look: StructureLook,
    /// Of every pair: the name of its connection.
    pub names: Vec<String>,
    /// The bodies no connection is on.
    pub alone: Vec<String>,
}

/// The meshes `study` is computed on; `None`: some are not made.
pub(crate) fn meshes(a: &Analysis, study: &Study, from: &Sources) -> Option<Vec<Arc<Meshed>>> {
    let plan = plan(a, study, from.source.as_ref()?).ok()?;
    let made = plan.iter().map(|p| from.body_meshes.get(&p.stamp).cloned());
    made.collect()
}

pub(crate) fn look(
    a: &Analysis,
    study: &Study,
    from: &Sources,
    meshes: &[Arc<Meshed>],
) -> Result<Pairs, AnalysisError> {
    let gone = AnalysisError::BadInput("the part");
    let source = from.source.as_ref().ok_or(gone)?;
    let plan = plan(a, study, source)?;
    let case = case_of(a, study, source, &plan)?;
    let on: Vec<&Meshed> = meshes.iter().map(|m| &**m).collect();
    let look = look_at_joints(&case.structure, &on, &progress::cancelled)?;
    let name = |id: ItemId| a.connection(id).map_or(String::new(), |c| c.name.clone());
    let body = |b: &usize| a.body(case.bodies[*b]).map(|b| b.name.clone());
    Ok(Pairs {
        names: (look.joints.iter())
            .map(|j| name(case.connections[j.joint]))
            .collect(),
        alone: look.alone.iter().filter_map(body).collect(),
        look,
    })
}

pub(crate) fn start(lang: Lang, start: JointStart) -> &'static str {
    let key = match start {
        JointStart::Tied => "ana_pair_tied",
        JointStart::Touching => "ana_pair_touching",
        JointStart::Apart => "ana_pair_apart",
        JointStart::Pressed => "ana_pair_pressed",
        JointStart::Fault => "ana_pair_fault",
    };
    tr(lang, key)
}

/// `0.00 .. 0.02 .. 0.10 mm`: least, mean, largest.
fn range(gap: [f64; 3], f: &NumberFormat) -> String {
    gap.map(|g| f.result(Quantity::Length, g)).join(" .. ")
}

/// A pair in full: the text key of each row and its value.
pub(crate) fn said(pair: &JointLook, lang: Lang, f: &NumberFormat) -> Vec<(&'static str, String)> {
    let mut out = vec![("f_ana_pair_start", start(lang, pair.start).to_owned())];
    if let Some(why) = &pair.fault {
        out.push(("f_ana_pair_fault", why.clone()));
        return out;
    }
    if pair.area <= 0.0 {
        return out;
    }
    let part = |s: f64| format!("{:.0} %", 100.0 * s);
    let [a, b] = pair.shares.map(part);
    let area = f.result(Quantity::Area, pair.area);
    out.push(("f_ana_pair_area", format!("{area} ({a}, {b})")));
    out.push(("f_ana_pair_gap", range(pair.gap, f)));
    if pair.start != JointStart::Tied {
        out.push(("f_ana_pair_drawn", range(pair.drawn, f)));
        out.push((
            "f_ana_pair_nodes",
            format!("{} / {}", pair.touching, pair.nodes),
        ));
        let sizes = pair.sizes.map(|s| f.result(Quantity::Length, s));
        out.push(("f_ana_pair_sizes", sizes.join(" / ")));
    }
    out
}

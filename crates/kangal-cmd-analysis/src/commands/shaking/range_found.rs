// SPDX-License-Identifier: AGPL-3.0-or-later
//! The button of a Harmonic Response study that takes its range from the
//! natural frequencies found (docs/design/response-cases.md, "Range from the
//! natural frequencies").

use crate::analysis::{Analysis, ItemId, Looked, Shaking, Study, StudyKind};
use crate::analysis_state::current_solution;
use crate::command::{Cx, Field, FieldValue};
use kangal_response::proposed_range;

pub(in crate::commands) const KEY: &str = "f_ana_sweep_found";

/// Always there and never grey: pressed without such a study it says what is
/// needed.
pub(super) fn row() -> Field {
    super::row(KEY, FieldValue::Button { enabled: true })
}

/// Puts the range into `kind`, which is computed on `mesh` when that is said.
pub(in crate::commands) fn propose(
    cx: &mut Cx,
    kind: &mut StudyKind,
    mesh: Option<ItemId>,
) -> Result<(), &'static str> {
    let StudyKind::Harmonic(sweep) = kind else {
        return Ok(());
    };
    let a = cx.doc.analysis().ok_or("err_ana_only")?;
    let (study, mut found) = natural(cx, a, mesh)?;
    // More of them than a response study can take do not stand for the part.
    found.truncate(Shaking::MOST_MODES as usize);
    // At rest there is no octave to run through, and what nothing holds, or
    // one support by itself, goes away without end there.
    let at_rest = sweep.rate == 0.0
        && matches!(sweep.looked, Looked::Even(_))
        && sweep.shaking.only.is_none()
        && !study.restraints.is_empty();
    let [from, to] = proposed_range(&found, at_rest).ok_or("err_ana_sweep_found_few")?;
    (sweep.from, sweep.to) = (from, to);
    // The range counts on all motions found, so as many are taken.
    sweep.shaking.modes = sweep.shaking.modes.max(found.len() as u32);
    let name = study.name.clone();
    cx.note = Some(("ana_note_sweep_found", name));
    Ok(())
}

/// The study whose natural motions count, and these, Hz. The last one when
/// there are several on this mesh; the status bar names it.
fn natural<'a>(
    cx: &Cx,
    a: &'a Analysis,
    mesh: Option<ItemId>,
) -> Result<(&'a Study, Vec<f64>), &'static str> {
    let of = |s: &'a Study| {
        let v = current_solution(a, s, &cx.analysis)?.as_frequency()?;
        Some((s, v.modes.iter().map(|m| m.frequency).collect()))
    };
    let all: Vec<(&Study, Vec<f64>)> = a.studies.iter().filter_map(of).collect();
    // While it is not said what the new one is computed on, motions of
    // different meshes could be those of another part.
    let unlike = all.iter().any(|(s, _)| s.mesh != all[0].0.mesh);
    if mesh.is_none() && unlike {
        return Err("err_ana_sweep_found_which");
    }
    let mut own = all
        .into_iter()
        .filter(|(s, _)| mesh.is_none_or(|m| s.mesh == m));
    own.next_back().ok_or("err_ana_sweep_found_none")
}

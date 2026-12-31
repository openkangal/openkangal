// SPDX-License-Identifier: AGPL-3.0-or-later
//! A Thin Part study in the place of one that has flat elements in a sheet, and a
//! Thin Part Blow study in the place of a drop or an impact of one.

use crate::analysis::{Blow, Filled, ItemId, Load, Study, StudyForm, StudyKind, THIN_BLOW};
use crate::command::Cx;

const THIN_PART: &str = "ana_case_thin_part";
/// mm/s².
const GRAVITY: f64 = 1e3 * Load::GRAVITY;

/// Makes it with the restraints and loads of the study `from`, one undo step,
/// and has Compute look at it.
pub(super) fn make(cx: &mut Cx, from: ItemId) -> Result<(), &'static str> {
    let kind = StudyKind::all_new().find(|k| k.command() == THIN_PART);
    put(cx, from, kind.ok_or("err_ana_only")?)
}

/// The same with the speed, the way, the friction and the time of a blow.
pub(super) fn make_blow(cx: &mut Cx, from: ItemId) -> Result<(), &'static str> {
    let study = cx.doc.analysis().and_then(|a| a.study(from));
    let kind = study.and_then(|s| as_blow(s.kind)).ok_or("err_ana_only")?;
    put(cx, from, kind)
}

fn put(cx: &mut Cx, from: ItemId, kind: StudyKind) -> Result<(), &'static str> {
    let mut next = cx.doc.analysis().ok_or("err_ana_only")?.clone();
    let own = next.study(from).map(|s| (s.mesh, s.material));
    let (mesh, material) = own.ok_or("err_ana_only")?;
    let id = next.add_study(kind, mesh, material);
    let left_out = next.copy_conditions(from, id);
    crate::commands::analysis_setup::write(cx, next);
    if !left_out.is_empty() {
        cx.note = Some(("ana_note_not_copied", left_out.join(", ")));
    }
    cx.analysis.current = Some(id);
    cx.analysis.compute = Some(id);
    Ok(())
}

/// Can a Thin Part Blow study follow the same blow?
pub(super) fn fits(study: &Study) -> bool {
    as_blow(study.kind).is_some()
}

/// The same blow on walls: everything flies straight against a flat wall that
/// stands across its way, and does not turn.
fn as_blow(kind: StudyKind) -> Option<StudyKind> {
    let (blow, speed) = match &kind {
        StudyKind::Drop(f) if f.floor.is_none() => (&f.blow, (2.0 * GRAVITY * f.height).sqrt()),
        StudyKind::Impact(h) if h.flies.is_none() && h.shields.is_empty() && h.thrown.is_none() => {
            (&h.blow, 1e3 * h.speed)
        }
        _ => return None,
    };
    (blow.turns == 0.0).then(|| StudyKind::Form(filled(blow, speed)))
}

/// `speed`: mm/s. A value the study does not take stays the usual one.
fn filled(blow: &Blow, speed: f64) -> Filled<StudyForm> {
    let [x, y, z] = blow.direction();
    let mut out = Filled::usual(&THIN_BLOW);
    for (id, v) in [
        ("speed", speed),
        ("way_x", x),
        ("way_y", y),
        ("way_z", z),
        ("friction", blow.friction),
        ("yields", f64::from(u8::from(blow.yields))),
        // From ms; 0 leaves the choice to the study.
        ("time", 1e-3 * blow.follow),
    ] {
        out = out.with(id, v).unwrap_or(out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Fall, Hit};

    #[test]
    fn a_drop_and_an_impact_keep_their_speed_and_way() {
        let filled = |kind: StudyKind| match as_blow(kind) {
            Some(StudyKind::Form(f)) => Some(f.settings),
            _ => None,
        };
        let fall = Fall {
            height: 500.0,
            ..Fall::USUAL
        };
        let s = filled(StudyKind::Drop(fall)).unwrap();
        // sqrt(2 g h), 3.132 m/s.
        assert!((s.get("speed") - 3131.6).abs() < 0.1, "{}", s.get("speed"));
        assert_eq!([s.get("way_x"), s.get("way_z")], [0.0, -1.0]);
        let mut hit = Hit::USUAL;
        hit.blow.follow = 2.0;
        let s = filled(StudyKind::Impact(hit)).unwrap();
        assert_eq!([s.get("speed"), s.get("time")], [5000.0, 0.002]);
        assert_eq!(s.chosen("hits"), "wall");
        hit.blow.turns = 100.0;
        assert!(filled(StudyKind::Impact(hit)).is_none());
    }
}

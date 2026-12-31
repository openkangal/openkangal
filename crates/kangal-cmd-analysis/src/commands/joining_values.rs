// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of Connection for welds, glue, joints of a mechanism, struts and
//! what the rules ask of a bolt (docs/design/analysis-bodies.md, "Welds and
//! connectors in the window").

use crate::analysis::{
    Behaviour, BoltValues, BreakValues, GlueValues, Motion, MotionValues, StrutValues, Tightened,
    WeldForm, WeldValues,
};
use crate::command::{Field, FieldValue};
use crate::units::Quantity;

const FORM: &str = "f_ana_weld_form";
const THROAT: &str = "f_ana_weld_throat";
const BUTT_THROAT: &str = "f_ana_weld_butt_throat";
const SPOT: &str = "f_ana_weld_spot";
const PITCH: &str = "f_ana_weld_pitch";
const INSET: &str = "f_ana_weld_inset";
const REPEATS: &str = "f_ana_weld_repeats";
const FINE: &str = "f_ana_weld_fine";
const RULES: &str = "f_ana_rules_note";

const THICKNESS: &str = "f_ana_glue_thickness";
const YOUNG: &str = "f_ana_glue_young";
const POISSON: &str = "f_ana_glue_poisson";
const STRENGTH: [&str; 2] = ["f_ana_glue_pull", "f_ana_glue_shear"];
const TOUGHNESS: [&str; 2] = ["f_ana_glue_tear", "f_ana_glue_shear_off"];
const MIX: &str = "f_ana_glue_mix";
const RUBS: &str = "f_ana_glue_friction";
const GLUE_NOTE: &str = "f_ana_glue_note";
/// The work to break a stiff glue, N/mm, when one is asked for.
const USUAL_TOUGHNESS: [f64; 2] = [0.3, 1.0];

const JOINT: &str = "f_ana_joint_kind";
const ROUND: &str = "f_ana_joint_round";
const AXIS: [&str; 3] = ["f_ana_joint_x", "f_ana_joint_y", "f_ana_joint_z"];
const MOVE: [&str; 6] = [
    "f_ana_joint_move_1",
    "f_ana_joint_move_2",
    "f_ana_joint_move_3",
    "f_ana_joint_turn_1",
    "f_ana_joint_turn_2",
    "f_ana_joint_turn_3",
];
const BY: [&str; 6] = [
    "f_ana_joint_move_1_by",
    "f_ana_joint_move_2_by",
    "f_ana_joint_move_3_by",
    "f_ana_joint_turn_1_by",
    "f_ana_joint_turn_2_by",
    "f_ana_joint_turn_3_by",
];
const STIFF: [&str; 6] = [
    "f_ana_joint_move_1_stiff",
    "f_ana_joint_move_2_stiff",
    "f_ana_joint_move_3_stiff",
    "f_ana_joint_turn_1_stiff",
    "f_ana_joint_turn_2_stiff",
    "f_ana_joint_turn_3_stiff",
];
/// Rows of [`MotionValues::KEYS`]: the bushing, and any other joint.
const BUSHING: usize = 4;
const OWN: usize = 5;

const STIFFNESS: &str = "f_ana_strut_stiffness";
const TENSION: &str = "f_ana_strut_tension";
const DAMPING: &str = "f_ana_strut_damping";

const TIGHTENED: &str = "f_ana_bolt_tightened";
const ENGAGED: &str = "f_ana_bolt_engaged";

const SEAM: &str = "f_ana_weld_seam";
const SEAM_NOTE: &str = "f_ana_weld_seam_note";
const BREAKS: &str = "f_ana_joint_breaks";
/// Of a bolt or a spot: along, across, bending, twisting, energy.
const LIMITS: [&str; 5] = [
    "f_ana_breaks_along",
    "f_ana_breaks_across",
    "f_ana_breaks_bending",
    "f_ana_breaks_twisting",
    "f_ana_breaks_energy",
];
/// Of a seam: the force on each mm, and the energy.
const SEAM_LIMITS: [&str; 2] = ["f_ana_breaks_seam", "f_ana_breaks_seam_energy"];

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

fn choice(options: &'static [&'static str], selected: usize) -> FieldValue {
    FieldValue::Choice { options, selected }
}

/// A size of which 0 says that the program finds it.
fn or_found(v: f64) -> Option<f64> {
    (v != 0.0).then_some(v)
}

/// The rows of `b`; none for a behaviour that Connection shows itself.
pub(super) fn rows(b: &Behaviour) -> Vec<Field> {
    match b {
        Behaviour::Weld(w) => weld_rows(w),
        Behaviour::Glued(g) => glue_rows(g),
        Behaviour::Joint(j) => joint_rows(j),
        Behaviour::Strut(s) => vec![
            row(STIFFNESS, FieldValue::Number(s.stiffness)),
            row(TENSION, FieldValue::Number(s.tension)),
            row(DAMPING, FieldValue::Number(s.damping)),
        ],
        Behaviour::Bolt(b) => {
            let mut out = vec![
                row(TIGHTENED, choice(Tightened::KEYS, b.tightened.index())),
                row(ENGAGED, FieldValue::Length(b.engaged.unwrap_or(0.0))),
            ];
            push_breaks(b.breaks, false, &mut out);
            out.push(row(RULES, FieldValue::Info("ana_rules_note")));
            out
        }
        _ => Vec::new(),
    }
}

fn push_breaks(breaks: Option<BreakValues>, seam: bool, out: &mut Vec<Field>) {
    out.push(row(BREAKS, FieldValue::Bool(breaks.is_some())));
    let Some(b) = breaks else { return };
    let mut number = |key, v| out.push(row(key, FieldValue::Number(v)));
    if seam {
        let both = SEAM_LIMITS.into_iter().zip([b.pull, b.energy]);
        both.for_each(|(key, v)| number(key, v));
    } else {
        let all = [b.pull, b.across, b.bending, b.twisting, b.energy];
        let all = LIMITS.into_iter().zip(all);
        all.for_each(|(key, v)| number(key, v));
    }
}

/// Takes a row of [`push_breaks`]; false: it is not one of them.
fn set_breaks(breaks: &mut Option<BreakValues>, key: &str, value: &FieldValue) -> bool {
    match (key, value, breaks) {
        (BREAKS, FieldValue::Bool(on), breaks) => {
            *breaks = on.then(|| breaks.unwrap_or_default());
        }
        (key, FieldValue::Number(v), Some(b)) => {
            let place = match key {
                _ if key == LIMITS[0] || key == SEAM_LIMITS[0] => &mut b.pull,
                _ if key == LIMITS[1] => &mut b.across,
                _ if key == LIMITS[2] => &mut b.bending,
                _ if key == LIMITS[3] => &mut b.twisting,
                _ if key == LIMITS[4] || key == SEAM_LIMITS[1] => &mut b.energy,
                _ => return false,
            };
            *place = *v;
        }
        _ => return false,
    }
    true
}

/// Why it cannot break so.
fn bad_breaks(breaks: Option<BreakValues>, seam: bool) -> Option<&'static str> {
    let b = breaks?;
    let all = [b.pull, b.across, b.bending, b.twisting, b.energy];
    match () {
        _ if all.iter().any(|v| *v < 0.0) => Some("err_ana_negative"),
        _ if !b.is_usable() || (seam && b.pull <= 0.0) => Some("err_ana_breaks_none"),
        _ => None,
    }
}

fn weld_rows(w: &WeldValues) -> Vec<Field> {
    let seam = FieldValue::Integer {
        value: i64::from(w.seam.unwrap_or(0)),
        min: 0,
        max: 99_999,
    };
    let mut out = vec![row(SEAM, seam)];
    if w.seam.is_some() {
        out.push(row(SEAM_NOTE, FieldValue::Info("ana_weld_seam_note")));
        out.push(row(FINE, FieldValue::Bool(w.fine)));
        out.push(row(REPEATS, FieldValue::Number(w.repeats.unwrap_or(0.0))));
        out.push(row(RULES, FieldValue::Info("ana_rules_note")));
        push_breaks(w.breaks, true, &mut out);
        return out;
    }
    out.push(row(FORM, choice(WeldForm::KEYS, w.form.index())));
    let mut size = |key, v| out.push(row(key, FieldValue::Length(v)));
    match w.form {
        WeldForm::Fillet { throat } => size(THROAT, throat),
        WeldForm::Butt { throat } => size(BUTT_THROAT, throat.unwrap_or(0.0)),
        WeldForm::Spots {
            diameter,
            pitch,
            inset,
        } => {
            size(SPOT, diameter.unwrap_or(0.0));
            size(PITCH, pitch);
            size(INSET, inset);
        }
    }
    if !matches!(w.form, WeldForm::Spots { .. }) {
        out.push(row(FINE, FieldValue::Bool(w.fine)));
        out.push(row(REPEATS, FieldValue::Number(w.repeats.unwrap_or(0.0))));
    }
    push_breaks(w.breaks, is_seam(w), &mut out);
    out.push(row(RULES, FieldValue::Info("ana_rules_note")));
    out
}

fn glue_rows(g: &GlueValues) -> Vec<Field> {
    let mut out = vec![
        row(THICKNESS, FieldValue::Length(g.thickness)),
        row(YOUNG, FieldValue::Number(g.young)),
        row(POISSON, FieldValue::Number(g.poisson)),
    ];
    let numbers = STRENGTH.iter().zip(g.strength);
    let tough = g.toughness.unwrap_or_default();
    let numbers = numbers.chain(TOUGHNESS.iter().zip(tough));
    out.extend(numbers.map(|(key, v)| row(key, FieldValue::Number(v))));
    // Without the works nothing gives way little by little.
    if g.toughness.is_some() {
        out.push(row(MIX, FieldValue::Number(g.mix.unwrap_or(0.0))));
    }
    out.push(row(RUBS, FieldValue::Number(g.friction)));
    out.push(row(GLUE_NOTE, FieldValue::Info("ana_glue_note")));
    out
}

fn joint_rows(j: &MotionValues) -> Vec<Field> {
    let kind = j.kind();
    let mut out = vec![
        row(JOINT, choice(MotionValues::KEYS, kind)),
        row(ROUND, FieldValue::Bool(j.axis.is_none())),
    ];
    if let Some(axis) = j.axis {
        let parts = AXIS.iter().zip(axis);
        out.extend(parts.map(|(key, v)| row(key, FieldValue::Number(v))));
    }
    for (k, motion) in j.motions.iter().enumerate() {
        let about = k >= 3;
        // A named joint shows what it leaves free, a bushing its numbers.
        let shown = match kind {
            OWN => true,
            BUSHING => false,
            _ => matches!(motion, Motion::Free | Motion::Driven(_)),
        };
        if shown {
            out.push(row(MOVE[k], choice(Motion::KEYS, motion.index())));
        }
        match motion {
            Motion::Driven(by) if about => out.push(row(BY[k], FieldValue::Angle(*by))),
            Motion::Driven(by) => out.push(row(BY[k], FieldValue::Length(*by))),
            Motion::Elastic(stiff) => out.push(row(STIFF[k], FieldValue::Number(*stiff))),
            Motion::Free | Motion::Held => {}
        }
    }
    out
}

/// Takes a row of [`rows`] into `b`; false: it is not one of them.
pub(super) fn set(b: &mut Behaviour, key: &str, value: &FieldValue) -> bool {
    match b {
        Behaviour::Weld(w) => set_weld(w, key, value),
        Behaviour::Glued(g) => set_glue(g, key, value),
        Behaviour::Joint(j) => set_joint(j, key, value),
        Behaviour::Strut(s) => set_strut(s, key, value),
        Behaviour::Bolt(b) => set_bolt(b, key, value),
        _ => false,
    }
}

fn is_seam(w: &WeldValues) -> bool {
    !matches!(w.form, WeldForm::Spots { .. })
}

fn set_weld(w: &mut WeldValues, key: &str, value: &FieldValue) -> bool {
    if set_breaks(&mut w.breaks, key, value) {
        return true;
    }
    match (key, value) {
        (SEAM, FieldValue::Integer { value, .. }) => {
            w.seam = u32::try_from(*value).ok().filter(|n| *n > 0);
            return true;
        }
        (FORM, FieldValue::Choice { selected, .. }) => {
            if *selected != w.form.index() {
                let before = is_seam(w);
                w.form = WeldForm::of_index(*selected);
                // The limits of spots are none of a seam.
                w.breaks = w.breaks.filter(|_| before == is_seam(w));
            }
            if matches!(w.form, WeldForm::Spots { .. }) {
                w.repeats = None;
            }
            return true;
        }
        (FINE, FieldValue::Bool(on)) => {
            w.fine = *on;
            return true;
        }
        (REPEATS, FieldValue::Number(v)) => {
            w.repeats = or_found(*v);
            return true;
        }
        _ => {}
    }
    let FieldValue::Length(v) = value else {
        return false;
    };
    match (key, &mut w.form) {
        (THROAT, WeldForm::Fillet { throat }) => *throat = *v,
        (BUTT_THROAT, WeldForm::Butt { throat }) => *throat = or_found(*v),
        (SPOT, WeldForm::Spots { diameter, .. }) => *diameter = or_found(*v),
        (PITCH, WeldForm::Spots { pitch, .. }) => *pitch = *v,
        (INSET, WeldForm::Spots { inset, .. }) => *inset = *v,
        _ => return false,
    }
    true
}

fn set_glue(g: &mut GlueValues, key: &str, value: &FieldValue) -> bool {
    match (key, value) {
        (THICKNESS, FieldValue::Length(v)) => g.thickness = *v,
        (YOUNG, FieldValue::Number(v)) => g.young = *v,
        (POISSON, FieldValue::Number(v)) => g.poisson = *v,
        (RUBS, FieldValue::Number(v)) => g.friction = *v,
        (MIX, FieldValue::Number(v)) => g.mix = or_found(*v),
        (key, FieldValue::Number(v)) => {
            if let Some(i) = STRENGTH.iter().position(|k| *k == key) {
                g.strength[i] = *v;
            } else if let Some(i) = TOUGHNESS.iter().position(|k| *k == key) {
                // One of them alone means nothing: 0 takes both away.
                g.toughness = or_found(*v).map(|v| {
                    let mut both = g.toughness.unwrap_or(USUAL_TOUGHNESS);
                    both[i] = v;
                    both
                });
            } else {
                return false;
            }
        }
        _ => return false,
    }
    true
}

fn set_joint(j: &mut MotionValues, key: &str, value: &FieldValue) -> bool {
    let place = |keys: &[&str]| keys.iter().position(|k| *k == key);
    match value {
        FieldValue::Choice { selected, .. } if key == JOINT => {
            if *selected != j.kind() {
                j.set_kind(*selected);
            }
        }
        FieldValue::Bool(on) if key == ROUND => {
            j.axis = (!on).then(|| j.axis.unwrap_or([0.0, 0.0, 1.0]));
        }
        FieldValue::Choice { selected, .. } => {
            let Some(k) = place(&MOVE) else { return false };
            if *selected != j.motions[k].index() {
                j.motions[k] = Motion::of_index(*selected);
            }
        }
        FieldValue::Number(v) => {
            if let (Some(i), Some(axis)) = (place(&AXIS), &mut j.axis) {
                axis[i] = *v;
            } else if let Some(k) = place(&STIFF) {
                j.motions[k] = Motion::Elastic(*v);
            } else {
                return false;
            }
        }
        FieldValue::Length(v) | FieldValue::Angle(v) => {
            let Some(k) = place(&BY) else { return false };
            j.motions[k] = Motion::Driven(*v);
        }
        _ => return false,
    }
    true
}

fn set_strut(s: &mut StrutValues, key: &str, value: &FieldValue) -> bool {
    match (key, value) {
        (STIFFNESS, FieldValue::Number(v)) => s.stiffness = *v,
        (TENSION, FieldValue::Number(v)) => s.tension = *v,
        (DAMPING, FieldValue::Number(v)) => s.damping = *v,
        _ => return false,
    }
    true
}

fn set_bolt(b: &mut BoltValues, key: &str, value: &FieldValue) -> bool {
    if set_breaks(&mut b.breaks, key, value) {
        return true;
    }
    match (key, value) {
        (TIGHTENED, FieldValue::Choice { selected, .. }) => {
            b.tightened = Tightened::of_index(*selected);
        }
        (ENGAGED, FieldValue::Length(v)) => b.engaged = or_found(*v),
        _ => return false,
    }
    true
}

/// Why the values cannot be used.
pub(super) fn bad(b: &Behaviour) -> Option<&'static str> {
    let above = |v: f64| v.is_finite() && v > 0.0;
    match b {
        Behaviour::Weld(w) => {
            let (sizes, inset) = match w.form {
                WeldForm::Fillet { throat } => ([throat, throat], 0.0),
                WeldForm::Butt { throat } => ([throat.unwrap_or(1.0); 2], 0.0),
                WeldForm::Spots {
                    diameter,
                    pitch,
                    inset,
                } => ([diameter.unwrap_or(1.0), pitch], inset),
            };
            match () {
                _ if !sizes.into_iter().all(above) => Some("err_ana_weld_size"),
                _ if inset < 0.0 || w.repeats.is_some_and(|r| !above(r)) => {
                    Some("err_ana_negative")
                }
                _ => bad_breaks(w.breaks, is_seam(w)),
            }
        }
        Behaviour::Glued(g) => {
            let sizes = [g.thickness, g.young, g.strength[0], g.strength[1]];
            match () {
                _ if !sizes.into_iter().all(above) => Some("err_ana_glue"),
                _ if !(0.0..0.5).contains(&g.poisson) => Some("err_ana_glue_poisson"),
                _ if g.friction < 0.0 => Some("err_ana_negative"),
                _ if g.mix.is_some_and(|m| !above(m)) => Some("err_ana_negative"),
                _ if !g.toughness.iter().flatten().all(|v| above(*v)) => Some("err_ana_negative"),
                _ => None,
            }
        }
        Behaviour::Joint(j) => {
            let elastic = |m: &Motion| matches!(m, Motion::Elastic(k) if *k < 0.0);
            // A spring of 0 holds nothing either.
            let free = |m: &Motion| matches!(m, Motion::Free) || *m == Motion::Elastic(0.0);
            match () {
                _ if j.axis.is_some_and(|a| a == [0.0; 3]) => Some("err_ana_joint_axis"),
                _ if j.motions.iter().any(elastic) => Some("err_ana_negative"),
                _ if j.motions.iter().all(free) => Some("err_ana_joint_free"),
                _ => None,
            }
        }
        Behaviour::Strut(s) => match () {
            _ if s.stiffness < 0.0 || s.damping < 0.0 => Some("err_ana_negative"),
            _ if s.stiffness == 0.0 && s.damping == 0.0 => Some("err_ana_strut_none"),
            _ => None,
        },
        Behaviour::Bolt(b) => match b.engaged {
            Some(e) if e < 0.0 => Some("err_ana_negative"),
            _ => bad_breaks(b.breaks, false),
        },
        _ => None,
    }
}

pub(super) fn quantity(key: &str) -> Option<Quantity> {
    match key {
        YOUNG => Some(Quantity::Pressure),
        TENSION => Some(Quantity::Force),
        _ if LIMITS[..2].contains(&key) => Some(Quantity::Force),
        _ if STRENGTH.contains(&key) => Some(Quantity::Pressure),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has(b: &Behaviour, key: &str) -> bool {
        rows(b).iter().any(|r| r.key == key)
    }

    /// Every row a behaviour shows can be set, to what it shows.
    #[test]
    fn every_row_is_taken_back() {
        let mut all: Vec<Behaviour> = (5..Behaviour::KEYS.len())
            .filter(|i| *i != 6)
            .map(Behaviour::of_index)
            .collect();
        for form in 1..3 {
            all.push(Behaviour::Weld(WeldValues {
                form: WeldForm::of_index(form),
                ..Default::default()
            }));
        }
        for kind in 1..MotionValues::KEYS.len() {
            let mut own = MotionValues {
                axis: Some([1.0, 0.0, 0.0]),
                ..Default::default()
            };
            own.set_kind(kind);
            own.motions[5] = Motion::Driven(0.1);
            all.push(Behaviour::Joint(own));
        }
        for b in all {
            let mut now = b;
            for r in rows(&b) {
                if !matches!(r.value, FieldValue::Info(_)) {
                    assert!(set(&mut now, r.key, &r.value), "{} of {b:?}", r.key);
                }
            }
            assert_eq!(now, b);
            assert_eq!(bad(&b), None, "{b:?}");
        }
    }

    #[test]
    fn a_weld_breaks_by_the_limits_of_its_form() {
        let mut weld = Behaviour::Weld(WeldValues::default());
        assert!(!has(&weld, SEAM_LIMITS[0]));
        assert!(set(&mut weld, BREAKS, &FieldValue::Bool(true)));
        assert!(has(&weld, SEAM_LIMITS[0]) && !has(&weld, LIMITS[0]));
        assert_eq!(bad(&weld), Some("err_ana_breaks_none"));
        assert!(set(&mut weld, SEAM_LIMITS[0], &FieldValue::Number(800.0)));
        assert_eq!(bad(&weld), None);
        // Spots have others, so what was typed goes.
        assert!(set(&mut weld, FORM, &choice(WeldForm::KEYS, 2)));
        assert!(!has(&weld, LIMITS[0]));
        assert!(set(&mut weld, BREAKS, &FieldValue::Bool(true)));
        assert!(set(&mut weld, LIMITS[1], &FieldValue::Number(9000.0)));
        assert_eq!(bad(&weld), None);
        for r in rows(&weld) {
            let own = matches!(r.value, FieldValue::Info(_)) || set(&mut weld, r.key, &r.value);
            assert!(own, "{}", r.key);
        }
    }

    #[test]
    fn a_hinge_shows_the_motion_it_leaves_free() {
        let mut hinge = Behaviour::Joint(MotionValues::default());
        assert!(has(&hinge, MOVE[3]) && !has(&hinge, MOVE[0]));
        let driven = choice(Motion::KEYS, 2);
        assert!(set(&mut hinge, MOVE[3], &driven));
        assert!(has(&hinge, BY[3]));
        let held = choice(Motion::KEYS, 1);
        assert!(set(&mut hinge, MOVE[3], &held));
        assert!(has(&hinge, MOVE[0]), "another joint shows all motions");
    }

    #[test]
    fn values_that_mean_nothing_are_refused() {
        let mut strut = Behaviour::Strut(StrutValues::default());
        assert!(set(&mut strut, STIFFNESS, &FieldValue::Number(0.0)));
        assert_eq!(bad(&strut), Some("err_ana_strut_none"));
        assert!(set(&mut strut, DAMPING, &FieldValue::Number(0.5)));
        assert_eq!(bad(&strut), None);
        let mut weld = Behaviour::Weld(WeldValues::default());
        assert!(set(&mut weld, THROAT, &FieldValue::Length(0.0)));
        assert_eq!(bad(&weld), Some("err_ana_weld_size"));
        let mut glue = Behaviour::Glued(GlueValues::default());
        assert!(set(&mut glue, TOUGHNESS[1], &FieldValue::Number(2.0)));
        let Behaviour::Glued(g) = glue else { panic!() };
        assert_eq!(g.toughness, Some([0.3, 2.0]));
        // How pull and shear go together is asked for only then.
        let asks = |g: &GlueValues| glue_rows(g).iter().any(|f| f.key == MIX);
        assert!(asks(&g) && !asks(&GlueValues::default()));
        let mut glue = Behaviour::Glued(g);
        assert!(set(&mut glue, MIX, &FieldValue::Number(1.75)));
        assert!(matches!(glue, Behaviour::Glued(g) if g.mix == Some(1.75)));
    }
}

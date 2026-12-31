// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a mechanism rests and how it swings about that place, in the tables
//! and words of the study (docs/design/motion.md, "Rest").

use super::setting::Asked;
use crate::analysis::{FormCell, FormValues, Weight};
use kangal_motion::{Along, How, Rest, SmallMotion};

/// More damping than this and it creeps back without swinging.
const CREEPS: f64 = 1.0;

fn none() -> FormCell {
    FormCell::from("-".to_owned())
}

/// The part that moves most in `motion`: by the way of its centre, or, when
/// all of them only turn, by its turn.
fn mover(asked: &Asked, motion: &SmallMotion) -> String {
    let size = |of: &dyn Fn(&kangal_motion::Speed) -> f64| -> Option<usize> {
        let all = motion.shape.iter().map(of).enumerate();
        let most = all.max_by(|a, b| a.1.total_cmp(&b.1))?;
        (most.1 > 0.0).then_some(most.0)
    };
    let own = size(&|v| v.along.length()).or_else(|| size(&|v| v.turning.length()));
    own.map_or_else(String::new, |i| asked.model.bodies[i].name.clone())
}

fn swing_row(asked: &Asked, (i, motion): (usize, &SmallMotion)) -> Vec<FormCell> {
    let (frequency, damping) = match motion.frequency() {
        _ if motion.falls() => (FormCell::from("falls away".to_owned()), none()),
        None => (FormCell::from("stays anywhere".to_owned()), none()),
        Some(_) if motion.damping >= CREEPS => (
            FormCell::from("creeps back".to_owned()),
            FormCell::from(100.0 * motion.damping),
        ),
        Some(f) => (FormCell::from(f), FormCell::from(100.0 * motion.damping)),
    };
    vec![
        FormCell::from((i + 1) as f64),
        frequency,
        damping,
        FormCell::from(mover(asked, motion)),
    ]
}

/// `out` with the place of rest and the small swings.
pub(super) fn add(asked: &Asked, rest: &Rest, mut out: FormValues) -> FormValues {
    let model = &asked.model;
    if rest.motions.is_empty() {
        let text = "The drives decide every motion: there is no place of rest to look for.";
        return out.say(Weight::Note, text);
    }
    let joints = model.joints.iter().zip(&rest.values);
    let row = |(joint, [angle, way]): (&kangal_motion::Joint, &[f64; 2])| {
        let cell = |along: Along, v: f64| match joint.has(along) {
            true => FormCell::from(v),
            false => none(),
        };
        vec![
            FormCell::from(joint.name.clone()),
            cell(Along::Turn, *angle),
            cell(Along::Slide, *way),
        ]
    };
    out = out.table("rest", joints.map(row).collect());
    let (weight, text) = match rest.without_energy {
        true => pushed_on(rest),
        false => {
            let shown = rest.motions.iter().take(asked.small).enumerate();
            out = out.table("swings", shown.map(|m| swing_row(asked, m)).collect());
            let slowest = rest.motions.iter().find_map(SmallMotion::frequency);
            if let Some(f) = slowest {
                out = out.number("slowest_swing", f);
            }
            held(rest)
        }
    };
    out = out.say(weight, text);
    let rubs = |f: &kangal_motion::Friction| f.coefficient > 0.0;
    let friction = model
        .joints
        .iter()
        .any(|j| j.friction.as_ref().is_some_and(rubs));
    let left: Vec<&str> = [
        (friction, "friction in the joints"),
        (!model.contacts.is_empty(), "contacts of parts"),
    ]
    .into_iter()
    .filter_map(|(is, name)| is.then_some(name))
    .collect();
    if !left.is_empty() {
        let text = format!(
            "The place of rest is that without {}: with them it can rest at many places around \
             it, and what lies on something is not held there.",
            left.join(" and ")
        );
        out = out.say(Weight::Warning, text);
    }
    if model
        .drives
        .iter()
        .any(|d| matches!(d.how, How::Follows(_)))
    {
        let text = "Drives were held where they start while the place of rest was looked for.";
        out = out.say(Weight::Note, text);
    }
    out
}

/// Does the place hold? By how fast the motions about it grow, for a force
/// that turns with its part can feed a swing that single stiffnesses hold.
fn pushed_on(rest: &Rest) -> (Weight, String) {
    const WHY: &str = "Some force turns with its part or pushes round and round, so no single \
                       swings can be told.";
    match rest.is_unstable() {
        true => (
            Weight::Warning,
            format!(
                "All is in balance where the motion starts, but the place is not stable: a touch \
                 grows to nearly three times its size every {:.3} s. {WHY}",
                1.0 / rest.grows
            ),
        ),
        false => (
            Weight::Note,
            format!(
                "The motion starts where all is in balance, and a small touch does not grow \
                 there. {WHY}"
            ),
        ),
    }
}

/// Does the place hold, by the stiffness along each small motion?
fn held(rest: &Rest) -> (Weight, String) {
    let falls = rest.motions.iter().filter(|m| m.falls()).count();
    let stays = rest.motions.iter().filter(|m| m.square == 0.0).count();
    match (falls, stays) {
        (0, 0) => (
            Weight::Good,
            "The motion starts where all is in balance; pushed a little it comes back there."
                .to_owned(),
        ),
        (0, n) => (
            Weight::Note,
            format!(
                "The motion starts where all is in balance; {n} of its motions have nothing that \
                 brings them back: it stays where it is put."
            ),
        ),
        (n, _) => (
            Weight::Warning,
            format!(
                "All is in balance where the motion starts, but the place is not stable: {n} of \
                 its motions fall away at the slightest touch. Start it from somewhere beside to \
                 find where it comes to rest."
            ),
        ),
    }
}

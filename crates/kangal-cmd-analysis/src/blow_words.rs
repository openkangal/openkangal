// SPDX-License-Identifier: AGPL-3.0-or-later
//! What Results and the report say about how good a drop or an impact is
//! (docs/design/impact.md, "Quality"), how a shield came out of it, and
//! what the body lacks that let go what flew (docs/design/impact-cases.md).

use crate::analysis::{BlowQuality, LeftUnbalance, Shielding};
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity as Q};

/// The energy that is off: always the amount, and the part of what was given,
/// and when.
pub(crate) fn energy_off(q: &BlowQuality, f: &NumberFormat, lang: Lang) -> String {
    let fill = |key, values: &[String]| {
        let text = tr(lang, key).to_owned();
        (values.iter()).fold(text, |text, v| text.replacen("{}", v, 1))
    };
    let time = f.result_number(Q::Real, q.at);
    match (q.off, q.share) {
        (None, _) => fill("ana_blow_no_bound", &[time]),
        (Some(off), None) => fill("ana_blow_none_given", &[f.result(Q::Energy, off), time]),
        (Some(off), Some(share)) => {
            let percent = f.result_number(Q::Real, 100.0 * share);
            fill("ana_blow_off", &[f.result(Q::Energy, off), percent, time])
        }
    }
}

/// The rows of the shields together, the verdict first.
pub(crate) const SHIELD: [&str; 5] = [
    "f_ana_shield_verdict",
    "f_ana_shield_hole",
    "f_ana_shield_taken",
    "f_ana_shield_strain",
    "f_ana_shield_left",
];

/// The rows of what is left of the balance.
pub(crate) const LEFT: [&str; 3] = [
    "f_ana_left_mass",
    "f_ana_left_unbalance",
    "f_ana_left_force",
];

/// The text of row `key` of the shields.
pub(crate) fn shield_text(
    key: &str,
    s: &Shielding,
    f: &NumberFormat,
    lang: Lang,
) -> Option<String> {
    let verdict = tr(lang, s.verdict().key());
    Some(match key {
        "f_ana_shield_verdict" => match s.over {
            true => verdict.to_owned(),
            false => tr(lang, "ana_shield_so_far").replacen("{}", verdict, 1),
        },
        "f_ana_shield_hole" => match s.hole() {
            Some(hole) => {
                let across = f.result(Q::Length, hole.width);
                let area = f.result(Q::Area, hole.area);
                (tr(lang, "ana_shield_hole_of").replacen("{}", &across, 1)).replacen("{}", &area, 1)
            }
            None => tr(lang, "ana_shield_closed").to_owned(),
        },
        "f_ana_shield_taken" => f.result(Q::Energy, s.taken()),
        "f_ana_shield_strain" => format!("{} %", f.result_number(Q::Real, 100.0 * s.strain())),
        "f_ana_shield_left" => format!("{} m/s", f.result_number(Q::Real, s.left)),
        _ => return None,
    })
}

/// The text of row `key` of what is left of the balance.
pub(crate) fn left_text(key: &str, l: &LeftUnbalance, f: &NumberFormat) -> Option<String> {
    Some(match key {
        "f_ana_left_mass" => {
            let offset = f.result(Q::Length, l.offset);
            format!("{}, {offset}", f.result(Q::Mass, l.mass))
        }
        "f_ana_left_unbalance" => format!("{} g·mm", f.result_number(Q::Real, l.amount())),
        "f_ana_left_force" => {
            let turns = f.result(Q::AngularVelocity, l.turns.abs());
            format!("{} ({turns})", f.result(Q::Force, l.force()))
        }
        _ => return None,
    })
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is said of a laminate: its thickness and mass, and where it breaks the
//! usual rules.

use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity as Q};
use kangal_composite::rules::{Finding, Rules};
use kangal_composite::{Laminate, PlyMaterial, Stack};

/// `text` with its marks `{}` filled in turn.
fn filled(text: &str, values: &[String]) -> String {
    values
        .iter()
        .fold(text.to_owned(), |t, v| t.replacen("{}", v, 1))
}

fn percent(share: f64) -> String {
    format!("{:.0}", 100.0 * share)
}

/// Layers are counted from 1, from the surface up.
fn finding(f: &Finding, lang: Lang) -> String {
    let say = |key, values: &[String]| filled(tr(lang, key), values);
    match f {
        Finding::NotSymmetric { pairs } => {
            let [low, high] = pairs.first().copied().unwrap_or([0, 0]);
            let pair = [(low + 1).to_string(), (high + 1).to_string()];
            say("cmp_rule_symmetric", &pair)
        }
        Finding::NotBalanced { angle, .. } => say("cmp_rule_balanced", &[angle.to_string()]),
        Finding::ShareTooSmall {
            angle,
            share,
            least,
        } => say(
            "cmp_rule_least",
            &[percent(*share), angle.to_string(), percent(*least)],
        ),
        Finding::ShareTooLarge {
            angle,
            share,
            largest,
        } => say(
            "cmp_rule_largest",
            &[percent(*share), angle.to_string(), percent(*largest)],
        ),
        Finding::TooManyTogether { first, count, most } => say(
            "cmp_rule_together",
            &[count.to_string(), (first + 1).to_string(), most.to_string()],
        ),
        Finding::OuterNot45 { layer } => say("cmp_rule_outer", &[(layer + 1).to_string()]),
        Finding::Neighbours { lower, angle, .. } => say(
            "cmp_rule_neighbours",
            &[(lower + 1).to_string(), format!("{angle:.0}")],
        ),
    }
}

/// Thickness and mass per area; empty without layers.
pub fn size(laminate: &Laminate, f: &NumberFormat, lang: Lang) -> String {
    let values = [
        laminate.layers().len().to_string(),
        f.result(Q::Length, laminate.thickness()),
        // g/m² of kg/mm².
        format!("{:.0}", laminate.mass_per_area() * 1e9),
    ];
    filled(tr(lang, "cmp_size"), &values)
}

/// The rules the laminate breaks, parted by semicolons.
pub fn rules(laminate: &Laminate, lang: Lang) -> String {
    let found = Rules::default().check(laminate).unwrap_or_default();
    if found.is_empty() {
        return tr(lang, "cmp_rules_kept").to_owned();
    }
    let words: Vec<String> = found.iter().map(|f| finding(f, lang)).collect();
    words.join("; ")
}

/// [`size`] and [`rules`] of a stack, or why there is no laminate.
pub fn both(stack: &Stack, materials: &[PlyMaterial], f: &NumberFormat, lang: Lang) -> [String; 2] {
    match Laminate::new(stack, materials) {
        Ok(l) => [size(&l, f, lang), rules(&l, lang)],
        Err(e) => [e.to_string(), String::new()],
    }
}

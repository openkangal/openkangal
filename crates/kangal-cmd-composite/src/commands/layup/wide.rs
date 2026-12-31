// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is told of the fields kept free and of the plies divided for the roll.

use crate::i18n::{tr, Lang};
use crate::layup::{Against, Laid};
use crate::units::{NumberFormat, Quantity as Q};

fn filled(text: &str, values: &[String]) -> String {
    let start = text.to_owned();
    values.iter().fold(start, |t, v| t.replacen("{}", v, 1))
}

/// The plies that end in a field that is to be free of ends.
pub fn in_fields(laid: &Laid, f: &NumberFormat, lang: Lang) -> String {
    if laid.in_field.is_empty() {
        return tr(lang, "cmp_fields_free").to_owned();
    }
    let one = |(ply, field, long): &(usize, usize, f64)| {
        let values = [
            laid.names[*ply].clone(),
            (field + 1).to_string(),
            f.result(Q::Length, *long),
        ];
        filled(tr(lang, "cmp_ends_in_field"), &values)
    };
    let each: Vec<String> = laid.in_field.iter().map(one).collect();
    each.join("; ")
}

/// The seams of each ply that is wider than its roll.
pub fn seams(laid: &Laid, wanted: f64, f: &NumberFormat, lang: Lang) -> String {
    let known = |m: &usize| {
        laid.materials
            .get(*m)
            .is_some_and(|m| !m.widths().is_empty())
    };
    let mut used = laid.plies.iter().map(|p| p.layer.material);
    if !used.any(|m| known(&m)) {
        return tr(lang, "cmp_seams_no_width").to_owned();
    }
    if laid.seamed.is_empty() {
        return tr(lang, "cmp_seams_none").to_owned();
    }
    let one = |s: &crate::layup::Seamed| {
        let name = laid.names[s.ply].clone();
        match s.made {
            Ok((count, apart)) if apart < wanted - 1e-9 => {
                let values = [name, count.to_string(), f.result(Q::Length, apart)];
                filled(tr(lang, "cmp_seams_nearer"), &values)
            }
            Ok((count, _)) => filled(tr(lang, "cmp_seams"), &[name, count.to_string()]),
            Err(why) => {
                let key = match why {
                    Against::Fields => "cmp_seams_fields",
                    Against::Others => "cmp_seams_others",
                    Against::Width => "cmp_seams_width",
                };
                filled(tr(lang, key), &[name])
            }
        }
    };
    let each: Vec<String> = laid.seamed.iter().map(one).collect();
    each.join("; ")
}

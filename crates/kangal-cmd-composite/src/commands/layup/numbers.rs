// SPDX-License-Identifier: AGPL-3.0-or-later
//! A laminate from the number of layers in each direction, written like
//! `0: 10, 45: 4, -45: 4, 90: 2`.

use crate::body::{Detail, Failure};
use crate::i18n::{tr, Lang};
use kangal_composite::order::Count;
use kangal_composite::rules::Rules;
use kangal_composite::search::{ordered, NoOrder, Rule};
use kangal_composite::stack::{direction, same_direction};
use kangal_composite::{PlyMaterial, Stack};

/// More layers than this are a typing error.
const MOST: usize = 400;

pub fn written(stack: &Stack) -> String {
    let mut found: Vec<(f64, usize)> = Vec::new();
    for l in &stack.layers {
        match found.iter_mut().find(|f| same_direction(f.0, l.angle)) {
            Some(known) => known.1 += 1,
            None => found.push((direction(l.angle), 1)),
        }
    }
    let each: Vec<String> = found.iter().map(|(a, n)| format!("{a}: {n}")).collect();
    each.join(", ")
}

pub fn read(text: &str, material: usize) -> Result<Vec<Count>, &'static str> {
    const WRONG: &str = "err_layup_numbers";
    let mut out: Vec<Count> = Vec::new();
    for part in text.split([',', ';']).filter(|p| !p.trim().is_empty()) {
        let (angle, layers) = part.split_once(':').ok_or(WRONG)?;
        let angle = angle.trim().trim_end_matches('°').parse::<f64>();
        let angle = angle.ok().filter(|a| a.is_finite()).ok_or(WRONG)?;
        let layers = layers.trim().parse::<usize>().map_err(|_| WRONG)?;
        if out.iter().any(|c| same_direction(c.angle, angle)) {
            return Err(WRONG);
        }
        if layers > 0 {
            out.push(Count {
                material,
                angle,
                layers,
            });
        }
    }
    let all: usize = out.iter().map(|c| c.layers.min(MOST + 1)).sum();
    match (1..=MOST).contains(&all) {
        true => Ok(out),
        false => Err(WRONG),
    }
}

/// The layers in an order that keeps the rules, or what stands against it.
pub fn order(counts: &[Count], materials: &[PlyMaterial], lang: Lang) -> Result<Stack, Failure> {
    let said = |detail: String| Failure {
        key: "err_layup_no_order",
        detail: Some(Detail::raw(detail)),
    };
    let rules = Rules::default();
    let found = ordered(counts, materials, &rules).map_err(|e| said(e.to_string()))?;
    found.map_err(|why| {
        said(match why {
            NoOrder::Odd(at) => {
                let at: Vec<String> = at.iter().map(|a| format!("{a}°")).collect();
                tr(lang, "cmp_order_odd").replacen("{}", &at.join(", "), 1)
            }
            NoOrder::TooMany => tr(lang, "cmp_order_too_many").to_owned(),
            NoOrder::Rules(blamed) if blamed.is_empty() => tr(lang, "cmp_order_several").to_owned(),
            NoOrder::Rules(blamed) => {
                let word = |r: &Rule| {
                    tr(
                        lang,
                        match r {
                            Rule::Symmetric => "cmp_order_symmetric",
                            Rule::Together => "cmp_order_together",
                            Rule::Outer45 => "cmp_order_outer",
                            Rule::Neighbours => "cmp_order_neighbours",
                        },
                    )
                };
                let words: Vec<&str> = blamed.iter().map(word).collect();
                tr(lang, "cmp_order_rules").replacen("{}", &words.join("; "), 1)
            }
        })
    })
}

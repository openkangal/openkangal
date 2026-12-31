// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the windows say of a finding, a change, a time and a price.

use super::judge::{Facts, Found, Judged};
use super::proposal::Proposal;
use crate::command::RowSign;
use crate::i18n::{tr, Lang};
use crate::price::{Sum, Unknown};
use crate::units::{NumberFormat, Quantity as Q};
use glam::DVec3;
use kangal_make::cost::{Estimate, Priced};
use kangal_make::sheet::Basis;
use kangal_make::{Change, Finding, Limit, Rule, Shop, Unit, Weight};

/// `text` with its marks `{}` filled in turn.
pub fn filled(text: &str, values: &[String]) -> String {
    values
        .iter()
        .fold(text.to_owned(), |t, v| t.replacen("{}", v, 1))
}

pub fn rule(rule: Rule, lang: Lang) -> String {
    tr(lang, &format!("mr_{}", rule.key())).to_owned()
}

/// Why it matters, and what helps.
pub fn why(rule: Rule, lang: Lang) -> String {
    tr(lang, &format!("mw_{}", rule.key())).to_owned()
}

/// Rules that ask whether something is there, not how large it is.
fn is_yes_or_no(rule: Rule) -> bool {
    matches!(rule, Rule::NoRelief | Rule::FlatOverlap | Rule::NotInFlat)
}

/// Rules that allow none at all.
fn has_no_limit(rule: Rule) -> bool {
    let none = [
        Rule::Unreached,
        Rule::NotHeld,
        Rule::ClosedVoid,
        Rule::Trapped,
        Rule::Undercut,
    ];
    is_yes_or_no(rule) || none.contains(&rule)
}

fn number(unit: Unit, v: f64, f: &NumberFormat) -> String {
    match unit {
        Unit::Length => f.result(Q::Length, v),
        Unit::Angle => f.result(Q::Angle, v),
        Unit::Volume => f.result(Q::Volume, v),
        Unit::Ratio => format!("{v:.1} ×"),
        Unit::Percent => format!("{v:.0} %"),
        Unit::Count => format!("{v:.0}"),
        _ => f.result(Q::Real, v),
    }
}

/// The measured value and its limit.
pub fn measured(finding: &Finding, f: &NumberFormat) -> [String; 2] {
    let of = |none: bool, v| match none {
        true => "-".to_owned(),
        false => number(finding.unit, v, f),
    };
    [
        of(is_yes_or_no(finding.rule), finding.value),
        of(has_no_limit(finding.rule), finding.limit),
    ]
}

pub fn sign(weight: Weight) -> Option<RowSign> {
    match weight {
        Weight::Cannot => Some(RowSign::Bad),
        Weight::Costly => Some(RowSign::Warning),
        Weight::Note => None,
    }
}

/// A direction: an axis by its name, else its parts.
pub fn direction(d: DVec3) -> String {
    let axes = [("X", d.x), ("Y", d.y), ("Z", d.z)];
    for (name, along) in axes {
        if along.abs() > 0.99999 {
            return format!("{}{name}", if along > 0.0 { "+" } else { "-" });
        }
    }
    format!("({:.3}, {:.3}, {:.3})", d.x, d.y, d.z)
}

/// The change a finding asks for, in words; empty when none is known.
pub fn change(found: &Found, f: &NumberFormat, lang: Lang) -> String {
    let length = |v: f64| f.result(Q::Length, v);
    let say = |key: &str, values: &[String]| filled(tr(lang, key), values);
    if let Some(p) = &found.change {
        return match p {
            Proposal::Fillet { edges, radius } => {
                say("mc_fillet", &[edges.len().to_string(), length(*radius)])
            }
            Proposal::Rounds { radius, .. } => say("mc_rounds", &[length(*radius)]),
            Proposal::Thicken { by, .. } if *by < 0.0 => say("mc_thinner", &[length(-by)]),
            Proposal::Thicken { by, .. } => say("mc_thicker", &[length(*by)]),
            Proposal::Draft { faces, angle, .. } => say(
                "mc_draft",
                &[faces.len().to_string(), f.result(Q::Angle, *angle)],
            ),
            Proposal::Holes { diameter, .. } => say("mc_hole", &[length(*diameter)]),
            Proposal::Bend { radius } => say("mc_bend", &[length(*radius)]),
            Proposal::Turn { up } => say("mc_turn", &[direction(*up)]),
        };
    }
    // Known, but made by hand: the round or hole is part of a sketch.
    match &found.finding.change {
        Some(Change::Radius { radius, .. }) => say("mc_rounds_by_hand", &[length(*radius)]),
        Some(Change::Diameter { diameter, .. }) => say("mc_hole_by_hand", &[length(*diameter)]),
        _ => tr(lang, "mc_none").to_owned(),
    }
}

/// Minutes, or hours when there are many.
pub fn time(minutes: f64) -> String {
    match minutes {
        m if m >= 120.0 => format!("{:.1} h", m / 60.0),
        m if m >= 10.0 => format!("{m:.0} min"),
        m => format!("{m:.1} min"),
    }
}

pub fn money(v: f64) -> String {
    match v {
        v if v >= 100.0 => format!("{v:.0}"),
        v => format!("{v:.2}"),
    }
}

/// `12.35 EUR`; what is known of a sum that lacks a price, as its least.
pub fn amount(sum: &Sum, currency: &str, lang: Lang) -> String {
    let known = format!("{} {currency}", money(sum.known));
    let known = known.trim_end().to_owned();
    match sum.whole() {
        Some(_) => known,
        None if sum.known > 0.0 => filled(tr(lang, "make_at_least"), &[known]),
        None => tr(lang, "make_not_known").to_owned(),
    }
}

/// The text key of what is missing: the price itself, or why it says nothing
/// here.
pub fn lack(limit: Limit, why: &Unknown) -> String {
    match why {
        Unknown::NotGiven => format!("mk_{}", limit.about().key),
        Unknown::Rate(_) => "make_lacks_rate".to_owned(),
        Unknown::Fit => "make_lacks_fit".to_owned(),
        Unknown::Per => "make_lacks_per".to_owned(),
    }
}

/// What is missing for a cost, in words; empty when nothing is.
pub fn missing(priced: &Priced, lang: Lang) -> String {
    let one = |(limit, why): &(Limit, Unknown)| {
        let name = super::values::name(*limit, lang);
        match why {
            Unknown::NotGiven => name,
            Unknown::Rate(money) => format!("{name}: {} {money}", tr(lang, "make_lacks_rate")),
            why => format!("{name}: {}", tr(lang, &lack(*limit, why))),
        }
    };
    let all: Vec<String> = priced.missing.iter().map(one).collect();
    match all.is_empty() {
        true => String::new(),
        false => filled(tr(lang, "make_missing"), &[all.join("; ")]),
    }
}

/// From when the prices are that `e` asks for.
fn dates(e: &Estimate, shop: &Shop, lang: Lang) -> String {
    let all = e.lines.iter().flat_map(|l| l.charge.prices());
    let known = all.map(|l| shop.price(l)).filter(|p| p.amount.is_some());
    let mut dates: Vec<String> = known.map(|p| p.date).collect();
    dates.sort();
    dates.dedup();
    let without = dates.first().is_some_and(String::is_empty);
    dates.retain(|d| !d.is_empty());
    let mut out = match (dates.first(), dates.last()) {
        (Some(a), Some(b)) if a != b => filled(tr(lang, "make_dates"), &[a.clone(), b.clone()]),
        (Some(a), _) => filled(tr(lang, "make_date"), std::slice::from_ref(a)),
        _ => String::new(),
    };
    if without {
        out = format!("{out}\n{}", tr(lang, "make_no_date"));
    }
    out.trim().to_owned()
}

/// Time and cost of a piece, roughly, what is missing for it, and from when
/// its prices are.
pub fn price(e: &Estimate, shop: &Shop, lang: Lang) -> String {
    let priced = e.priced(shop);
    let values = [
        time(e.minutes()),
        amount(&priced.total(), &shop.currency, lang),
        format!("{:.0}", e.pieces),
    ];
    let said = filled(tr(lang, "make_price"), &values);
    let left = match e.without.is_empty() {
        true => String::new(),
        false => filled(tr(lang, "make_without"), &[e.without.join(", ")]),
    };
    let all = [said, left, missing(&priced, lang), dates(e, shop, lang)];
    let all: Vec<String> = all.into_iter().filter(|t| !t.is_empty()).collect();
    all.join("\n")
}

pub fn facts(judged: &Judged, f: &NumberFormat, lang: Lang) -> String {
    let length = |v: f64| f.result(Q::Length, v);
    let say = |key: &str, values: &[String]| filled(tr(lang, key), values);
    match &judged.facts {
        Facts::Machined {
            setups,
            turned,
            holes,
            least,
            ..
        } => {
            let key = match turned {
                true => "make_facts_turned",
                false => "make_facts_milled",
            };
            let said = say(key, &[setups.to_string(), holes.to_string()]);
            match least {
                None => said,
                Some(n) if n < setups => {
                    format!("{said}\n{}", say("make_hold_least", &[n.to_string()]))
                }
                Some(_) => format!("{said}\n{}", tr(lang, "make_hold_fewest")),
            }
        }
        Facts::Printed {
            height,
            support,
            bed,
        } => say(
            "make_facts_printed",
            &[
                length(*height),
                f.result(Q::Area, *bed),
                f.result(Q::Volume, *support),
            ],
        ),
        Facts::Sawn {
            length: long,
            holes,
        } => say("make_facts_sawn", &[length(*long), holes.to_string()]),
        Facts::Folded {
            work,
            basis,
            course,
            ..
        } => {
            let blank = match work.blank {
                Some(b) => format!("{} x {}", length(b.x), length(b.y)),
                None => "-".to_owned(),
            };
            let cut = length(work.cut);
            let said = say("make_facts_folded", &[work.bends.to_string(), cut, blank]);
            let rests = match basis {
                Basis::Metal => "make_radius_metal",
                Basis::Strain => "make_radius_strain",
                Basis::Shop => "make_radius_shop",
            };
            let order = match (course.order.is_empty(), course.looked) {
                (false, _) => "make_press_order",
                (true, true) if course.hits.is_empty() => {
                    return format!("{said}\n{}", tr(lang, rests))
                }
                (true, true) => "make_press_none",
                (true, false) => "make_press_many",
            };
            format!("{said}\n{}\n{}", tr(lang, rests), tr(lang, order))
        }
        Facts::Bent {
            diameter,
            wall,
            length: long,
            others,
            table,
            ..
        } => {
            let bends = table.rows.len().to_string();
            let size = length(*diameter);
            let said = match wall {
                Some(wall) => {
                    let values = [size, length(*wall), bends, length(*long)];
                    say("make_facts_tube", &values)
                }
                None => say("make_facts_bar", &[size, bends, length(*long)]),
            };
            match others {
                0 => said,
                n => format!("{said}\n{}", say("make_tube_others", &[n.to_string()])),
            }
        }
        Facts::Moulded {
            wall,
            slides,
            clamping,
        } => {
            let wall = wall.map_or_else(|| "-".to_owned(), length);
            let force = f.result(Q::Force, *clamping);
            say("make_facts_moulded", &[wall, slides.to_string(), force])
        }
    }
}

/// How many findings of each weight: what cannot be made, what costs.
pub fn counts(found: &[Found]) -> [usize; 2] {
    let of = |w: Weight| found.iter().filter(|f| f.finding.weight == w).count();
    [of(Weight::Cannot), of(Weight::Costly)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_prices_and_directions_read_well() {
        assert_eq!(time(3.3), "3.3 min");
        assert_eq!(time(90.0), "90 min");
        assert_eq!(time(150.0), "2.5 h");
        assert_eq!(money(12.347), "12.35");
        assert_eq!(money(1234.2), "1234");
        assert_eq!(direction(-DVec3::Z), "-Z");
        assert_eq!(
            direction(DVec3::new(0.6, 0.0, 0.8)),
            "(0.600, 0.000, 0.800)"
        );
        assert_eq!(filled("{} of {}", &["1".into(), "2".into()]), "1 of 2");
    }
}

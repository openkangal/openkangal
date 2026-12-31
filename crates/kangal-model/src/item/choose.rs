// SPDX-License-Identifier: AGPL-3.0-or-later
//! Takes one item of a catalogue: the one that is named, or of those that
//! fit a need the best by a column. When none fits it says which comes
//! nearest and what is in its way.

use super::need::{Question, Verdict};
use super::{Catalogue, Kind};
use kangal_artisan::Value;
use std::cmp::Ordering;

/// Which item is wanted when several fit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order {
    /// The first in the catalogue.
    First,
    Least(usize),
    Most(usize),
}

impl Order {
    /// Of the settings of a block: a column by name, highest or lowest.
    pub fn of(best: &str, most: bool, c: &Catalogue) -> Result<Order, String> {
        if best.trim().is_empty() {
            return Ok(Order::First);
        }
        let column = c.column(best);
        let column = column.ok_or_else(|| format!("the catalogue has no column '{best}'"))?;
        if c.columns[column].kind != Kind::Number {
            return Err(format!("'{best}' is text: the best needs numbers"));
        }
        Ok(match most {
            true => Order::Most(column),
            false => Order::Least(column),
        })
    }

    fn column(self) -> Option<usize> {
        match self {
            Order::First => None,
            Order::Least(c) | Order::Most(c) => Some(c),
        }
    }
}

/// What came of a choice.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chosen {
    pub item: usize,
    /// All that fit, the best first.
    pub fits: Vec<usize>,
    /// The next one below and above it by the column of the order, in the
    /// whole catalogue; without a column the one before and after it.
    pub smaller: Option<usize>,
    pub larger: Option<usize>,
    pub warnings: Vec<String>,
}

/// The item `wanted` names: by name, by order number, or by its number from
/// 1 where no item is called so.
pub fn named(c: &Catalogue, wanted: &Value) -> Result<usize, String> {
    let text = wanted.to_string();
    if let Some(found) = c.item(&text) {
        return Ok(found);
    }
    let count = c.items.len();
    match wanted.as_number().or_else(|| text.trim().parse().ok()) {
        Some(n) if n.fract() == 0.0 && n >= 1.0 && n <= count as f64 => Ok(n as usize - 1),
        Some(_) => Err(format!(
            "there is no item {text}: the catalogue has {count}"
        )),
        None => Err(format!("the catalogue has no item '{text}'")),
    }
}

/// The two numbers in the order asked for; an unknown one comes last.
fn compare(a: Option<f64>, b: Option<f64>, most: bool) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) if most => b.total_cmp(&a),
        (Some(a), Some(b)) => a.total_cmp(&b),
        (a, b) => b.is_some().cmp(&a.is_some()),
    }
}

/// Takes `wanted`, or the best of those that fit.
pub fn choose(q: &Question, order: Order, wanted: Option<&Value>) -> Result<Chosen, String> {
    let c = q.catalogue;
    if c.items.is_empty() {
        return Err("the catalogue is empty: type items, paste a table or read a file".into());
    }
    let verdicts = (0..c.items.len()).map(|i| q.judge(i));
    let verdicts: Vec<Verdict> = verdicts.collect::<Result<_, _>>()?;
    let all = &verdicts;
    let of = |v: Verdict| (0..all.len()).filter(move |i| all[*i] == v);
    let mut fits: Vec<usize> = of(Verdict::Fits).collect();
    if let Some(column) = order.column() {
        let most = matches!(order, Order::Most(_));
        fits.sort_by(|a, b| compare(c.number(*a, column), c.number(*b, column), most));
    }
    let mut warnings = Vec::new();
    let item = match wanted {
        Some(wanted) => {
            let own = named(c, wanted)?;
            let name = &c.items[own].name;
            let against = |what| format!("{name} {what}: {}", q.against(own).join("; "));
            match verdicts[own] {
                Verdict::Fits => {}
                Verdict::Misses(_) => warnings.push(against("does not fit")),
                Verdict::Unknown => warnings.push(against("may not fit")),
            }
            own
        }
        None => {
            let best = *fits.first().ok_or_else(|| none_fits(q, &verdicts))?;
            let unknown = of(Verdict::Unknown).count();
            if unknown > 0 {
                warnings.push(format!(
                    "Items left out: {unknown}. The catalogue does not say whether they fit"
                ));
            }
            if order.column().is_some_and(|k| c.number(best, k).is_none()) {
                let name = &c.columns[order.column().unwrap_or(0)].name;
                warnings.push(format!("{name} is not known of any that fits"));
            }
            best
        }
    };
    let (smaller, larger) = beside(c, item, order.column());
    Ok(Chosen {
        item,
        fits,
        smaller,
        larger,
        warnings,
    })
}

/// Why nothing was found, with what comes nearest.
fn none_fits(q: &Question, verdicts: &[Verdict]) -> String {
    let misses = verdicts.iter().enumerate().filter_map(|(i, v)| match v {
        Verdict::Misses(by) => Some((i, *by)),
        _ => None,
    });
    let nearest = misses.min_by(|a, b| a.1.total_cmp(&b.1));
    let name = |i: usize| &q.catalogue.items[i].name;
    let mut out = String::from("no item fits");
    if let Some((i, _)) = nearest {
        out += &format!("; {} comes nearest: {}", name(i), q.against(i).join("; "));
    }
    let unknown = verdicts.iter().filter(|v| **v == Verdict::Unknown).count();
    if let Some(first) = verdicts.iter().position(|v| *v == Verdict::Unknown) {
        out += &format!(
            "; of {unknown} it is not known, {} among them: {}",
            name(first),
            q.against(first).join("; ")
        );
    }
    out
}

fn beside(c: &Catalogue, item: usize, column: Option<usize>) -> (Option<usize>, Option<usize>) {
    let Some(column) = column else {
        let after = Some(item + 1).filter(|i| *i < c.items.len());
        return (item.checked_sub(1), after);
    };
    let Some(own) = c.number(item, column) else {
        return (None, None);
    };
    let all = || (0..c.items.len()).filter_map(|i| Some((i, c.number(i, column)?)));
    // Of several alike the first in the catalogue.
    let below = all().filter(|o| o.1 < own).rev();
    let below = below.max_by(|a, b| a.1.total_cmp(&b.1));
    let above = all().filter(|o| o.1 > own);
    let above = above.min_by(|a, b| a.1.total_cmp(&b.1));
    (below.map(|o| o.0), above.map(|o| o.0))
}

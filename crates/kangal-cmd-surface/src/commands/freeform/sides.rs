// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the Match Surface dialog has for more than one plain side
//! (docs/design/match-and-fill.md): the third and fourth side, an order for
//! each, the depth, the tension and both surfaces half the way.

use super::*;
use crate::freeform::MatchSide;

pub(super) const EDGE3: &str = "f_ff_edge3";
pub(super) const TARGET3: &str = "f_ff_target3";
pub(super) const EDGE4: &str = "f_ff_edge4";
pub(super) const TARGET4: &str = "f_ff_target4";
const ORDERS: [&str; 3] = ["f_ff_order2", "f_ff_order3", "f_ff_order4"];
const BOTH: &str = "f_ff_both";
const TENSION: &str = "f_ff_match_tension";
const DEPTH: &str = "f_ff_match_depth";

/// The orders of a further side: as the first, or its own.
const OWN: &[&str] = &["opt_ff_as_first", "opt_ff_g0", "opt_ff_g1", "opt_ff_g2"];

/// The boxes of a Match Surface with this definition: those of a further side
/// come when the ones before it are filled.
pub(super) fn boxes(x: &MatchSurface) -> &'static [&'static str] {
    const ALL: [&str; 8] = [EDGE, TARGET, EDGE2, TARGET2, EDGE3, TARGET3, EDGE4, TARGET4];
    if x.both {
        return &ALL[..2];
    }
    if x.edge2.is_none() || x.target2.is_none() {
        // A side taken out before others leaves those in sight.
        return &ALL[..if x.more.is_empty() { 4 } else { 8 }];
    }
    let full = |k: usize| (x.more.get(k)).is_some_and(|m| m.edge.is_some() && m.target.is_some());
    &ALL[..if full(0) || x.more.len() > 1 { 8 } else { 6 }]
}

/// Side `n` of a box key: which of the further ones, and whether its target.
fn place(key: &str) -> Option<(usize, bool)> {
    Some(match key {
        EDGE3 => (0, false),
        TARGET3 => (0, true),
        EDGE4 => (1, false),
        TARGET4 => (1, true),
        _ => return None,
    })
}

pub(super) fn holds<'a>(x: &'a MatchSurface, key: &str) -> Option<&'a Reference> {
    let (k, target) = place(key)?;
    let side = x.more.get(k)?;
    if target {
        side.target.as_ref()
    } else {
        side.edge.as_ref()
    }
}

pub(super) fn slot<'a>(x: &'a mut MatchSurface, key: &str) -> Option<&'a mut Option<Reference>> {
    let (k, target) = place(key)?;
    while x.more.len() <= k {
        x.more.push(MatchSide::default());
    }
    let side = &mut x.more[k];
    Some(if target {
        &mut side.target
    } else {
        &mut side.edge
    })
}

/// The definition without sides that hold nothing.
pub(super) fn trimmed(x: &MatchSurface) -> MatchSurface {
    let mut x = x.clone();
    while (x.more.last()).is_some_and(|m| m.edge.is_none() && m.target.is_none()) {
        x.more.pop();
    }
    x
}

pub(super) fn rows(x: &MatchSurface) -> Vec<Field> {
    let row = |key, value| Field { key, value };
    let mut out = Vec::new();
    let own = |o: Option<FfOrder>| o.map_or(0, |o| o.order() + 1);
    let mut order = |k: usize, held: bool, o: Option<FfOrder>| {
        if held && !x.both {
            let value = FieldValue::Choice {
                options: OWN,
                selected: own(o),
            };
            out.push(row(ORDERS[k], value));
        }
    };
    order(0, x.edge2.is_some(), x.order2);
    for (k, m) in x.more.iter().enumerate().take(2) {
        order(k + 1, m.edge.is_some(), m.order);
    }
    if x.edge2.is_none() && x.more.is_empty() {
        out.push(row(BOTH, FieldValue::Bool(x.both)));
    }
    let depth = FieldValue::Integer {
        value: i64::from(x.depth.unwrap_or(0)),
        min: 0,
        max: 60,
    };
    out.push(row(DEPTH, depth));
    if !x.both {
        out.push(row(TENSION, FieldValue::Number(x.tension)));
    }
    out
}

/// Sets one of the rows here; false when it is none of them.
pub(super) fn set(x: &mut MatchSurface, key: &str, value: &FieldValue) -> bool {
    match (key, value) {
        (BOTH, FieldValue::Bool(b)) => x.both = *b,
        (TENSION, FieldValue::Number(v)) => x.tension = *v,
        (DEPTH, FieldValue::Integer { value, .. }) => {
            x.depth = (*value > 0).then_some((*value).min(60) as u32);
        }
        (_, FieldValue::Choice { selected, .. }) => {
            let Some(k) = ORDERS.iter().position(|o| *o == key) else {
                return false;
            };
            let own = selected.checked_sub(1).and_then(|i| FfOrder::ALL.get(i));
            let own = own.copied();
            match k {
                0 => x.order2 = own,
                k => {
                    if let Some(m) = x.more.get_mut(k - 1) {
                        m.order = own;
                    }
                }
            }
        }
        _ => return false,
    }
    true
}

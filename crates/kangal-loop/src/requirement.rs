// SPDX-License-Identifier: AGPL-3.0-or-later
//! The block that holds a value against a limit.

use crate::history::Round;
use kangal_artisan::node::OptionSpec;
use kangal_artisan::{Access, Call, Group, Node, NodeDef, PortRef, PortSpec, Value, ValueType};

pub const REQUIREMENT: &str = "loop.requirement@1";
/// Beyond a limit by so small a part of it is rounding.
const HAIR: f64 = 1e-9;

/// Is block `n` a requirement that `round` misses, and keeps only by its
/// tolerance? The one rule of all that tell of it: the canvas, the table of
/// designs, the words of a run and what an agent reads.
pub fn is_only_within(n: &Node, round: &Round) -> bool {
    let give = |port| round.value(&PortRef::new(n.id, port)).unwrap_or_default();
    let mut used = give("use").iter().filter_map(Value::as_number);
    n.ty == REQUIREMENT
        && !give("kept").is_empty()
        && give("kept").iter().all(|k| *k == Value::Bool(true))
        && used.any(|u| u > 1.0 + HAIR)
}

pub(crate) fn block() -> NodeDef {
    let port = |name, ty, summary| PortSpec::new(name, ty, Access::Item, summary);
    let number = ValueType::Number;
    NodeDef {
        id: REQUIREMENT,
        title: "Requirement",
        summary: "Holds a value against a limit: kept or not, and by how much",
        group: Group::Analysis,
        inputs: vec![
            port("value", number, "What came out"),
            port("limit", number, "The limit, in the same unit"),
        ],
        outputs: vec![
            port("kept", ValueType::Bool, "Does the value keep the limit?"),
            port(
                "reserve",
                number,
                "How far the value is from the limit; below 0 when it is broken",
            ),
            port(
                "use",
                number,
                "How much of the limit is used: above 1 when it is broken",
            ),
        ],
        options: vec![
            OptionSpec {
                name: "at_least",
                default: Value::Bool(false),
                summary: "The value must be at least the limit, not at most",
            },
            OptionSpec {
                name: "tolerance",
                default: Value::Number(0.0),
                summary: "Still kept when the value is beyond the limit by so many percent of it",
            },
        ],
        run: judge,
    }
}

fn judge(c: &mut Call) -> Result<(), String> {
    let (value, limit) = (c.num(0)?, c.num(1)?);
    let tolerance = c.option_num("tolerance");
    let told = held(value, limit, c.option_bool("at_least"), tolerance)?;
    c.set(0, Value::Bool(told.kept));
    c.set(1, Value::Number(told.reserve));
    c.set(2, Value::Number(told.part));
    Ok(())
}

/// What is said of a value and its limit.
#[derive(Debug, PartialEq)]
struct Told {
    kept: bool,
    reserve: f64,
    part: f64,
}

fn held(value: f64, limit: f64, at_least: bool, tolerance: f64) -> Result<Told, String> {
    // Against no number, or an endless limit, anything would be kept.
    for (name, v) in [("value", value), ("limit", limit), ("tolerance", tolerance)] {
        if !v.is_finite() {
            return Err(format!("the {name} is no finite number"));
        }
    }
    let reserve = if at_least {
        value - limit
    } else {
        limit - value
    };
    let allowed = (tolerance.max(0.0) / 100.0 + HAIR) * limit.abs();
    // Where a part makes no sense it is made of the reserve: still above 1
    // when the limit is broken.
    let part = match at_least {
        false if limit > 0.0 => value / limit,
        true if limit > 0.0 && value > 0.0 => limit / value,
        _ if limit == 0.0 => 1.0 - reserve,
        _ => 1.0 - reserve / limit.abs(),
    };
    Ok(Told {
        kept: reserve >= -allowed,
        reserve,
        part,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_numbers_are_held_against_a_limit() {
        let told = held(11.0, 10.0, false, 0.0).unwrap();
        assert_eq!((told.kept, told.reserve), (false, -1.0));
        assert!(held(11.0, 10.0, false, 10.0).unwrap().kept);
        assert!(held(11.0, 10.0, true, 0.0).unwrap().kept);
        for odd in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(held(odd, 10.0, false, 0.0).is_err());
            assert!(held(11.0, odd, false, 0.0).is_err());
            assert!(held(11.0, 10.0, false, odd).is_err());
        }
    }
}

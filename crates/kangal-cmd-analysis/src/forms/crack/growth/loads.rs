// SPDX-License-Identifier: AGPL-3.0-or-later
//! The loads that repeat, even or unlike, as the engine takes them
//! (docs/design/cracks.md, "Unlike loads").

use super::super::why;
use crate::analysis::{Load, Settings, Study, CRACK_BLOCKS};
use kangal_analysis::AnalysisError;
use kangal_crack::growth::{Block, Growing, Law, Slowing};
use kangal_crack::Limit;

/// Cycles whose top is less than this part of the largest one pull at nothing.
const NOTHING: f64 = 1e-9;

/// One repeat, and what the result says of it.
pub(super) struct Repeat {
    pub growing: Growing,
    /// Unlike loads: the cycles of one repeat, and those of them left out
    /// because they press the crack shut all the time.
    pub mixed: Option<[f64; 2]>,
}

/// The table typed in a Load Blocks of the study.
fn typed(study: &Study) -> Result<Vec<Block>, AnalysisError> {
    let own = study.loads.iter().filter(|l| match l.what {
        Load::Form(f) => f.of.id == CRACK_BLOCKS.id,
        _ => false,
    });
    let all: Vec<_> = own.collect();
    let one = match all.as_slice() {
        [] => {
            return Err(why(
                "the loads come as blocks: type them in a Load Blocks of this case",
            ))
        }
        [one] => *one,
        _ => {
            return Err(why(
                "one table holds all blocks of a repeat: leave one Load Blocks in the case",
            ))
        }
    };
    if !one.what.rows_form().is_some_and(|f| f.takes(&one.rows)) {
        return Err(why(format!("{} has no table: type one", one.name)));
    }
    let block = |r: &Vec<f64>| Block {
        cycles: r[0],
        most: r[1],
        ratio: r[2] / r[1],
    };
    Ok(one.rows.iter().map(block).collect())
}

/// The cycles counted out of sizes one after the other, in the order in
/// which they close, and how many of them never pull.
fn counted(sizes: &[f64]) -> Result<(Vec<Block>, f64), AnalysisError> {
    let cycles = kangal_analysis::fatigue::rainflow::repeating(sizes);
    let most = cycles.iter().map(|c| c.max).fold(0.0, kangal_field::larger);
    let pulls = |max: f64| max > NOTHING * most;
    let blocks: Vec<Block> = (cycles.iter().filter(|c| pulls(c.max)))
        .map(|c| Block {
            most: c.max,
            ratio: c.min / c.max,
            cycles: c.count,
        })
        .collect();
    if blocks.is_empty() {
        return Err(why(
            "the table of the loads never pulls the crack open, or never changes: nothing grows",
        ));
    }
    let shut = cycles.iter().filter(|c| !pulls(c.max)).map(|c| c.count);
    Ok((blocks, shut.sum()))
}

/// What repeats with the settings `s` of `study`.
pub(super) fn repeat(
    study: &Study,
    s: &Settings,
    law: Law,
    limit: &Limit,
) -> Result<Repeat, AnalysisError> {
    let (blocks, shut) = match s.chosen("loads") {
        "blocks" => (typed(study)?, 0.0),
        "table" => {
            let sizes: Vec<f64> = study.course("loads").iter().map(|p| p[1]).collect();
            if sizes.is_empty() {
                return Err(why(
                    "the loads follow a table: type it, or choose even cycles",
                ));
            }
            counted(&sizes)?
        }
        _ => {
            return Ok(Repeat {
                growing: Growing::steady(law, s.get("ratio")),
                mixed: None,
            })
        }
    };
    let slowing =
        match (s.is_on("slowing"), limit.strength) {
            (false, _) => None,
            (true, Some(own)) => Some(Slowing {
                exponent: s.get("slowing_exponent"),
                yields: own.yields,
            }),
            (true, None) => return Err(why(
                "how far a large load slows the next ones depends on the yield strength: give the \
                 material its yield and tensile strength, or switch the slowing off",
            )),
        };
    let whole = blocks.iter().map(|b| b.cycles).sum::<f64>() + shut;
    Ok(Repeat {
        growing: Growing {
            blocks,
            slowing,
            ..Growing::steady(law, 0.0)
        },
        mixed: Some([whole, shut]),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 0 - 2 - 1 - 1.5 - 0: a small cycle inside a large one.
    #[test]
    fn a_table_is_counted_into_cycles() {
        let (blocks, shut) = counted(&[0.0, 2.0, 1.0, 1.5, 0.0]).unwrap();
        assert_eq!((blocks.len(), shut), (2, 0.0));
        let of = |most: f64| blocks.iter().find(|b| b.most == most).unwrap();
        assert_eq!(of(2.0).ratio, 0.0);
        assert!((of(1.5).ratio - 1.0 / 1.5).abs() < 1e-12);
    }

    #[test]
    fn cycles_that_only_press_are_left_out() {
        // From 1 to -2, and in between from -1.5 up to -0.5.
        let (blocks, shut) = counted(&[1.0, -1.5, -0.5, -2.0]).unwrap();
        assert_eq!((blocks.len(), shut), (1, 1.0));
        assert_eq!(blocks[0].ratio, -2.0);
        assert!(counted(&[-1.0, -2.0]).is_err());
        assert!(counted(&[1.0, 1.0]).is_err());
    }
}

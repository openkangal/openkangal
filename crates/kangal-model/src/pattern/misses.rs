// SPDX-License-Identifier: AGPL-3.0-or-later
//! How much of every copy meets the part (docs/design/pattern-copies.md,
//! section "Copies that miss"). A cut should take away what it has in common
//! with the part, a boss add what it has beside it; the share of a copy is
//! that change against the change the original made. Every copy is compared
//! with the part before the pattern, so one that cuts only what an earlier
//! copy took is not said to miss.

use super::grow::CopyTools;
use super::{CopyAt, Object, What};
use crate::body::{self, Body, Detail, Failure, Word};
use crate::build::Build;
use crate::doc::{Document, FeatureId, OnMiss};
use kangal_kernel::boolean::{boolean, BooleanResult, Operation};
use kangal_kernel::brep::Solid;
use kangal_kernel::measure::solid_properties;

/// A share below this is none.
const NOTHING: f64 = 1e-9;
/// A share this little below 1 is whole.
const WHOLE: f64 = 1e-6;

/// What a copy does to the part, of what the original does.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Share {
    number: u32,
    part: f64,
    /// A boss that touches nothing.
    alone: bool,
}

fn volume(solid: &Solid) -> f64 {
    solid_properties(solid).map_or(0.0, |p| p.volume)
}

fn apart(a: &Solid, b: &Solid) -> bool {
    match (body::room(a), body::room(b)) {
        (Some(a), Some(b)) => a.0.cmpgt(b.1).any() || b.0.cmpgt(a.1).any(),
        _ => false,
    }
}

/// The volume `a` and `b` have in common; `None` when it cannot be told.
fn common(a: &Solid, b: &Solid) -> Option<f64> {
    if apart(a, b) {
        return Some(0.0);
    }
    match boolean(Operation::Intersect, a, b).ok()? {
        BooleanResult::Empty => Some(0.0),
        BooleanResult::Solid { solid, .. } => Some(volume(&solid)),
    }
}

/// Does the boss `tool` stay a lump of its own beside the part?
fn stands_alone(part: &Solid, tool: &Solid) -> bool {
    if apart(part, tool) {
        return true;
    }
    match boolean(Operation::Unite, part, tool) {
        Ok(BooleanResult::Solid { solid, .. }) => {
            solid.lumps.len() >= part.lumps.len() + tool.lumps.len()
        }
        _ => false,
    }
}

/// What part of the volume of its own tool a piece's original changed.
fn of_original(doc: &Document, built: &Build, source: FeatureId, tool: &Body, adds: bool) -> f64 {
    let all = volume(&tool.solid);
    let before = built.input(doc, Some(source));
    let met = match &before {
        Some(b) => common(&b.solid, &tool.solid),
        None => Some(0.0),
    };
    match met {
        Some(met) if all > 0.0 => {
            let part = met / all;
            if adds {
                1.0 - part
            } else {
                part
            }
        }
        _ => 1.0,
    }
}

/// The share of every copy.
fn shares(
    doc: &Document,
    built: &Build,
    object: &Object,
    tools: &CopyTools,
    feature: FeatureId,
    copies: &[CopyAt],
    input: &Body,
) -> Result<Vec<Share>, Failure> {
    let Object::Features(pieces) = object else {
        return Ok(Vec::new());
    };
    let cuts: Vec<(usize, &super::Piece, &Body, bool, f64)> = pieces
        .iter()
        .enumerate()
        .filter_map(|(k, p)| match &p.what {
            What::Tool { tool, adds } => {
                let own = of_original(doc, built, p.source, tool, *adds);
                Some((k, p, &**tool, *adds, own))
            }
            What::DressUp(_) => None,
        })
        .collect();
    let mut out = Vec::with_capacity(copies.len());
    for (k, c) in copies.iter().enumerate() {
        crate::progress::part(k, copies.len());
        let (mut done, mut wanted) = (0.0, 0.0);
        let mut alone = !cuts.is_empty();
        for &(k, piece, tool, adds, own) in &cuts {
            let copy = tools.at(doc, built, (k, piece), tool, feature, c, input)?;
            let all = volume(&copy.solid);
            wanted += own * all;
            // What cannot be told is taken for whole.
            done += match common(&input.solid, &copy.solid) {
                Some(met) if adds => all - met,
                Some(met) => met,
                None => own * all,
            };
            alone &= adds && stands_alone(&input.solid, &copy.solid);
        }
        let part = if wanted > 0.0 { done / wanted } else { 1.0 };
        out.push(Share {
            number: c.number,
            part,
            alone,
        });
    }
    Ok(out)
}

/// "#8 misses; #7: 7.2 %".
fn words(shares: &[Share]) -> Detail {
    let one = |s: &Share| {
        let number = Word::Raw(format!("#{}", s.number));
        Detail(if s.alone {
            vec![number, Word::Sep(" "), Word::Key("copy_alone")]
        } else if s.part < NOTHING {
            vec![number, Word::Sep(" "), Word::Key("copy_misses")]
        } else {
            vec![number, Word::Raw(format!(": {:.1} %", 100.0 * s.part))]
        })
    };
    Detail::join(shares.iter().map(one), "; ")
}

/// Does what the pattern asks for with the copies that miss: names them,
/// takes them out of `copies` or fails.
#[allow(clippy::too_many_arguments)]
pub(super) fn settle(
    rule: OnMiss,
    doc: &Document,
    built: &Build,
    object: &Object,
    tools: &CopyTools,
    feature: FeatureId,
    copies: &mut Vec<CopyAt>,
    input: &Body,
) -> Result<Option<Failure>, Failure> {
    if rule == OnMiss::Count {
        return Ok(None);
    }
    let mut shares = shares(doc, built, object, tools, feature, copies, input)?;
    let missing = |s: &Share| s.part < NOTHING || s.alone;
    match rule {
        OnMiss::Remove => {
            let gone = |c: &CopyAt| shares.iter().any(|s| s.number == c.number && missing(s));
            copies.retain(|c| !gone(c));
            Ok(None)
        }
        OnMiss::Fail => {
            shares.retain(missing);
            if shares.is_empty() {
                return Ok(None);
            }
            Err(Failure {
                key: "err_pattern_misses",
                detail: Some(words(&shares)),
            })
        }
        _ => {
            shares.retain(|s| missing(s) || s.part < 1.0 - WHOLE);
            Ok((!shares.is_empty()).then(|| Failure {
                key: "warn_pattern_misses",
                detail: Some(words(&shares)),
            }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;
    use kangal_kernel::geom::Frame;
    use kangal_kernel::primitive::{make_box, make_cylinder};

    fn frame(x: f64, y: f64, z: f64) -> Frame {
        Frame::new(DVec3::new(x, y, z), DVec3::Z, DVec3::X).unwrap()
    }

    /// Holes of diameter 8 in a plate 100 long and 5 thick: whole inside it,
    /// a sliver at 103, nothing at 118.5.
    #[test]
    fn what_a_hole_has_in_common_with_a_plate() {
        let plate = make_box(&frame(0.0, 0.0, 0.0), 100.0, 40.0, 5.0).unwrap();
        let hole = |x| make_cylinder(&frame(x, 20.0, -1.0), 4.0, 7.0).unwrap();
        let met = |x| common(&plate, &hole(x)).unwrap();
        assert!((met(87.5) - 251.327412).abs() < 1e-5);
        assert!((met(103.0) - 18.132470).abs() < 1e-5);
        assert_eq!(met(118.5), 0.0);
    }

    #[test]
    fn a_boss_beside_the_part_stands_alone() {
        let plate = make_box(&frame(0.0, 0.0, 0.0), 100.0, 40.0, 5.0).unwrap();
        let boss = |x| make_cylinder(&frame(x, 20.0, 5.0), 4.0, 7.0).unwrap();
        assert!(!stands_alone(&plate, &boss(50.0)));
        assert!(stands_alone(&plate, &boss(118.5)));
    }
}

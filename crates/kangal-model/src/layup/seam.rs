// SPDX-License-Identifier: AGPL-3.0-or-later
//! Plies wider than their roll, divided along their fibres (docs/design/
//! composites.md, "Plies wider than the roll").

use super::build::Laid;
use super::cut;
use super::start::start;
use glam::DVec3;
use kangal_composite::stack::same_direction;
pub use kangal_layup::seams::Against;
use kangal_layup::seams::{seams_apart, Roll};
use kangal_layup::LayupError;
use serde::{Deserialize, Serialize};

/// What the seams keep.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeamRules {
    /// Between seams of plies in the same direction, mm. Where it cannot be
    /// kept it is given up step by step, down to the overlap.
    pub apart: f64,
    /// No piece is narrower than this, mm.
    pub least: f64,
    /// With rolls of several widths: a seam counts as so much width of cloth, mm.
    #[serde(default, skip_serializing_if = "super::is_none")]
    pub per_seam: f64,
}

impl Default for SeamRules {
    fn default() -> Self {
        SeamRules {
            apart: 100.0,
            least: 100.0,
            per_seam: 0.0,
        }
    }
}

/// A ply that is wider than its roll.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seamed {
    pub ply: usize,
    /// How many seams, and the distance they keep from those of other plies;
    /// or why it cannot be divided: it stays in one piece then.
    pub made: Result<(usize, f64), Against>,
}

/// Divides every ply that has no cuts of its own and does not fit onto its
/// roll. One whose cloth cannot be laid stays as it is: the ply book says so.
pub(super) fn divide(laid: &mut Laid, rules: &SeamRules, margin: f64) -> Result<(), LayupError> {
    let mesh = laid.mesh();
    // Places on the seams made so far, with the angle of their plies.
    let mut before: Vec<(f64, DVec3)> = Vec::new();
    for n in 0..laid.plies.len() {
        let ply = laid.plies[n].clone();
        let angle = ply.layer.angle;
        let widths = laid.materials[ply.layer.material].widths();
        let (Some((&width, more)), true) = (widths.split_last(), laid.pieces[n].len() == 1) else {
            continue;
        };
        let seed = start(&laid.skin, &ply.area);
        let Ok(cloth) = laid.lay_pieces(vec![ply.area.clone()], angle, seed, mesh) else {
            continue;
        };
        let net = &cloth.pieces[0].net;
        let Ok(pattern) = net.pattern(&ply.area).and_then(|d| d.to_cut()) else {
            continue;
        };
        let border = laid.allowance.border;
        let [low, high] = pattern.bounds();
        let (from, whole) = (low.y - border, high.y - low.y + 2.0 * border);
        let keep = laid.kept.iter().filter_map(|f| net.across(f));
        let keep: Vec<[f64; 2]> = keep
            .map(|[a, b]| [a - margin - from, b + margin - from])
            .collect();
        let same = before.iter().filter(|b| same_direction(b.0, angle));
        let others: Vec<f64> = same
            .filter_map(|b| Some(net.flat(b.1)?.1.y - from))
            .collect();
        let roll = Roll {
            width,
            overlap: laid.allowance.joint,
            more,
            least: rules.least.min(widths[0]),
            per_seam: rules.per_seam,
        };
        let made = seams_apart(whole, &roll, &keep, &others, rules.apart);
        let (places, apart) = match made {
            Ok((places, _)) if places.is_empty() => continue,
            Ok(found) => found,
            Err(why) => {
                laid.seamed.push(Seamed {
                    ply: n,
                    made: Err(why),
                });
                continue;
            }
        };
        let cuts: Vec<(f64, f64)> = places.iter().map(|y| (angle, y + from)).collect();
        laid.pieces[n] = cut::pieces(laid, n, &[], &cuts)?;
        for (_, aside) in &cuts {
            let at = cut::aside(laid, seed, angle, *aside)?;
            before.push((angle, at.point));
        }
        laid.seamed.push(Seamed {
            ply: n,
            made: Ok((places.len(), apart)),
        });
    }
    Ok(())
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stresses a body counts at its sharp notches (docs/design/fatigue.md,
//! "Notches"): each case read a little below the skin by one rule.

use super::fatigue::Piece;
use crate::analysis::NotchRule;
use crate::analysis_fields::Skin;
use kangal_analysis::fatigue::notch::{Body, Length, Reading, Source, Support};
use kangal_analysis::fatigue::{FatigueError, StressLife};
use kangal_matdata::Material;

/// How one body counts its notches.
pub(super) struct Notched {
    support: Support,
    pub notes: Vec<String>,
}

fn length_said(length: Length, reading: Reading) -> String {
    let mm = length.mm;
    let from = match length.from {
        Source::Typed => "as typed",
        Source::Threshold => "from its threshold of crack growth and its S-N curve",
        Source::Strength => "from tests of notched steel bars, by its tensile strength",
        Source::OutsideTests => {
            "that of the nearest steel of the tests: its tensile strength lies outside them, so take care"
        }
    };
    match reading {
        Reading::Line => format!(
            "at notches the mean stress over {:.4} mm below the skin counts, twice the length of the material: {mm:.4} mm, {from}",
            2.0 * mm
        ),
        Reading::Point => format!(
            "at notches the stress {:.4} mm below the skin counts, half of the length of the material: {mm:.4} mm, {from}",
            0.5 * mm
        ),
    }
}

/// How the body `piece` of `skin` counts its notches under `cases` by `rule`;
/// `None` when the peak counts. `hottest` K is its warmest place.
pub(super) fn notched(
    rule: NotchRule,
    piece: &Piece,
    skin: &Skin,
    cases: &[&[[f64; 6]]],
    data: &Material,
    hottest: f64,
) -> Result<Option<Notched>, FatigueError> {
    let (reading, typed) = match rule {
        NotchRule::Peak => return Ok(None),
        NotchRule::Line(mm) => (Reading::Line, mm),
        NotchRule::Point(mm) => (Reading::Point, mm),
    };
    let length = match typed > 0.0 {
        true => Length {
            mm: typed,
            from: Source::Typed,
        },
        // By the material alone, however the study counts the mean stress.
        false => Length::of(data, &StressLife::of(data, hottest)?, hottest)?,
    };
    const MESH: FatigueError = FatigueError::BadInput("the mesh of the stresses");
    let nodes = skin.nodes.get(piece.nodes.clone()).ok_or(MESH)?;
    let first = piece.nodes.start as u32;
    let triangles = skin.triangles.get(piece.skin.clone()).ok_or(MESH)?;
    if triangles.iter().flatten().any(|n| *n < first) {
        return Err(MESH);
    }
    let triangles: Vec<[u32; 3]> = triangles.iter().map(|t| t.map(|n| n - first)).collect();
    let body = Body {
        nodes,
        triangles: &triangles,
    };
    let support = Support::of(body, cases, reading, length.mm)?;
    let mut notes = vec![length_said(length, reading)];
    if support.coarse > 0 {
        let decides = match support.decides {
            true => ", and one of them carries the most",
            false => "",
        };
        notes.push(format!(
            "at {} nodes the stress falls faster than the mesh can show: they count their peak{decides}; elements of {:.4} mm there would show it",
            support.coarse, support.wanted
        ));
    }
    if support.thin > 0 {
        notes.push(format!(
            "at {} nodes the wall is so thin that the way below the skin ends at its middle",
            support.thin
        ));
    }
    if support.is_nothing() && support.coarse == 0 {
        notes.push("its stress falls nowhere fast enough to matter: the peak counts".into());
    }
    Ok(Some(Notched { support, notes }))
}

impl Notched {
    /// A field of the body as it counts.
    pub fn applied(&self, field: &[[f64; 6]]) -> Vec<[f64; 6]> {
        self.support.applied(field)
    }
}

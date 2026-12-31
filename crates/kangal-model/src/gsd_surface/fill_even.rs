// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Fill as one sheet of least bend (docs/design/match-and-fill.md): any
//! number of sides, free ones among them, and openings inside.

use super::fill::{asked, worst_of, GsdFill};
use super::{chain_with_owners, curves, failure, named, support_faces};
use crate::body::{Body, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, Reference};
use crate::wireframe::BodyOf;
use glam::DVec3;
use kangal_kernel::gsd_surface::{self as ks, Outline, SideReading};
use serde::{Deserialize, Serialize};

/// What a Fill of least bend has beside its boundary.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EvenFill {
    /// Curves the sheet only ends at: they belong to the outline seen from
    /// above, their height is not met. What the outline still lacks to close is
    /// a straight free side.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub free: Vec<Reference>,
    /// Openings inside, each a closed curve; the fill's supports count for them
    /// as well.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holes: Vec<Reference>,
}

/// The sheet of `def` with `even`, through `passing`.
pub(super) fn fill_even(
    doc: &Document,
    built: &Build,
    (def, even): (&GsdFill, &EvenFill),
    passing: &[DVec3],
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<(Body, SideReading), Failure> {
    let wrong = "err_gsd_fill_curve";
    let all = [def.boundary.as_slice(), even.free.as_slice()].concat();
    let (mut chain, mut owners) = chain_with_owners(doc, built, body_of, &all, wrong)?;
    if !chain.closed {
        let line = ks::side_between(chain.end(), chain.start());
        chain.curves.push(line.ok_or("err_gsd_fill_open")?);
        chain.closed = true;
        owners.push(all.len());
    }
    let shared = (def.supports.iter())
        .map(|r| support_faces(doc, built, body_of, r))
        .collect::<Result<Vec<_>, _>>()?
        .concat();
    let mut outer = Outline {
        sides: Vec::with_capacity(chain.curves.len()),
        free: owners.iter().map(|o| *o >= def.boundary.len()).collect(),
        chain,
    };
    for (curve, &owner) in outer.chain.curves.iter().zip(&owners) {
        outer.sides.push(match def.boundary.get(owner) {
            Some(r) => asked(doc, built, body_of, def, Some(r), curve, &shared)?,
            None => ks::FillSide::default(),
        });
    }
    let mut holes = Vec::with_capacity(even.holes.len());
    for r in &even.holes {
        let chain = curves(doc, built, body_of, &[r], wrong)?;
        if !chain.closed {
            return Err("err_gsd_fill_hole_open".into());
        }
        let sides = (chain.curves.iter())
            .map(|c| asked(doc, built, body_of, def, None, c, &shared))
            .collect::<Result<Vec<_>, _>>()?;
        holes.push(Outline {
            free: vec![false; sides.len()],
            sides,
            chain,
        });
    }
    let made = ks::fill_energy(&outer, &holes, passing).map_err(failure)?;
    Ok((named(feature, made.sheet), worst_of(&made.sides)))
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! Welds as rows of links of an impact (docs/design/impact.md, "Links"): the
//! pieces and their stiffness are those of the static case.

use super::super::check::refuse;
use super::super::fasteners::{add_weld, WeldParts};
use super::super::joints::{coupling_error, Parts, Sides};
use super::super::{Joint, Structure, Weld};
use crate::AnalysisError;
use kangal_fe::coupling::Model;
use kangal_impact::{Link, LinkEnd, LinkLaw};

/// Adds `weld` to `model` and gives its links, one for each piece.
pub(super) fn links(
    structure: &Structure,
    joint: &Joint,
    weld: &Weld,
    sides: &Sides,
    model: &mut Model,
) -> Result<(WeldParts, Vec<Link>), AnalysisError> {
    let Parts::Weld(parts) = add_weld(structure, joint, weld, sides, model)? else {
        return Err(AnalysisError::BadInput("a weld"));
    };
    let end = |point: usize| -> Result<LinkEnd, AnalysisError> {
        let own = model.links.iter().rfind(|l| l.point == point);
        let own = own.ok_or(AnalysisError::BadInput("the faces of a weld"))?;
        let nodes = model.linked_corners(own);
        let nodes = nodes.map_err(|e| coupling_error(&joint.name, e))?;
        if nodes.len() < 3 {
            return Err(refuse(format!(
                "{}: too few nodes lie beside it; take smaller elements there",
                joint.name
            )));
        }
        Ok(LinkEnd {
            body: own.face.body,
            nodes,
        })
    };
    let link = |j: usize| -> Result<Link, AnalysisError> {
        let piece = &model.joints[j];
        Ok(Link {
            from: end(piece.from)?,
            to: piece.to.map(end).transpose()?,
            at: [piece.at; 2],
            law: LinkLaw::Point {
                axes: piece.axes,
                stiffness: std::array::from_fn(|k| piece.stiffness[k][k]),
            },
            tension: None,
            breaks: None,
        })
    };
    let all = parts.joints.clone().map(link).collect::<Result<_, _>>()?;
    Ok((parts, all))
}

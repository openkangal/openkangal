// SPDX-License-Identifier: AGPL-3.0-or-later
//! Refuses welds, connectors and glue that cannot work
//! (docs/design/analysis-bodies.md, "Welds and connectors").

use super::check::{known, refuse};
use super::fastener::{Connector, Motion, Strut, Weld, WeldShape};
use super::{BodyFace, Glue, Structure};
use crate::compute::{check_material, positive};
use crate::AnalysisError;

/// What was wrong, in words that follow the name of the joint.
fn bad(name: &str, what: &str) -> AnalysisError {
    refuse(format!("{name}: {what}"))
}

/// The faces of one end belong to one body.
fn one_body(name: &str, end: &[BodyFace]) -> Result<(), AnalysisError> {
    if end.iter().any(|f| f.body != end[0].body) {
        return Err(bad(name, "the faces of one end must belong to one body"));
    }
    Ok(())
}

/// The ends of a damper, the second one possibly the ground.
pub(super) fn strut_ends(
    structure: &Structure,
    name: &str,
    both: &[Vec<BodyFace>; 2],
) -> Result<(), AnalysisError> {
    ends(structure, name, both, true)
}

/// Two ends with faces, the second one possibly the ground.
fn ends(
    structure: &Structure,
    name: &str,
    ends: &[Vec<BodyFace>; 2],
    ground: bool,
) -> Result<(), AnalysisError> {
    for (i, end) in ends.iter().enumerate() {
        if !(ground && i == 1 && end.is_empty()) {
            known(structure, name, end)?;
        }
        one_body(name, end)?;
    }
    let bodies = [ends[0].first(), ends[1].first()].map(|f| f.map(|f| f.body));
    if bodies[0] == bodies[1] {
        return Err(bad(name, "both ends are on the same body"));
    }
    Ok(())
}

pub(super) fn weld(structure: &Structure, name: &str, weld: &Weld) -> Result<(), AnalysisError> {
    ends(structure, name, &weld.ends, false)?;
    check_material(weld.material).map_err(|e| bad(name, &e.to_string()))?;
    let places = weld.shape.places();
    if places.iter().any(|p| !p.is_finite()) {
        return Err(bad(name, "one of its places is no number"));
    }
    let (size, least) = match &weld.shape {
        WeldShape::Fillet { throat, .. } | WeldShape::Butt { throat, .. } => (*throat, 2),
        WeldShape::Spots { diameter, .. } => (*diameter, 1),
    };
    if !positive(size) {
        return Err(bad(name, "its throat or diameter must be above zero"));
    }
    if places.len() < least {
        return Err(bad(name, "it has no line or no spot"));
    }
    if let WeldShape::Fillet { path, .. } | WeldShape::Butt { path, .. } = &weld.shape {
        if !positive(path.windows(2).map(|w| w[0].distance(w[1])).sum()) {
            return Err(bad(name, "its line has no length"));
        }
        if let WeldShape::Butt { out, .. } = &weld.shape {
            if out.len() != path.len() {
                return Err(bad(name, "a direction out of the plates is missing"));
            }
            let mut steps = path.windows(2).zip(out).filter(|(w, _)| w[0] != w[1]);
            if !steps.all(|(w, out)| (w[1] - w[0]).cross(*out).length() > 0.0) {
                return Err(bad(name, "the direction out of the plates runs along it"));
            }
        }
    }
    Ok(())
}

pub(super) fn connector(
    structure: &Structure,
    name: &str,
    connector: &Connector,
) -> Result<(), AnalysisError> {
    ends(structure, name, &connector.ends, true)?;
    if connector.axes().is_none() || connector.at.is_some_and(|p| !p.is_finite()) {
        return Err(bad(name, "its axis or its place cannot be used"));
    }
    if connector.within.is_some_and(|r| !positive(r)) {
        return Err(bad(
            name,
            "the distance within which it holds must be above zero",
        ));
    }
    for motion in &connector.motions {
        match motion {
            Motion::Driven(by) if !by.is_finite() => {
                return Err(bad(name, "a motion it is driven by is no number"));
            }
            Motion::Elastic(k) if !(*k >= 0.0 && k.is_finite()) => {
                return Err(bad(name, "the stiffness must be zero or more"));
            }
            _ => {}
        }
    }
    if connector.motions.iter().all(|m| *m == Motion::Free) {
        return Err(bad(name, "it leaves every motion free"));
    }
    Ok(())
}

pub(super) fn strut(structure: &Structure, name: &str, strut: &Strut) -> Result<(), AnalysisError> {
    ends(structure, name, &strut.ends, false)?;
    if !positive(strut.stiffness) || !strut.tension.is_finite() {
        return Err(bad(name, "its stiffness must be above zero"));
    }
    Ok(())
}

pub(super) fn glue(name: &str, glue: &Glue) -> Result<(), AnalysisError> {
    let numbers = glue.stiffness.iter().chain(&glue.strength);
    if !numbers
        .chain(glue.toughness.iter().flatten())
        .all(|v| positive(*v))
    {
        return Err(bad(
            name,
            "stiffness, strength and toughness of the glue must be above zero",
        ));
    }
    if !(glue.friction >= 0.0 && glue.friction.is_finite()) {
        return Err(bad(name, "the friction must be zero or more"));
    }
    Ok(())
}

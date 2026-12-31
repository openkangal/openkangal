// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two equal forces against each other, on the line between the middles of
//! two sides (docs/design/analysis-options.md, "Loads"): together they have
//! no force and no moment, wherever the sides lie.

use crate::analysis::{Item, Load, Support, FORCE_PAIR};
use crate::analysis_structure::condition;
use crate::analysis_symbols::weighted_middle;
use crate::build::Shape;
use glam::DVec3;
use kangal_analysis::structure::{BodyFace, Load as Acting};
use kangal_analysis::{Action, AnalysisError};

/// The loads `item` stands for; none: it is another load. `face_of` finds the
/// face a support is on, and its solid.
pub(crate) fn loads<'s>(
    item: &Item<Load>,
    supports: &[Support],
    face_of: impl Fn(&Support) -> Option<(BodyFace, &'s Shape)>,
) -> Result<Vec<Acting>, AnalysisError> {
    let Load::Form(form) = item.what else {
        return Ok(Vec::new());
    };
    if form.of.id != FORCE_PAIR.id {
        return Ok(Vec::new());
    }
    let refused = |why: &str| condition(format!("{}: {why}", item.name));
    let mut all: Vec<(BodyFace, &Shape)> = Vec::new();
    for support in supports.iter().filter(|s| s.edge.is_none()) {
        all.extend(face_of(support).filter(|f| all.iter().all(|o| o.0 != f.0)));
    }
    let (first, others) = match all.split_first() {
        Some((first, others)) if !others.is_empty() => (std::slice::from_ref(first), others),
        _ => return Err(refused("it needs two sides, but stands on one face only")),
    };
    let middle = |side: &[(BodyFace, &Shape)]| {
        let own = side.iter().map(|(f, s)| weighted_middle(s, &[f.face]));
        let (sum, area) = own.fold((DVec3::ZERO, 0.0), |s, p| (s.0 + p.0, s.1 + p.1));
        sum / area
    };
    let between = middle(others) - middle(first);
    let along = between
        .try_normalize()
        .ok_or_else(|| refused("the middles of its two sides are one place: it has no line"))?;
    let force = along * form.settings.get("force");
    let push = |side: &[(BodyFace, &Shape)], force| Acting::Faces {
        action: Action::Force(force),
        faces: side.iter().map(|f| f.0).collect(),
    };
    Ok(vec![push(first, force), push(others, -force)])
}

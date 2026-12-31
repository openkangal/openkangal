// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the commands that make a feature of the analysed part from a result
//! share (docs/design/geometry-from-results.md).

use crate::analysis::Study;
use crate::analysis_source::Source;
use crate::command::Cx;
use crate::implicit::GridOrigin;
use crate::product::LinkKind;

/// The part that is analysed; products get no features.
pub(crate) fn part<'a>(cx: &'a Cx) -> Result<&'a Source, &'static str> {
    let source = cx.analysis.source.as_ref().ok_or("err_ana_design_closed")?;
    match source.link.kind {
        LinkKind::Part => Ok(source),
        _ => Err("err_ana_shape_part_only"),
    }
}

/// Which solution a feature came from.
pub(crate) fn origin(cx: &Cx, study: &Study) -> GridOrigin {
    let stamp = study.solution.as_ref().map(|s| s.stamp.clone());
    GridOrigin {
        document: cx.doc.state.name.clone(),
        study: study.name.clone(),
        stamp: stamp.unwrap_or_default(),
    }
}

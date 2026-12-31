// SPDX-License-Identifier: AGPL-3.0-or-later
//! Wall Outline in the core (docs/design/sheetmetal-steps.md).

use super::{kernel_failure, sheet_of, Sheet, SmOutline};
use crate::body::Failure;
use crate::build::Build;
use crate::doc::{Document, FeatureId};
use crate::naming::{FaceName, Role};
use crate::sketch::ElementId;
use kangal_kernel::sheet as ks;

/// The wall that the sketch faces takes its outline; the new side faces are
/// `Side` of the feature by the sketch element.
pub(super) fn outline(
    doc: &Document,
    built: &Build,
    before: &Sheet,
    id: FeatureId,
    x: &SmOutline,
) -> Result<Sheet, Failure> {
    let sketch = x.sketch.ok_or("err_sm_outline_no_sketch")?;
    let mut profile = crate::extrude::profile(doc, built, sketch)?;
    let mut names = before.names.clone();
    for region in &mut profile.regions {
        for src in &mut region.outer.src {
            let element = profile.elements.get(*src).copied();
            let element = element.unwrap_or(ElementId(0));
            names.edges.push(FaceName::new(id, Role::Side, element, 0));
            *src = ks::CORNER_SRC + names.edges.len() - 1;
        }
    }
    let made = ks::wall_outline(&before.part, &profile.plane, &profile.regions);
    let (part, solid, _) = made.map_err(kernel_failure)?;
    Ok(sheet_of(part, names, id, solid))
}

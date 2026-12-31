// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two builds of one document held against each other, to the last bit.

use crate::build::Build;

/// `Err` names what differs.
pub(crate) fn compare(a: &Build, b: &Build) -> Result<(), String> {
    let check = |name: &str, same: bool| {
        if same {
            Ok(())
        } else {
            Err(name.to_owned())
        }
    };
    check("errors", a.errors == b.errors)?;
    check("not_updated", a.not_updated == b.not_updated)?;
    check("details", a.details == b.details)?;
    check("members", a.members == b.members)?;
    check("absorbed", a.absorbed == b.absorbed)?;
    check(
        "planes",
        format!("{:?}", a.planes) == format!("{:?}", b.planes),
    )?;
    check("inputs", a.inputs == b.inputs)?;
    check("bodies", a.bodies == b.bodies)?;
    check("tools", a.tools == b.tools)?;
    check("not applied", a.not_applied == b.not_applied)?;
    check("refs", format!("{:?}", a.refs) == format!("{:?}", b.refs))?;
    check("shape count", a.shapes.len() == b.shapes.len())?;
    for (x, y) in a.shapes.iter().zip(&b.shapes) {
        check("shape body", x.feature == y.feature)?;
        check("face names", x.faces == y.faces)?;
        check("solid", x.solid == y.solid)?;
        check("mesh", format!("{:?}", *x.mesh) == format!("{:?}", *y.mesh))?;
    }
    Ok(())
}

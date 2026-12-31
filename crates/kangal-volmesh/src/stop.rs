// SPDX-License-Identifier: AGPL-3.0-or-later
//! Work of the kernel inside the mesher ends when the user presses Cancel.

use crate::{MeshError, MeshOptions};
use kangal_geom::brep::Solid;
use kangal_geom::geom::Mesh;
use kangal_geom::interrupt;
use std::sync::Arc;

/// Runs `f`, a long piece of work of the kernel that asks
/// [`kangal_geom::interrupt`] now and then.
pub(crate) fn stoppable<T>(opts: &MeshOptions, f: impl FnOnce() -> T) -> Result<T, MeshError> {
    let Some(stop) = opts.stop else {
        return Ok(f());
    };
    interrupt::run(Some(Arc::new(stop)), f).map_err(|_| MeshError::Stopped)
}

/// The triangles `solid` is shown with; those of a face seen before are kept.
pub(crate) fn triangles_of(solid: &Solid, opts: &MeshOptions) -> Result<Mesh, MeshError> {
    let made = stoppable(opts, || kangal_geom::tess::tessellate(solid))?;
    if made.tris.is_empty() {
        return Err(MeshError::Surface("the solid has no faces".into()));
    }
    Ok(made)
}

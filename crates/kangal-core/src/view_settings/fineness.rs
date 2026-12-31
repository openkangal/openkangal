// SPDX-License-Identifier: AGPL-3.0-or-later
//! How finely round shapes are drawn at the present zoom (docs/design/
//! view-display.md §7, "Smooth by itself"): the one rule of the 3D view,
//! of sketches and drawings, and of the pictures an agent takes.
//!
//! The steps of the setting are distances on the screen. A distance on the
//! screen is one on the part, by the zoom; it is taken in steps of two, and
//! a mesh a little finer than needed stays, so that a small change of the
//! zoom makes nothing new.

use super::{Accuracy, ViewSettings};
use crate::build::Shape;
use glam::DVec3;
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::{Mesh, Tri};
use kangal_kernel::tess::tessellate_with;
use kangal_kernel::tess_drawn::tessellate_drawn;
use kangal_kernel::tess_within::own_error;
use std::borrow::Cow;

/// How much finer than needed a mesh may be before a coarser one is made.
const SPARE: f64 = 8.0;

/// How the mesh a body is drawn with is made.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fineness {
    /// The mesh of the update.
    Own,
    /// So many facets around a full circle.
    Facets(usize),
    /// Nowhere further from the exact shape than this, mm.
    Within(f64),
}

impl Accuracy {
    /// How far the drawn shape may stand off the exact one on the screen,
    /// pixels. `None`: the setting does not go by the screen.
    pub fn pixels(self) -> Option<f64> {
        match self {
            Accuracy::Automatic => Some(1.0 / 3.0),
            Accuracy::Fine => Some(1.0 / 6.0),
            Accuracy::Finest => Some(1.0 / 12.0),
            Accuracy::Standard | Accuracy::BySize | Accuracy::Fixed => None,
        }
    }
}

impl ViewSettings {
    /// How a body is to be drawn where a millimetre of it is `px_per_mm`
    /// pixels long. `now`: how it is drawn; it stays where that is still
    /// right.
    pub fn fineness(&self, px_per_mm: f64, now: Option<Fineness>) -> Fineness {
        let Some(pixels) = self.accuracy.pixels() else {
            return match self.accuracy {
                Accuracy::BySize => Fineness::Facets(self.facets as usize),
                Accuracy::Fixed => Fineness::Within(self.sag),
                _ => Fineness::Own,
            };
        };
        let needed = pixels / px_per_mm;
        if !needed.is_finite() || needed <= 0.0 {
            return Fineness::Own;
        }
        match now {
            Some(Fineness::Within(sag)) if sag <= needed && sag * SPARE >= needed => {
                Fineness::Within(sag)
            }
            _ => Fineness::Within(needed.log2().floor().exp2()),
        }
    }

    /// How far a drawn curve (of a sketch, a drawing, a graph) may stand
    /// off the exact one, mm. Curves cost little: where the setting does
    /// not go by the screen they keep within a pixel, or within the
    /// distance set.
    pub fn curve_sag(&self, px_per_mm: f64) -> f64 {
        let pixel = 1.0 / px_per_mm.max(1e-12);
        match self.accuracy {
            Accuracy::Fixed => self.sag.min(pixel),
            a => a.pixels().unwrap_or(1.0) * pixel,
        }
    }

    /// [`Self::curve_sag`] on the screen itself, in pixels.
    pub fn curve_pixels(&self) -> f64 {
        self.accuracy.pixels().unwrap_or(1.0)
    }
}

/// What was made to draw a body with.
pub enum Drawn {
    /// Its own mesh is as fine as asked.
    Own,
    /// This one, and how far it stands off (more than asked where that
    /// takes too many triangles).
    Made(Mesh, f64),
}

/// The mesh to draw `solid` with, whose own mesh is `own`; of about `most`
/// triangles at the most. `None`: the solid is not what the mesh shows (a
/// texture), and there is no other mesh of it.
pub fn drawn(solid: &Solid, own: &Mesh, how: Fineness, most: usize) -> Option<Drawn> {
    let own = Own {
        count: own.tris.len(),
        bounds: &|| own.bounds(),
        tri: &|i| own.tris[i],
        whole: &|| Cow::Borrowed(own),
    };
    made(solid, &own, how, most)
}

/// [`drawn`] for a shape where it was made: its mesh is only looked at, and
/// not made whole.
pub fn drawn_shape(shape: &Shape, how: Fineness, most: usize) -> Option<Drawn> {
    let own = Own {
        count: shape.mesh.count(),
        bounds: &|| shape.mesh.bounds(),
        tri: &|i| shape.mesh.tri(i),
        whole: &|| shape.mesh.lent(),
    };
    made(&shape.solid, &own, how, most)
}

/// The mesh a body has, as far as it is asked for.
struct Own<'a> {
    count: usize,
    bounds: &'a dyn Fn() -> Option<(DVec3, DVec3)>,
    tri: &'a dyn Fn(usize) -> Tri,
    whole: &'a dyn Fn() -> Cow<'a, Mesh>,
}

fn made(solid: &Solid, own: &Own, how: Fineness, most: usize) -> Option<Drawn> {
    let sag = match how {
        Fineness::Own => return Some(Drawn::Own),
        Fineness::Facets(n) => {
            return shows(solid, own).then(|| Drawn::Made(tessellate_with(solid, n), 0.0));
        }
        Fineness::Within(sag) => sag,
    };
    // A mesh from a file: what there is, or less of it.
    if solid.faces.is_empty() && solid.edges.is_empty() && own.count > 0 {
        return Some(of_a_file(own, sag));
    }
    let error = own_error(solid);
    let coarser = sag > COARSER * error && own.count > SMALL;
    if error <= sag && !coarser && own.count <= HEAVY {
        return Some(Drawn::Own);
    }
    if !shows(solid, own) {
        return None;
    }
    let made = tessellate_drawn(solid, sag, most);
    if error <= sag && !coarser && 2 * made.mesh.tris.len() > own.count {
        return Some(Drawn::Own);
    }
    Some(Drawn::Made(made.mesh, made.sag))
}

/// A mesh from a file is not made coarser within less than this share of the
/// length of its box: it would save next to nothing.
const LEAST: f64 = 1.0 / 4000.0;

fn of_a_file(own: &Own, sag: f64) -> Drawn {
    let size = (own.bounds)().map_or(0.0, |(lo, hi)| (hi - lo).length());
    if own.count <= SMALL || sag < LEAST * size {
        return Drawn::Own;
    }
    match crate::mesh_tools::coarser(&(own.whole)(), sag) {
        Some((mesh, far)) => Drawn::Made(mesh, far),
        None => Drawn::Own,
    }
}

/// A body so small on the screen that its own mesh is this many times finer
/// than needed is drawn with fewer triangles...
const COARSER: f64 = 6.0;
/// ...if it has more than this many.
const SMALL: usize = 2_000;
/// A body of more triangles than this is drawn with a mesh made for the
/// screen, whatever its own one stands off.
///
/// Decision: that is said by its largest round. The mesh of the update cuts
/// every turn alike: a bladed wheel 400 mm wide has its million triangles in
/// fillets of a millimetre, a hundred times finer than any screen shows, and
/// is no finer than needed at its rim.
const HEAVY: usize = 50_000;

/// Whether [`drawn`] could give anything but the own mesh of a body whose
/// box has the diagonal `size` and whose own mesh has `triangles`: told
/// without looking at its faces.
pub fn worth_a_look(how: Fineness, size: f64, triangles: usize) -> bool {
    match how {
        Fineness::Own => false,
        Fineness::Facets(_) => true,
        // An arc of the 64th part of a turn no longer than the box has a
        // radius of about ten times the box at the most.
        Fineness::Within(sag) => sag < 0.012 * size || triangles > SMALL,
    }
}

/// Whether `mesh` is a mesh of `solid`, and not what a texture or a file
/// made of it: its corners lie on the faces they name.
fn shows(solid: &Solid, mesh: &Own) -> bool {
    if mesh.count == 0 {
        return solid.faces.is_empty() && !solid.edges.is_empty();
    }
    const LOOKED_AT: usize = 150;
    let Some((lo, hi)) = (mesh.bounds)() else {
        return false;
    };
    let near = (1e-4 * (hi - lo).length()).max(0.01);
    let step = (mesh.count / LOOKED_AT).max(1);
    let (mut all, mut on) = (0, 0);
    for t in (0..mesh.count).step_by(step).map(mesh.tri) {
        all += 1;
        let face = solid.faces.get(t.face as usize);
        on += usize::from(face.is_some_and(|f| {
            let s = &f.surface;
            t.p.iter()
                .all(|&p| s.eval(s.project(p)).distance(p) <= near)
        }));
    }
    on * 20 >= all * 19
}

#[cfg(test)]
#[path = "fineness_tests.rs"]
mod tests;

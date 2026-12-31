// SPDX-License-Identifier: AGPL-3.0-or-later
//! The filled cut of a section (docs/design/view-display.md, "Live section").
//!
//! Decision: the cut is a face in the plane, with the depth of the plane,
//! seen from the side taken away and from no other. The inside of the far
//! wall used to stand for it, at the depth of that wall: edges and skins
//! between the plane and the wall came through it, two parts that touch
//! fought for the same depth while the view turned, and where thin walls of a
//! coarse mesh crossed the inside showed as a cut from every side.
//!
//! Where a body has material at the plane is counted body by body in the
//! stencil: every wall behind the plane that a line of sight leaves the body
//! through counts one up, every wall it enters through one down. What is left
//! is how often it was inside at the plane. That needs no loops to be closed.

use super::pipelines::Pipelines;
use super::*;
use std::ops::Range;

/// The stencil of a sample no fill is on and nothing is counted at. Its
/// highest bit says that no fill is there yet, so of parts that overlap the
/// first one is seen, in every frame; the rest counts about the middle.
pub(super) const FREE: u32 = 0xC0;
/// The bits that count.
pub(super) const COUNT: u32 = 0x7F;

/// What the cut of one body is drawn with, all but its walls vertices of
/// [`Frame::fills`].
#[derive(Clone, Debug, PartialEq)]
pub struct Fill {
    /// The walls are in the preview, not among the faces.
    pub preview: bool,
    /// The closed walls of the body, vertices of that buffer.
    pub walls: Range<usize>,
    /// The parts of the planes the cut can lie in.
    pub faces: Range<usize>,
    /// A box about the body.
    pub around: Range<usize>,
}

/// The fills of the bodies of a frame.
#[derive(Clone, Debug, Default)]
pub struct Fills {
    pub vertices: Arc<Vec<MeshVertex>>,
    pub bodies: Arc<Vec<Fill>>,
}

/// The twelve triangles of a box.
pub fn box_triangles([lo, hi]: [glam::Vec3; 2]) -> impl Iterator<Item = glam::Vec3> {
    let corner = move |k: usize| {
        glam::Vec3::new(
            if k & 1 == 0 { lo.x } else { hi.x },
            if k & 2 == 0 { lo.y } else { hi.y },
            if k & 4 == 0 { lo.z } else { hi.z },
        )
    };
    const SIDES: [[usize; 4]; 6] = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    SIDES
        .into_iter()
        .flat_map(|[a, b, c, d]| [a, b, c, a, c, d])
        .map(corner)
}

impl Resources {
    /// Draws the fills of the bodies among the faces, or of the preview.
    pub(super) fn draw_fills(&self, pass: &mut wgpu::RenderPass, frame: &Frame, preview: bool) {
        let p: &Pipelines = &self.pipelines;
        let Some(cut) = &p.cut else {
            return;
        };
        let draw = |pass: &mut wgpu::RenderPass, of: &Cached<MeshVertex>, run: &Range<usize>| {
            let runs = vec![run.clone()];
            for (buffer, runs) in of.only(Some(&runs)).buffers() {
                pass.set_vertex_buffer(0, buffer.slice(..));
                for run in runs {
                    pass.draw(run, 0..1);
                }
            }
        };
        pass.set_stencil_reference(FREE);
        let walls = if preview { &self.preview } else { &self.faces };
        for fill in frame.fills.bodies.iter().filter(|f| f.preview == preview) {
            pass.set_pipeline(&cut.count);
            draw(pass, walls, &fill.walls);
            pass.set_pipeline(&cut.fill);
            draw(pass, &self.fills, &fill.faces);
            pass.set_pipeline(&cut.forget);
            draw(pass, &self.fills, &fill.around);
        }
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! The live section in a picture without a window (docs/design/
//! view-display.md, "Live section"): what the planes take is left out, and
//! cut material is filled.

use super::{cover, fine, Canvas, ASKS, FINE};
use crate::render::Frame;
use kangal_core::kernel::geom::{Mesh, Ray};
use kangal_core::kernel::interrupt;
use kangal_core::view_settings::{Keep, Section};
use kangal_core::DVec3;

/// The section a picture is cut with, and where its pixels lie in the model.
pub(super) struct Opened {
    section: Section,
    frame: Frame,
    /// A thousandth of a pixel, mm: a face in the plane itself stays.
    slack: f64,
}

/// From here a line of sight starts, mm before the origin.
const EYE: f64 = 1e7;

/// The nearest triangle of a body at a pixel.
#[derive(Clone, Copy)]
struct Near {
    depth: f32,
    /// The face, when it is seen from behind.
    far_face: Option<u32>,
}

const NOTHING: Near = Near {
    depth: f32::NEG_INFINITY,
    far_face: None,
};

impl Opened {
    pub fn new(section: Section, frame: &Frame) -> Option<Opened> {
        section.cuts().then(|| Opened {
            section,
            frame: frame.clone(),
            slack: 1e-3 / frame.scale,
        })
    }

    /// The point of the model at a place of the canvas.
    fn at(&self, [x, y]: [f64; 2], z: f64) -> DVec3 {
        let fine = FINE as f64;
        self.frame.at_pixel(x / fine, y / fine) + self.frame.forward * z
    }

    /// Is this place left? One within `more` mm of it is too.
    pub fn keeps(&self, at: [f64; 2], z: f64, more: f64) -> bool {
        self.section.keeps(self.at(at, z), self.slack + more)
    }

    /// Where the line of sight that ends at depth `z` came into what is
    /// left; `None`: it was never outside.
    fn entry(&self, at: [f64; 2], z: f64) -> Option<f64> {
        let ray = Ray {
            origin: self.at(at, EYE),
            dir: -self.frame.forward,
        };
        let spans = self.section.spans(&ray).into_iter();
        let ends = EYE - z;
        let own = |[a, b]: &[f64; 2]| (a - self.slack..=b + self.slack).contains(&ends);
        let [a, _] = spans.rev().find(own)?;
        (a > 0.0).then_some(EYE - a)
    }

    /// Does the section leave `mesh` as it is?
    fn spares(&self, mesh: &Mesh) -> bool {
        // Of a corner cut out the corners of the box say nothing.
        let Some((lo, hi)) = mesh.bounds().filter(|_| self.section.keep == Keep::Common) else {
            return false;
        };
        (0..8).all(|i| {
            let side = |k: usize| if (i >> k) & 1 == 1 { hi[k] } else { lo[k] };
            let corner = DVec3::new(side(0), side(1), side(2));
            self.section.keeps(corner, 0.0)
        })
    }
}

/// Fills the cut of closed bodies: where the nearest triangle left of a body
/// is seen from behind, the line of sight came in through the plane.
#[derive(Default)]
pub(super) struct Filler {
    near: Vec<Near>,
}

impl Filler {
    pub fn fill(
        &mut self,
        canvas: &mut Canvas,
        mesh: &Mesh,
        look: &dyn Fn(u32) -> ([f64; 3], f64),
    ) {
        let Some(opened) = canvas.opened.take() else {
            return;
        };
        if opened.section.caps && !opened.spares(mesh) {
            self.find(canvas.n, &opened, mesh);
            self.draw(canvas, &opened, look);
        }
        canvas.opened = Some(opened);
    }

    fn find(&mut self, n: usize, opened: &Opened, mesh: &Mesh) {
        self.near.clear();
        self.near.resize(n * n, NOTHING);
        let slack = opened.slack as f32;
        for (i, t) in mesh.tris.iter().enumerate() {
            if i % ASKS == 0 {
                interrupt::stopped();
            }
            let is_far = t.normal.dot(opened.frame.forward) < 0.0;
            let q = t.p.map(|p| fine(&opened.frame, p));
            cover(n, q, |at, place, _, z| {
                if !opened.keeps(place, z, 0.0) {
                    return;
                }
                let (near, depth) = (&mut self.near[at], z as f32);
                // On the rim both sides are as near: the front one counts.
                if is_far && depth > near.depth + slack {
                    *near = Near {
                        depth,
                        far_face: Some(t.face),
                    };
                } else if !is_far && depth >= near.depth - slack {
                    *near = Near {
                        depth,
                        far_face: None,
                    };
                }
            });
        }
    }

    fn draw(&self, canvas: &mut Canvas, opened: &Opened, look: &dyn Fn(u32) -> ([f64; 3], f64)) {
        for (at, near) in self.near.iter().enumerate() {
            let Some(face) = near.far_face else { continue };
            let (x, y) = (at % canvas.n, at / canvas.n);
            let (colour, share) = look(face);
            // What is seen through is cut and not filled.
            if share < 1.0 {
                continue;
            }
            let place = [x as f64 + 0.5, y as f64 + 0.5];
            let entry = opened.entry(place, f64::from(near.depth));
            let Some(z) = entry.filter(|z| *z > canvas.depth[at]) else {
                continue;
            };
            let colour = opened.section.cap.map_or(colour, |c| c.map(f64::from));
            let is_line = opened.section.hatch && (x + y) % (9 * FINE) < FINE;
            canvas.mix(at, colour.map(|c| if is_line { 0.7 * c } else { c }), 1.0);
            canvas.depth[at] = z;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{canvas, BODY};
    use crate::look::Look;
    use kangal_core::session::Session;
    use kangal_core::sketch::SketchEntity;
    use kangal_core::view_settings::{Cut, Section};
    use kangal_core::{DVec2, DVec3};

    /// A round disc on the xy plane, and how high it is.
    fn disc() -> (Session, f64) {
        let mut s = Session::new();
        s.run("sketch");
        let xy = s.cx.doc.state.features[0].id;
        s.click(xy, false);
        let sketch = s.cx.active_sketch.expect("a sketch");
        let circle = SketchEntity::Circle {
            center: DVec2::ZERO,
            radius: 30.0,
        };
        s.cx.doc.sketch_mut(sketch).expect("the sketch").add(circle);
        s.run("exit_sketch");
        s.run("pad");
        s.ok();
        let (lo, hi) = s.cx.build.shapes[0].mesh.bounds().expect("a disc");
        assert!(lo.z.abs() < 1e-9 && hi.z > 1.0);
        (s, hi.z)
    }

    /// Depth and colour in the middle of the view from above.
    fn middle(s: &Session, whole: bool) -> (f64, [f32; 3]) {
        let look = Look {
            whole,
            ..Look::from("top")
        };
        let c = canvas(s, look, 100).expect("a picture");
        let at = 100 * c.n + 100;
        (c.depth[at], c.colour[at])
    }

    #[test]
    fn a_disc_cut_half_way_shows_the_filled_cut() {
        let (mut s, high) = disc();
        let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-3, "{a} vs {b}");
        near(middle(&s, false).0, high);
        let mut section = Section {
            on: true,
            hatch: false,
            ..Section::default()
        };
        section.cuts[0] = Cut::new(DVec3::Z * (0.5 * high), DVec3::Z).expect("a plane");
        s.cx.view.section = section;
        let (depth, colour) = middle(&s, false);
        near(depth, 0.5 * high);
        assert_eq!(colour, BODY.map(|c| c as f32));
        near(middle(&s, true).0, high);
        // Not filled one looks onto the bottom from within.
        s.cx.view.section.caps = false;
        near(middle(&s, false).0, 0.0);
        // The other side is kept: the disc is whole from above.
        s.cx.view.section.caps = true;
        s.cx.view.section.cuts[0].flip = true;
        near(middle(&s, false).0, high);
    }
}

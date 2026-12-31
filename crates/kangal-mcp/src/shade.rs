// SPDX-License-Identifier: AGPL-3.0-or-later
//! A shaded picture of the model without a window (`render_shaded`): the
//! faces in their colours with the light at the viewer's shoulder, sharp edges
//! and visible sketches over them, computed on the processor into a PNG. It
//! has the framing of the wireframe picture (`render`), so that a pixel of
//! either can be given to `pick_point`.

mod cut;

use crate::look::Look;
use crate::render::{collect, Frame, Lines};
use flate2::write::ZlibEncoder;
use kangal_core::build::Shape;
use kangal_core::command::Shaded;
use kangal_core::face_layers::{layers, pixels_back};
use kangal_core::graphics::FaceLook;
use kangal_core::kernel::brep::{BodyKind, Solid};
use kangal_core::kernel::geom::{Exact, Mesh};
use kangal_core::kernel::interrupt;
use kangal_core::kernel::shading::{crease_normals, mean_normals, shading_normals};
use kangal_core::kernel::tess::tessellate;
use kangal_core::session::Session;
use kangal_core::view_settings::{drawn, drawn_shape, outline, worth_a_look, Drawn};
use kangal_core::DVec3;
use std::borrow::Cow;
use std::io::Write;
use std::sync::Arc;

/// The widest picture, pixels.
pub const MAX_SIZE: u32 = 2048;
/// Pixels computed for each one of the picture, along each side: their mean
/// is its colour.
const FINE: usize = 2;
/// After so many triangles or lines it is asked whether to stop.
const ASKS: usize = 256;

const BODY: [f64; 3] = [172.0, 184.0, 200.0];
const PREVIEW: [f64; 3] = [70.0, 160.0, 225.0];
const EDGE: [f64; 3] = [32.0, 34.0, 38.0];
const SKETCH: [f64; 3] = [32.0, 96.0, 192.0];
const ACTIVE: [f64; 3] = [224.0, 112.0, 0.0];

struct Canvas {
    n: usize,
    colour: Vec<[f32; 3]>,
    /// Along the view, larger is nearer.
    depth: Vec<f64>,
    /// Cut open by the section of the view.
    opened: Option<cut::Opened>,
}

/// A point on the canvas: pixels and depth.
type Px = (f64, f64, f64);

/// The pixels of a side of `n` that `values` reach over.
fn range(n: usize, values: [f64; 3]) -> Option<(usize, usize)> {
    let lo = values.into_iter().fold(f64::INFINITY, f64::min);
    let hi = values.into_iter().fold(f64::NEG_INFINITY, f64::max);
    let max = n as f64 - 1.0;
    let (lo, hi) = (lo.floor().max(0.0), hi.ceil().min(max));
    (lo <= hi).then_some((lo as usize, hi as usize))
}

/// Calls `f` for every pixel of a canvas `n` wide that triangle `q` covers:
/// with its number, its middle, the shares of the corners and the depth.
fn cover(n: usize, q: [Px; 3], mut f: impl FnMut(usize, [f64; 2], [f64; 3], f64)) {
    let area = (q[1].0 - q[0].0) * (q[2].1 - q[0].1) - (q[2].0 - q[0].0) * (q[1].1 - q[0].1);
    if !area.is_finite() || area.abs() < 1e-12 {
        return;
    }
    let (Some((x0, x1)), Some((y0, y1))) = (range(n, q.map(|p| p.0)), range(n, q.map(|p| p.1)))
    else {
        return;
    };
    for y in y0..=y1 {
        for x in x0..=x1 {
            let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
            let w = |a: usize, b: usize| {
                ((q[b].0 - q[a].0) * (py - q[a].1) - (px - q[a].0) * (q[b].1 - q[a].1)) / area
            };
            let w = [w(1, 2), w(2, 0), w(0, 1)];
            if w.iter().any(|w| *w < -1e-9) {
                continue;
            }
            let z = w[0] * q[0].2 + w[1] * q[1].2 + w[2] * q[2].2;
            f(y * n + x, [px, py], w, z);
        }
    }
}

impl Canvas {
    fn new(n: usize, background: [f32; 3]) -> Canvas {
        Canvas {
            n,
            colour: vec![background; n * n],
            depth: vec![f64::NEG_INFINITY; n * n],
            opened: None,
        }
    }

    /// One triangle, as bright at its corners as `bright` says and evenly
    /// between them; `share` of its colour covers what is behind it, and one
    /// that is seen through hides nothing.
    fn triangle(&mut self, q: [Px; 3], colour: [f64; 3], bright: [f64; 3], share: f64) {
        self.blend(q, bright.map(|by| colour.map(|c| c * by)), share);
    }

    /// The same with a colour for each corner.
    fn blend(&mut self, q: [Px; 3], lit: [[f64; 3]; 3], share: f64) {
        cover(self.n, q, |at, place, w, z| {
            let is_left = |o: &cut::Opened| o.keeps(place, z, 0.0);
            if z > self.depth[at] && self.opened.as_ref().is_none_or(is_left) {
                let of = |i: usize| (0..3).map(|k| w[k] * lit[k][i]).sum::<f64>();
                self.mix(at, [of(0), of(1), of(2)], share);
                if share >= 1.0 {
                    self.depth[at] = z;
                }
            }
        });
    }

    fn mix(&mut self, at: usize, colour: [f64; 3], share: f64) {
        for (now, new) in self.colour[at].iter_mut().zip(colour) {
            *now = (f64::from(*now) * (1.0 - share) + new * share) as f32;
        }
    }

    /// A line `FINE` pixels wide, where nothing nearer than `slack` covers it;
    /// one that is `cut` only where the section leaves something.
    fn line(&mut self, [a, b]: [Px; 2], colour: [f64; 3], slack: f64, cut: bool) {
        let steps = (b.0 - a.0).hypot(b.1 - a.1).ceil();
        if !steps.is_finite() || steps > 1e6 {
            return;
        }
        let steps = steps.max(1.0);
        for i in 0..=steps as usize {
            let t = i as f64 / steps;
            let (x, y) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            let z = a.2 + (b.2 - a.2) * t;
            let opened = self.opened.as_ref().filter(|_| cut);
            if opened.is_some_and(|o| !o.keeps([x, y], z, slack)) {
                continue;
            }
            for dy in 0..FINE {
                for dx in 0..FINE {
                    let (x, y) = (x + dx as f64 - 0.5, y + dy as f64 - 0.5);
                    if x < 0.0 || y < 0.0 || x >= self.n as f64 || y >= self.n as f64 {
                        continue;
                    }
                    let at = y as usize * self.n + x as usize;
                    if z + slack >= self.depth[at] {
                        self.mix(at, colour, 1.0);
                    }
                }
            }
        }
    }

    /// The picture: the mean of the fine pixels, row by row as RGB.
    fn rgb(&self) -> Vec<u8> {
        let size = self.n / FINE;
        let mut out = Vec::with_capacity(size * size * 3);
        let share = 1.0 / (FINE * FINE) as f32;
        for y in 0..size {
            for x in 0..size {
                let mut sum = [0.0f32; 3];
                for dy in 0..FINE {
                    for dx in 0..FINE {
                        let c = self.colour[(y * FINE + dy) * self.n + x * FINE + dx];
                        for (s, c) in sum.iter_mut().zip(c) {
                            *s += c * share;
                        }
                    }
                }
                out.extend(sum.map(|v| v.round().clamp(0.0, 255.0) as u8));
            }
        }
        out
    }
}

/// How bright a face is whose normal is `n`: the light comes from the viewer,
/// a little from above and the left; both sides are lit.
fn light(frame: &Frame, n: DVec3) -> f64 {
    let from = (frame.forward + 0.6 * frame.up - 0.4 * frame.right).normalize();
    0.35 + 0.65 * n.dot(from).abs()
}

/// The triangles of one body at the most.
const MOST: usize = 400_000;

/// A mesh with the normals it is lit with.
type Lit<'a> = (Cow<'a, Mesh>, Vec<[DVec3; 3]>);

/// The meshes to draw `shapes` with, by the rule of the 3D view at the size
/// of the picture (`ViewSettings::fineness`); one for all places of a part.
fn meshes<'a>(s: &Session, frame: &Frame, shapes: &[&'a Shape]) -> Vec<Lit<'a>> {
    let how = s.cx.view.fineness(frame.scale, None);
    // With their normals: every vertex of a free-form face is asked for its own.
    let mut made: Vec<(&Shape, Option<(Mesh, Vec<[DVec3; 3]>)>)> = Vec::new();
    let mut finer = |shape: &'a Shape| -> Option<Lit<'a>> {
        // A mesh from a file and an implicit result have no other triangles.
        let implicit = || kangal_core::implicit::made_of(&s.cx.build, shape.feature).is_some();
        // A curve has no triangles to measure: it is looked at.
        let size = (shape.mesh.bounds()).map_or(f64::INFINITY, |(lo, hi)| (hi - lo).length());
        if !worth_a_look(how, size, shape.mesh.count()) || shape.is_mesh() || implicit() {
            return None;
        }
        let (base, at) = shape.base();
        if !made.iter().any(|(b, _)| Shape::ptr_eq(b, base)) {
            let mesh = match drawn_shape(base, how, MOST) {
                Some(Drawn::Made(mesh, _)) => Some(mesh),
                Some(Drawn::Own) | None => None,
            };
            let lit = mesh.map(|m| {
                let normals = shading_normals(&base.solid, &m);
                (m, normals)
            });
            made.push((base, lit));
        }
        let (_, lit) = made.iter().find(|(b, _)| Shape::ptr_eq(b, base))?;
        let (mesh, normals) = lit.as_ref()?;
        Some(match at {
            None => (Cow::Owned(mesh.clone()), normals.clone()),
            Some(t) => {
                let turned = normals.iter().map(|n| n.map(|n| t.direction(n)));
                (Cow::Owned(mesh.moved(t)), turned.collect())
            }
        })
    };
    (shapes.iter())
        .map(|&shape| {
            if let Some(lit) = finer(shape) {
                return lit;
            }
            let mesh = shape.mesh.lent();
            let normals = match shape.is_mesh() {
                true => crease_normals(&mesh.tris.iter().map(|t| t.p).collect::<Vec<_>>()),
                false => shading_normals(&shape.solid, &mesh),
            };
            (mesh, normals)
        })
        .collect()
}

/// The meshes of a preview: finer ones of the solids it keeps, else itself.
fn preview_meshes<'a>(s: &Session, frame: &Frame, preview: &'a Mesh) -> Vec<Lit<'a>> {
    let how = s.cx.view.fineness(frame.scale, None);
    let finer = |solid: &Solid| {
        let own = tessellate(solid);
        let mesh = match drawn(solid, &own, how, MOST) {
            Some(Drawn::Made(mesh, _)) => mesh,
            Some(Drawn::Own) | None => own,
        };
        let normals = shading_normals(solid, &mesh);
        (mesh, normals)
    };
    if preview.exact.is_empty() {
        return vec![(Cow::Borrowed(preview), mean_normals(preview))];
    }
    // One for all places of a solid.
    let mut made: Vec<(&Arc<Solid>, Mesh, Vec<[DVec3; 3]>)> = Vec::new();
    let mut out = Vec::with_capacity(preview.exact.len());
    for Exact { solid, at } in &preview.exact {
        let k = match made.iter().position(|(s, ..)| Arc::ptr_eq(s, solid)) {
            Some(k) => k,
            None => {
                let (mesh, normals) = finer(solid);
                made.push((solid, mesh, normals));
                made.len() - 1
            }
        };
        let (_, mesh, normals) = &made[k];
        let turned = normals.iter().map(|n| n.map(|n| at.direction(n)));
        out.push((Cow::Owned(mesh.moved(at)), turned.collect()));
    }
    out
}

fn faces(
    canvas: &mut Canvas,
    frame: &Frame,
    (mesh, normals): (&Mesh, &[[DVec3; 3]]),
    look: &dyn Fn(u32) -> ([f64; 3], f64),
    solid: bool,
    layer: u8,
) {
    for (i, (t, normals)) in mesh.tris.iter().zip(normals).enumerate() {
        if i % ASKS == 0 {
            interrupt::stopped();
        }
        let (colour, share) = look(t.face);
        if (share >= 1.0) != solid {
            continue;
        }
        // Of faces that coincide the one made later is seen.
        let facing = t.normal.dot(frame.forward).abs();
        let falls = (1.0 - facing * facing).max(0.0).sqrt() / facing.max(1e-6);
        let back = pixels_back(layer, falls) / frame.scale;
        let q =
            t.p.map(|p| fine(frame, p))
                .map(|(x, y, z)| (x, y, z - back));
        canvas.triangle(q, colour, normals.map(|n| light(frame, n)), share);
    }
}

/// The triangles of a command's picture (a result of an analysis, a draft
/// analysis) in the colours of their corners, over what lies in their place.
fn coloured(canvas: &mut Canvas, frame: &Frame, shaded: &[Shaded], share: f64) {
    let bare: Vec<[DVec3; 3]> = shaded.iter().map(|(corners, _)| *corners).collect();
    let nearer = 0.5 / frame.scale;
    for (i, ((corners, colours), normals)) in shaded.iter().zip(crease_normals(&bare)).enumerate() {
        if i % ASKS == 0 {
            interrupt::stopped();
        }
        let q = corners
            .map(|p| fine(frame, p))
            .map(|(x, y, z)| (x, y, z + nearer));
        let mut corner = 0;
        let lit = normals.map(|n| {
            let bright = light(frame, n);
            corner += 1;
            colours[corner - 1].map(|c| f64::from(c) * bright)
        });
        canvas.blend(q, lit, share);
    }
}

fn fine(frame: &Frame, p: DVec3) -> Px {
    let (x, y) = frame.to_px(p);
    (x * FINE as f64, y * FINE as f64, p.dot(frame.forward))
}

/// The model seen along `view` as a PNG, `size` pixels square.
pub fn png<'a>(s: &Session, look: impl Into<Look<'a>>, size: u32) -> Result<Vec<u8>, String> {
    let size = size.clamp(64, MAX_SIZE);
    encode([size; 2], &canvas(s, look, size)?.rgb())
}

fn canvas<'a>(s: &Session, look: impl Into<Look<'a>>, size: u32) -> Result<Canvas, String> {
    let look: Look = look.into();
    let section = Some(s.cx.view.section).filter(|_| !look.whole);
    let lines = collect(s);
    let shown = s.visible();
    let background = match s.space_swapped() {
        true => [201.0, 224.0, 208.0],
        false => [255.0, 255.0, 255.0],
    };
    // First, whether there is a picture: a large one takes 300 MB.
    let frame =
        Frame::of(s, &lines, look, size)?.ok_or_else(|| crate::render::nothing_to_show(s))?;
    let mut canvas = Canvas::new(size as usize * FINE, background);
    canvas.opened = section.and_then(|cut| cut::Opened::new(cut, &frame));
    let looks = |i: usize| {
        let looks = shown.solid_looks.get(i);
        move |face: u32| {
            let look = looks.and_then(|l| l.get(face as usize).or(l.first()));
            let look = look.copied().unwrap_or(FaceLook::DEFAULT);
            let colour = look.color.or(look.material);
            let colour = colour.map_or(BODY, |c| c.map(f64::from));
            (colour, f64::from(look.opacity.min(100)) / 100.0)
        }
    };
    let drawn = meshes(s, &frame, &shown.solids);
    let layers = layers(&s.cx.doc, &shown.solids);
    for solid in [true, false] {
        for (i, (mesh, normals)) in drawn.iter().enumerate() {
            let mesh = (&**mesh, normals.as_slice());
            faces(&mut canvas, &frame, mesh, &looks(i), solid, layers[i]);
        }
        if solid && canvas.opened.is_some() {
            let mut filler = cut::Filler::default();
            for (i, (mesh, _)) in drawn.iter().enumerate() {
                if matches!(shown.solids[i].solid.kind(), None | Some(BodyKind::Solid)) {
                    filler.fill(&mut canvas, mesh, &looks(i));
                }
            }
        }
    }
    let shaded = s.overlay().shaded;
    if s.preview_colours().is_some() {
        coloured(&mut canvas, &frame, &shaded, 1.0);
    } else if let Some(preview) = shown.preview {
        let look = |_| (PREVIEW, 0.55);
        for (mesh, normals) in &preview_meshes(s, &frame, preview) {
            faces(&mut canvas, &frame, (mesh, normals), &look, false, 0);
        }
    }
    if s.preview_colours().is_none() {
        coloured(&mut canvas, &frame, &shaded, 0.8);
    }
    // The edges of the triangles drawn, not those `lines` has: they follow
    // the round shapes as finely.
    let edges = drawn.iter().flat_map(|(mesh, _)| mesh.edges.iter());
    let slack = 1.5 / frame.scale;
    for (i, [a, b]) in edges.enumerate() {
        if i % ASKS == 0 {
            interrupt::stopped();
        }
        let ends = [fine(&frame, *a), fine(&frame, *b)];
        canvas.line(ends, EDGE, slack, true);
    }
    if let Some(section) = section.filter(|c| c.cuts() && c.outline) {
        let mut round = Vec::new();
        for (mesh, _) in &drawn {
            outline(mesh, &section, &mut round);
        }
        for [a, b] in round {
            canvas.line([fine(&frame, a), fine(&frame, b)], EDGE, slack, false);
        }
    }
    draw_lines(&mut canvas, &frame, &lines);
    Ok(canvas)
}

fn draw_lines(canvas: &mut Canvas, frame: &Frame, lines: &Lines) {
    // An edge lies on its faces: a little nearer than they are.
    let slack = 1.5 / frame.scale;
    // Sketches are not cut, as in the window.
    for (all, colour, cut) in [
        (&lines.preview, PREVIEW, true),
        (&lines.sketch, SKETCH, false),
        (&lines.active, ACTIVE, false),
        (&lines.construction, ACTIVE, false),
    ] {
        for line in all {
            for pair in line.windows(2) {
                let ends = [fine(frame, pair[0]), fine(frame, pair[1])];
                canvas.line(ends, colour, slack, cut);
            }
        }
    }
    for (look, all) in &lines.styled {
        let colour = look.color.map_or(SKETCH, |c| c.map(f64::from));
        for pair in all.iter().flat_map(|l| l.windows(2)) {
            let ends = [fine(frame, pair[0]), fine(frame, pair[1])];
            canvas.line(ends, colour, slack, false);
        }
    }
}

/// `rgb`, so many pixels wide and high, as a PNG (8 bits, no filter).
pub(crate) fn encode([width, height]: [u32; 2], rgb: &[u8]) -> Result<Vec<u8>, String> {
    let failed = |e: std::io::Error| format!("could not encode the picture: {e}");
    let mut data = ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    for row in rgb.chunks(width as usize * 3) {
        data.write_all(&[0]).map_err(failed)?;
        data.write_all(row).map_err(failed)?;
    }
    let data = data.finish().map_err(failed)?;
    let mut head = Vec::new();
    head.extend(width.to_be_bytes());
    head.extend(height.to_be_bytes());
    // 8 bits, RGB, deflate, no filter method, not interlaced.
    head.extend([8, 2, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    for (kind, body) in [
        (b"IHDR", head.as_slice()),
        (b"IDAT", data.as_slice()),
        (b"IEND", &[]),
    ] {
        out.extend((body.len() as u32).to_be_bytes());
        let mut sum = flate2::Crc::new();
        sum.update(kind);
        sum.update(body);
        out.extend(kind);
        out.extend(body);
        out.extend(sum.sum().to_be_bytes());
    }
    Ok(out)
}

#[cfg(test)]
#[path = "shade_layers_tests.rs"]
mod layers_tests;
#[cfg(test)]
mod tests {
    use super::*;

    /// A ring that fills a picture is drawn finer than it is kept, and by
    /// the setting of the view.
    #[test]
    fn a_large_ring_is_drawn_as_the_setting_says() {
        use kangal_core::sketch::SketchEntity;
        use kangal_core::view_settings::Accuracy;
        let mut s = Session::new();
        s.run("sketch");
        let xy = s.cx.doc.state.features[0].id;
        s.click(xy, false);
        let sketch = s.cx.active_sketch.expect("a sketch");
        for radius in [180.0, 200.0] {
            s.cx.doc
                .sketch_mut(sketch)
                .expect("the sketch")
                .add(SketchEntity::Circle {
                    center: kangal_core::DVec2::ZERO,
                    radius,
                });
        }
        s.run("exit_sketch");
        s.run("pad");
        s.ok();
        let mut triangles = |accuracy: Accuracy| {
            s.cx.view.accuracy = accuracy;
            let lines = collect(&s);
            let frame = Frame::of(&s, &lines, "top", 1600).unwrap().unwrap();
            let shown = s.visible();
            let drawn = meshes(&s, &frame, &shown.solids);
            let own = shown.solids[0].mesh.tris.len();
            (drawn[0].0.tris.len(), own)
        };
        let (fast, own) = triangles(Accuracy::Standard);
        assert_eq!(fast, own);
        let (automatic, _) = triangles(Accuracy::Automatic);
        let (finest, _) = triangles(Accuracy::Finest);
        assert!(
            own < automatic && automatic < finest,
            "{own} {automatic} {finest}"
        );
    }

    #[test]
    fn a_triangle_is_as_bright_between_its_corners() {
        let mut canvas = Canvas::new(100, [0.0; 3]);
        let q = [(0.0, 0.0, 0.0), (200.0, 0.0, 0.0), (0.0, 200.0, 0.0)];
        canvas.triangle(q, [100.0; 3], [0.0, 1.0, 0.0], 1.0);
        let at = |x: usize| canvas.colour[10 * 100 + x][0];
        assert!(at(10) < at(50) && at(50) < at(90));
        assert!((at(99) - 49.75).abs() < 0.1, "{}", at(99));
    }
}

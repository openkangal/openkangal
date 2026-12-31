// SPDX-License-Identifier: AGPL-3.0-or-later
//! A wireframe picture of the model as SVG, so an agent can look at the result
//! without a GPU: the edges of every visible solid, of the running command's
//! preview (dashed), and the curves of visible sketches, in parallel
//! projection along a standard view. What is visible is the GUI's rule
//! (`Session::visible`). The view axes are
//! the ones the GUI turns the camera to for the same view request.
//!
//! A mesh body (an implicit body, a mesh conversion, an imported or baked
//! mesh) has no edges: it is drawn by its outline, the edges where its
//! triangles turn from facing the viewer to facing away (silhouettes),
//! open edges and creases, sorted by a depth buffer of all mesh triangles
//! at the picture's size into seen (dark) and hidden (thin and light, as a
//! wireframe solid shows its hidden edges). A lattice inside its skin shows
//! its walls.

use crate::look::Look;
use kangal_core::graphics::{LineLook, LineType, LineWidth};
use kangal_core::session::Session;
use kangal_core::sketch::{ElementRole, SketchEntity};
use kangal_core::{DVec2, DVec3};
use std::fmt::Write;

/// Polylines in 3D, by style.
#[derive(Default)]
pub(crate) struct Lines<'a> {
    pub(crate) solid: Vec<Vec<DVec3>>,
    /// Shown results without edges (meshes), by feature name, drawn by
    /// their outlines.
    meshes: Vec<(String, &'a kangal_core::kernel::geom::Mesh)>,
    /// The preview, when it has no edges (a mesh).
    preview_mesh: Option<&'a kangal_core::kernel::geom::Mesh>,
    /// Edges of the running command's preview.
    pub(crate) preview: Vec<Vec<DVec3>>,
    pub(crate) sketch: Vec<Vec<DVec3>>,
    /// Lines of sketches with graphic properties, grouped by their look.
    pub(crate) styled: Vec<(LineLook, Vec<Vec<DVec3>>)>,
    pub(crate) active: Vec<Vec<DVec3>>,
    pub(crate) construction: Vec<Vec<DVec3>>,
}

/// What the GUI shows (`Session::visible`), as lines. Plane symbols are
/// left out: they have a fixed size on screen, not in the model.
pub(crate) fn collect(s: &Session) -> Lines<'_> {
    let shown = s.visible();
    let mut out = Lines::default();
    let edges = |mesh: &kangal_core::kernel::geom::Mesh| {
        mesh.edges
            .iter()
            .map(|[a, b]| vec![*a, *b])
            .collect::<Vec<_>>()
    };
    let is_mesh = |m: &kangal_core::kernel::geom::Mesh| m.edges.is_empty() && !m.tris.is_empty();
    for (shape, look) in shown.solids.iter().zip(&shown.solid_lines) {
        let own = || shape.mesh.each_edge().map(|(ends, _)| ends.to_vec());
        if shape.mesh.edge_count() == 0 && shape.mesh.count() > 0 {
            let name =
                s.cx.doc
                    .feature(shape.feature)
                    .map(|f| f.name.clone())
                    .unwrap_or_default();
            out.meshes.push((name, &*shape.mesh));
        } else if *look != LineLook::DEFAULT && shape.solid.faces.is_empty() {
            // A curve with line properties of its own.
            out.styled.push((*look, own().collect()));
        } else {
            out.solid.extend(own());
        }
    }
    if let Some(preview) = shown.preview {
        if is_mesh(preview) {
            out.preview_mesh = Some(preview);
        } else {
            out.preview.extend(edges(preview));
        }
    }
    for shown_sketch in &shown.sketches {
        let (active, plane) = (shown_sketch.active, shown_sketch.plane);
        for e in &shown_sketch.sketch.elements {
            if e.role != ElementRole::Standard && !active {
                continue;
            }
            let pts: Vec<DVec2> = match &e.curve {
                // A point as a small cross.
                &SketchEntity::Point { p } => {
                    let d = 0.5;
                    vec![
                        p - DVec2::new(d, d),
                        p + DVec2::new(d, d),
                        p,
                        p + DVec2::new(d, -d),
                        p - DVec2::new(d, -d),
                    ]
                }
                // No piece is seen: a picture has some thousand pixels.
                curve => {
                    let coarse = curve.polyline();
                    let from = coarse.first().copied().unwrap_or_default();
                    let far = coarse.iter().map(|p| p.distance(from));
                    let size = far.fold(0.0, f64::max);
                    curve.followed(1e-4 * size, &|_, _| true)
                }
            };
            let line: Vec<DVec3> = pts.iter().map(|p| plane.point(*p, 0.0)).collect();
            match (active, e.role) {
                (true, ElementRole::Standard) => out.active.push(line),
                (true, _) => out.construction.push(line),
                (false, _) if shown_sketch.look == LineLook::DEFAULT => out.sketch.push(line),
                (false, _) => {
                    let look = shown_sketch.look;
                    match out.styled.iter_mut().find(|(l, _)| *l == look) {
                        Some((_, lines)) => lines.push(line),
                        None => out.styled.push((look, vec![line])),
                    }
                }
            }
        }
    }
    out
}

/// How a picture shows the model: the directions of the screen, what lies in
/// its middle and the pixels of a millimetre. Every picture of a view and size
/// has the same one, and a pixel of it is a line of sight (ray.rs).
#[derive(Clone)]
pub(crate) struct Frame {
    pub right: DVec3,
    pub up: DVec3,
    /// Towards the viewer.
    pub forward: DVec3,
    /// The middle, along right and up.
    centre: DVec2,
    /// How far the model reaches along the longer side, mm.
    extent: f64,
    pub scale: f64,
    size: f64,
}

/// A model wider than this, mm, has no picture: beyond it the squares of
/// lengths are no numbers any more.
const WIDEST: f64 = 1e150;

/// That there is nothing to draw, with the feature whose failure may be why.
pub(crate) fn nothing_to_show(s: &Session) -> String {
    let nothing = "there is nothing to show in the model";
    match s.first_failure() {
        Some(why) => format!("{nothing}; a feature failed: {why}"),
        None => nothing.to_owned(),
    }
}

impl Frame {
    /// `None`: there is nothing to show. A point that is no place does not
    /// count; the points that do all lie inside the picture.
    pub fn of<'a>(
        s: &Session,
        lines: &Lines,
        look: impl Into<Look<'a>>,
        size: u32,
    ) -> Result<Option<Frame>, String> {
        let look: Look = look.into();
        let (right, up) = look.axes(s)?;
        let unit = |v: DVec3| v.try_normalize().ok_or("the view has no direction");
        let (right, up) = (unit(right)?, unit(up)?);
        let project = |p: DVec3| DVec2::new(p.dot(right), p.dot(up));
        let around = |points: &mut dyn Iterator<Item = DVec3>| {
            points.map(project).filter(|p| p.is_finite()).fold(
                None,
                |b: Option<(DVec2, DVec2)>, p| {
                    Some(b.map_or((p, p), |(lo, hi)| (lo.min(p), hi.max(p))))
                },
            )
        };
        let bounds = match look.fitted(s)? {
            Some(points) => around(&mut points.into_iter()),
            None => around(&mut lines.points()),
        };
        let Some((lo, hi)) = bounds else {
            return Ok(None);
        };
        let size = f64::from(size);
        let extent = (hi - lo).max_element().max(1e-9) / look.zoom.clamp(0.01, 1000.0);
        if extent > WIDEST {
            return Err("the model is too large to be drawn".into());
        }
        Ok(Some(Frame {
            right,
            up,
            forward: right.cross(up),
            centre: (lo + hi) / 2.0,
            extent,
            scale: 0.9 * size / extent,
            size,
        }))
    }

    pub fn to_px(&self, p: DVec3) -> (f64, f64) {
        let q = (DVec2::new(p.dot(self.right), p.dot(self.up)) - self.centre) * self.scale;
        (self.size / 2.0 + q.x, self.size / 2.0 - q.y)
    }

    /// The point of the plane through the origin that pixel (x, y) shows.
    pub fn at_pixel(&self, x: f64, y: f64) -> DVec3 {
        let right = self.centre.x + (x - self.size / 2.0) / self.scale;
        let up = self.centre.y + (self.size / 2.0 - y) / self.scale;
        self.right * right + self.up * up
    }
}

impl Lines<'_> {
    /// Every point drawn.
    fn points(&self) -> impl Iterator<Item = DVec3> + '_ {
        let meshes = self
            .meshes
            .iter()
            .map(|(_, m)| *m)
            .chain(self.preview_mesh)
            .flat_map(|m| m.tris.iter().flat_map(|t| t.p));
        self.solid
            .iter()
            .chain(&self.preview)
            .chain(&self.sketch)
            .chain(self.styled.iter().flat_map(|(_, l)| l))
            .chain(&self.active)
            .chain(&self.construction)
            .flatten()
            .copied()
            .chain(meshes)
    }
}

/// The SVG text of the model seen along `view`, `size` pixels square.
pub fn svg<'a>(s: &Session, look: impl Into<Look<'a>>, size: u32) -> Result<String, String> {
    let look: Look = look.into();
    let view = look.name();
    let lines = collect(s);
    let frame = Frame::of(s, &lines, look, size)?;
    let size_f = size as f64;
    let mut out = String::new();
    let _ = write!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" viewBox="0 0 {size} {size}">"#
    );
    // The no-show space (Swap Visible Space) has a green background, as in
    // the window.
    let background = if s.space_swapped() {
        "#c9e0d0"
    } else {
        "white"
    };
    let _ = write!(
        out,
        r#"<rect width="100%" height="100%" fill="{background}"/>"#
    );
    let Some(frame) = frame else {
        let _ = write!(
            out,
            r#"<text x="8" y="20" font-size="14">{view} view: nothing to show</text></svg>"#
        );
        return Ok(out);
    };
    let scale = frame.scale;
    let to_px = |p: DVec3| frame.to_px(p);
    let path = |polylines: &[Vec<DVec3>]| {
        let mut d = String::new();
        for line in polylines {
            let mut pen = "M";
            for p in line {
                let (x, y) = to_px(*p);
                // At a point that is no place the line has a gap.
                if !(x.is_finite() && y.is_finite()) {
                    pen = "M";
                    continue;
                }
                let _ = write!(d, "{pen}{x:.1} {y:.1}");
                pen = "L";
            }
        }
        d
    };
    // Mesh bodies by their visible outlines, each its own path; the
    // preview's dashed. All mesh triangles hide one another.
    let forward = frame.forward;
    let depth_of = |p: DVec3| p.dot(forward);
    let occluders: Vec<&kangal_core::kernel::geom::Mesh> = lines
        .meshes
        .iter()
        .map(|(_, m)| *m)
        .chain(lines.preview_mesh)
        .collect();
    if !occluders.is_empty() {
        let zbuf = DepthBuffer::of(&occluders, size, &to_px, &depth_of);
        let px_model = 1.0 / scale;
        // Hidden outlines thin and light, as a wireframe solid shows its
        // hidden edges: a lattice inside a skin is seen through it.
        for (name, mesh) in &lines.meshes {
            let (seen, hidden) = outline_path(mesh, forward, &zbuf, &to_px, &depth_of, px_model);
            if !hidden.is_empty() {
                let _ = write!(
                    out,
                    r##"<path data-mesh-hidden="{}" fill="none" stroke="#b4b4b4" stroke-width="0.4" d="{hidden}"/>"##,
                    xml_escape(name)
                );
            }
            if !seen.is_empty() {
                let _ = write!(
                    out,
                    r##"<path data-mesh="{}" fill="none" stroke="#202020" stroke-width="0.8" stroke-linecap="round" d="{seen}"/>"##,
                    xml_escape(name)
                );
            }
        }
        if let Some(mesh) = lines.preview_mesh {
            let (seen, hidden) = outline_path(mesh, forward, &zbuf, &to_px, &depth_of, px_model);
            if !hidden.is_empty() {
                let _ = write!(
                    out,
                    r##"<path data-mesh-hidden="preview" fill="none" stroke="#a8d0ea" stroke-width="0.4" d="{hidden}"/>"##
                );
            }
            if !seen.is_empty() {
                let _ = write!(
                    out,
                    r##"<path data-mesh="preview" fill="none" stroke="#1890d0" stroke-width="0.8" stroke-dasharray="3 2" d="{seen}"/>"##
                );
            }
        }
    }
    for (polylines, style) in [
        (&lines.solid, r##"stroke="#202020" stroke-width="1.2""##),
        (
            &lines.preview,
            r##"stroke="#1890d0" stroke-width="1" stroke-dasharray="3 2""##,
        ),
        (&lines.sketch, r##"stroke="#2060c0" stroke-width="1""##),
        (
            &lines.construction,
            r##"stroke="#808080" stroke-width="1" stroke-dasharray="5 4""##,
        ),
        (&lines.active, r##"stroke="#e07000" stroke-width="1.5""##),
    ] {
        if !polylines.is_empty() {
            let _ = write!(
                out,
                r#"<path fill="none" {style} d="{}"/>"#,
                path(polylines)
            );
        }
    }
    // Sketches with a colour, thickness or type of their own.
    for (look, polylines) in &lines.styled {
        let colour = look.color.map_or("#2060c0".to_owned(), |[r, g, b]| {
            format!("#{r:02x}{g:02x}{b:02x}")
        });
        let width = match look.width {
            LineWidth::Thin => "0.6",
            LineWidth::Medium => "1",
            LineWidth::Thick => "2.2",
        };
        let dash = match look.line_type {
            LineType::Solid => "",
            LineType::Dashed => r#" stroke-dasharray="5 3""#,
            LineType::Dotted => r#" stroke-dasharray="1 3""#,
        };
        let _ = write!(
            out,
            r#"<path fill="none" stroke="{colour}" stroke-width="{width}"{dash} d="{}"/>"#,
            path(polylines)
        );
    }
    // The origin, as the window draws it (Options > Origin display), but at
    // a fixed fraction of the picture: arrows X, Y, Z with their letters
    // (display only) and the planes as corner patches or squares. A plane
    // hidden by Hide / Show is not drawn (`Session::visible`).
    let shown = s.visible();
    let arrow = 0.2 * frame.extent;
    let px = |p: DVec3| to_px(p);
    for (plane_id, plane) in &shown.planes {
        // Apart from the arrows and from each other, as in the window.
        let near = 0.1;
        let far = if shown.plane_squares { 0.78 } else { 0.45 };
        let corner = |x: f64, y: f64| px(plane.point(DVec2::new(x, y) * arrow, 0.0));
        let pts: Vec<String> = [(near, near), (far, near), (far, far), (near, far)]
            .iter()
            .map(|(x, y)| {
                let (px, py) = corner(*x, *y);
                format!("{px:.1},{py:.1}")
            })
            .collect();
        let fill = if shown.plane_squares {
            "none"
        } else {
            "#78968220"
        };
        let _ = write!(
            out,
            r##"<polygon data-plane="{}" points="{}" fill="{fill}" stroke="#789682" stroke-width="1"/>"##,
            plane_id.0,
            pts.join(" ")
        );
    }
    if shown.origin_axes {
        let (ox, oy) = px(DVec3::ZERO);
        for (name, dir, colour) in [
            ("X", DVec3::X, "#eb5a4e"),
            ("Y", DVec3::Y, "#62cd60"),
            ("Z", DVec3::Z, "#5c96f5"),
        ] {
            let (tx, ty) = px(dir * arrow);
            let (dx, dy) = (tx - ox, ty - oy);
            let len = dx.hypot(dy);
            // An arrow seen end on has no length to draw.
            if len < 8.0 {
                continue;
            }
            let (ux, uy) = (dx / len, dy / len);
            let (bx, by) = (tx - ux * 9.0, ty - uy * 9.0);
            let (nx, ny) = (-uy * 3.5, ux * 3.5);
            let _ = write!(
                out,
                r##"<g data-axis="{name}" stroke="{colour}" fill="{colour}" stroke-width="1.6"><path fill="none" d="M{ox:.1} {oy:.1}L{bx:.1} {by:.1}"/><path stroke="none" d="M{tx:.1} {ty:.1}L{:.1} {:.1}L{:.1} {:.1}Z"/><text x="{:.1}" y="{:.1}" font-size="12" stroke="none" text-anchor="middle">{name}</text></g>"##,
                bx + nx,
                by + ny,
                bx - nx,
                by - ny,
                tx + ux * 9.0,
                ty + uy * 9.0 + 4.0,
            );
        }
    }
    let _ = write!(
        out,
        r##"<text x="8" y="{}" font-size="12" fill="#606060">{view} view, {} mm across</text></svg>"##,
        size - 8,
        crate::state::fmt(0.9 * size_f / scale),
    );
    Ok(out)
}

/// Text for an XML attribute.
fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The nearest mesh depth at every pixel (larger is nearer the viewer).
struct DepthBuffer {
    size: usize,
    depth: Vec<f64>,
}

impl DepthBuffer {
    fn of(
        meshes: &[&kangal_core::kernel::geom::Mesh],
        size: u32,
        to_px: &dyn Fn(DVec3) -> (f64, f64),
        depth_of: &dyn Fn(DVec3) -> f64,
    ) -> DepthBuffer {
        let n = size as usize;
        let mut buf = DepthBuffer {
            size: n,
            depth: vec![f64::NEG_INFINITY; n * n],
        };
        for m in meshes {
            for t in &m.tris {
                let q = t.p.map(|p| {
                    let (x, y) = to_px(p);
                    (x, y, depth_of(p))
                });
                buf.fill(q);
            }
        }
        buf
    }

    /// Rasterises one triangle (pixel centres inside it).
    fn fill(&mut self, q: [(f64, f64, f64); 3]) {
        let area = (q[1].0 - q[0].0) * (q[2].1 - q[0].1) - (q[2].0 - q[0].0) * (q[1].1 - q[0].1);
        if !area.is_finite() || area.abs() < 1e-12 {
            return;
        }
        let max = self.size as f64 - 1.0;
        let x0 = q
            .iter()
            .map(|p| p.0)
            .fold(f64::INFINITY, f64::min)
            .floor()
            .max(0.0);
        let x1 = q
            .iter()
            .map(|p| p.0)
            .fold(f64::NEG_INFINITY, f64::max)
            .ceil()
            .min(max);
        let y0 = q
            .iter()
            .map(|p| p.1)
            .fold(f64::INFINITY, f64::min)
            .floor()
            .max(0.0);
        let y1 = q
            .iter()
            .map(|p| p.1)
            .fold(f64::NEG_INFINITY, f64::max)
            .ceil()
            .min(max);
        if x0 > x1 || y0 > y1 {
            return;
        }
        for y in y0 as usize..=y1 as usize {
            for x in x0 as usize..=x1 as usize {
                let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
                let w = |a: usize, b: usize| {
                    ((q[b].0 - q[a].0) * (py - q[a].1) - (px - q[a].0) * (q[b].1 - q[a].1)) / area
                };
                let (w0, w1, w2) = (w(1, 2), w(2, 0), w(0, 1));
                if w0 < -1e-9 || w1 < -1e-9 || w2 < -1e-9 {
                    continue;
                }
                let z = w0 * q[0].2 + w1 * q[1].2 + w2 * q[2].2;
                let cell = &mut self.depth[y * self.size + x];
                if z > *cell {
                    *cell = z;
                }
            }
        }
    }

    /// Whether a point at pixel `(x, y)` and depth `z` is seen: nothing
    /// nearer than `tol` covers its pixel or the pixels beside it (an
    /// outline lies on the border of its own triangles).
    fn sees(&self, x: f64, y: f64, z: f64, tol: f64) -> bool {
        let (cx, cy) = (x.floor() as i64, y.floor() as i64);
        let n = self.size as i64;
        let mut nearest = f64::INFINITY;
        for dy in -1..=1 {
            for dx in -1..=1 {
                let (i, j) = (cx + dx, cy + dy);
                if i < 0 || j < 0 || i >= n || j >= n {
                    continue;
                }
                let d = self.depth[(j * n + i) as usize];
                // The least covered depth round the point: an outline is
                // seen when one pixel next to it shows it or what is
                // behind it.
                nearest = nearest.min(d);
            }
        }
        nearest <= z + tol
    }
}

/// The outline of a mesh as SVG path data, seen and hidden: silhouettes,
/// open edges and creases (normals more than 40 degrees apart), sampled
/// every pixel against the depth buffer and joined into runs.
fn outline_path(
    mesh: &kangal_core::kernel::geom::Mesh,
    forward: DVec3,
    zbuf: &DepthBuffer,
    to_px: &dyn Fn(DVec3) -> (f64, f64),
    depth_of: &dyn Fn(DVec3) -> f64,
    px_model: f64,
) -> (String, String) {
    use std::collections::HashMap;
    let key = |p: DVec3| [p.x.to_bits(), p.y.to_bits(), p.z.to_bits()];
    let mut ids: HashMap<[u64; 3], u32> = HashMap::new();
    let mut points: Vec<DVec3> = Vec::new();
    let mut id = |p: DVec3| {
        *ids.entry(key(p)).or_insert_with(|| {
            points.push(p);
            points.len() as u32 - 1
        })
    };
    // Per undirected edge: the normals of its triangles.
    let mut edges: HashMap<(u32, u32), Vec<DVec3>> = HashMap::new();
    for t in &mesh.tris {
        let v = t.p.map(&mut id);
        let n = (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]).normalize_or_zero();
        for k in 0..3 {
            let (a, b) = (v[k], v[(k + 1) % 3]);
            if a != b {
                edges.entry((a.min(b), a.max(b))).or_default().push(n);
            }
        }
    }
    let crease = 40f64.to_radians().cos();
    let mut keys: Vec<&(u32, u32)> = edges.keys().collect();
    keys.sort_unstable();
    let tol = 2.0 * px_model;
    // Seen and hidden runs, each its own path.
    let mut paths = [String::new(), String::new()];
    let mut lasts: [Option<(f64, f64)>; 2] = [None, None];
    for k in keys {
        let normals = &edges[k];
        let drawn = match normals.as_slice() {
            [a, b] => {
                let (fa, fb) = (a.dot(forward), b.dot(forward));
                (fa > 0.0) != (fb > 0.0) || a.dot(*b) < crease
            }
            _ => true,
        };
        if !drawn {
            continue;
        }
        let (a, b) = (points[k.0 as usize], points[k.1 as usize]);
        let (pa, pb) = (to_px(a), to_px(b));
        // Longer than the picture is wide only with an end that is no place.
        let long = (pb.0 - pa.0).hypot(pb.1 - pa.1);
        if !(long <= 2.0 * zbuf.size as f64) {
            continue;
        }
        let steps = (long.ceil() as usize).max(1);
        let at = |s: f64| a + (b - a) * s;
        let seen_at = |i: usize| {
            let p = at(i as f64 / steps as f64);
            let (x, y) = to_px(p);
            zbuf.sees(x, y, depth_of(p), tol)
        };
        let mut start = pa;
        let mut state = seen_at(0);
        for i in 1..=steps {
            let now = seen_at(i);
            if now != state {
                let mid = to_px(at((i as f64 - 0.5) / steps as f64));
                let k = usize::from(!state);
                push_segment(&mut paths[k], &mut lasts[k], start, mid);
                start = mid;
                state = now;
            }
        }
        let k = usize::from(!state);
        push_segment(&mut paths[k], &mut lasts[k], start, pb);
    }
    let [seen, hidden] = paths;
    (seen, hidden)
}

/// Appends a segment to path data, continuing the last one when it ends
/// where this one starts.
fn push_segment(d: &mut String, last: &mut Option<(f64, f64)>, a: (f64, f64), b: (f64, f64)) {
    let round = |v: (f64, f64)| ((v.0 * 10.0).round(), (v.1 * 10.0).round());
    if last.map(round) != Some(round(a)) {
        let _ = write!(d, "M{:.1} {:.1}", a.0, a.1);
    }
    let _ = write!(d, "L{:.1} {:.1}", b.0, b.1);
    *last = Some(b);
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_core::command::FieldValue;
    use kangal_core::naming::{FaceName, Role, SubName};
    use kangal_core::sketch::ElementId;

    const SOLID: &str = "#202020";
    const PREVIEW: &str = "#1890d0";

    /// A 40 x 20 rectangle on the xy plane, the Sketcher left, Pad started.
    fn padding() -> Session {
        let mut s = Session::new();
        assert!(s.run("sketch"));
        let xy = s.cx.doc.state.features[0].id;
        s.click(xy, false);
        let sketch = s.cx.active_sketch.unwrap();
        let p = [(0.0, 0.0), (40.0, 0.0), (40.0, 20.0), (0.0, 20.0)];
        let sk = s.cx.doc.sketch_mut(sketch).unwrap();
        for i in 0..4 {
            let (a, b) = (p[i], p[(i + 1) % 4]);
            sk.add(SketchEntity::Line {
                a: DVec2::new(a.0, a.1),
                b: DVec2::new(b.0, b.1),
            });
        }
        assert!(s.run("exit_sketch"));
        assert!(s.run("pad"));
        s
    }

    #[test]
    fn the_picture_draws_the_origin_as_the_option_says() {
        use kangal_core::options::{Options, OriginDisplay};
        let mut s = padding();
        s.cancel();
        let arrows =
            |pic: &str| ["X", "Y", "Z"].map(|n| pic.contains(&format!("data-axis=\"{n}\"")));
        let planes = |pic: &str| pic.matches("data-plane=").count();
        // The default: arrows (the top view sees X and Y end on for Z) and
        // three corner patches.
        let pic = svg(&s, "iso", 300).unwrap();
        assert_eq!(arrows(&pic), [true, true, true]);
        assert_eq!(planes(&pic), 3);
        assert!(pic.contains("#eb5a4e"), "X is red, as in the compass");
        let top = svg(&s, "top", 300).unwrap();
        assert_eq!(arrows(&top), [true, true, false], "Z is seen end on");
        // Planes: the squares only.
        let mut options = Options::default();
        options.origin_display = OriginDisplay::Planes;
        s.set_options(options.clone());
        let pic = svg(&s, "iso", 300).unwrap();
        assert_eq!(arrows(&pic), [false; 3]);
        assert_eq!(planes(&pic), 3);
        assert!(pic.contains(r##"fill="none" stroke="#789682""##), "squares");
        // Both.
        options.origin_display = OriginDisplay::Both;
        s.set_options(options);
        let pic = svg(&s, "iso", 300).unwrap();
        assert_eq!(arrows(&pic), [true; 3]);
        assert_eq!(planes(&pic), 3);
        // A hidden plane is not drawn.
        let xy = s.cx.doc.state.features[0].id;
        s.click(xy, false);
        assert!(s.run("hide_show"));
        assert_eq!(planes(&svg(&s, "iso", 300).unwrap()), 2);
        // Hidden arrows (View > Origin Axes) are not drawn either.
        assert!(s.run("view_origin_axes"));
        let pic = svg(&s, "iso", 300).unwrap();
        assert_eq!(arrows(&pic), [false; 3]);
        assert_eq!(planes(&pic), 2);
    }

    #[test]
    fn the_preview_is_drawn_and_what_it_replaces_is_not() {
        // A pad's tool is drawn over the model.
        let mut s = padding();
        let pic = svg(&s, "iso", 200).unwrap();
        assert!(pic.contains(PREVIEW), "the pad's tool");
        s.set_field("f_length", FieldValue::Length(10.0));
        s.ok();
        let pad = s.cx.doc.state.features.last().unwrap().id;
        let pic = svg(&s, "iso", 200).unwrap();
        assert!(pic.contains(SOLID) && !pic.contains(PREVIEW));
        // An Edge Fillet previews the whole body: the body is not drawn.
        s.click_empty();
        assert!(s.run("edge_fillet"));
        let face = |role, element| FaceName {
            feature: pad,
            role,
            element: ElementId(element),
            piece: 0,
            instance: None,
            seen: None,
        };
        let mut faces = vec![face(Role::EndCap, 1), face(Role::Side, 1)];
        faces.sort();
        let shape = &s.cx.build.shapes[0];
        let sub = shape.resolve(&SubName::Edge(faces.into())).unwrap();
        let body = shape.feature;
        s.click_sub(body, sub, false);
        assert_eq!(s.preview_replaces(), Some(body));
        let pic = svg(&s, "iso", 200).unwrap();
        assert!(pic.contains(PREVIEW) && !pic.contains(SOLID), "{pic}");
        s.cancel();
        let pic = svg(&s, "iso", 200).unwrap();
        assert!(pic.contains(SOLID) && !pic.contains(PREVIEW));
    }

    fn outlines(mesh: &kangal_core::kernel::geom::Mesh) -> (String, String) {
        let to_px = |p: DVec3| (p.x, 100.0 - p.y);
        let depth_of = |p: DVec3| p.z;
        let zbuf = DepthBuffer::of(&[mesh], 100, &to_px, &depth_of);
        outline_path(mesh, DVec3::Z, &zbuf, &to_px, &depth_of, 1.0)
    }

    /// A mesh from a file may hold a corner that is no place: its edges are
    /// left out, the others drawn, and the picture ends.
    #[test]
    fn a_corner_without_a_place_costs_its_edges_only() {
        let tri = |p| kangal_core::kernel::geom::Tri {
            p,
            normal: DVec3::Z,
            face: 0,
        };
        let sound = [DVec3::ZERO, DVec3::X * 50.0, DVec3::Y * 50.0];
        for bad in [f64::INFINITY, f64::NAN, f64::MAX] {
            let mut odd = sound;
            odd[2] = DVec3::new(bad, f64::NAN, 0.0);
            let mut mesh = kangal_core::kernel::geom::Mesh {
                tris: vec![tri(odd)],
                ..Default::default()
            };
            let (seen, hidden) = outlines(&mesh);
            assert!(!format!("{seen}{hidden}").contains("inf"), "{seen}");
            assert_eq!(seen.matches('L').count(), 1, "{seen}");
            mesh.tris = vec![tri(sound), tri(odd)];
            let lines = Lines {
                meshes: vec![(String::new(), &mesh)],
                ..Lines::default()
            };
            let frame = Frame::of(&Session::new(), &lines, "top", 100);
            let frame = frame.unwrap().expect("three sound corners");
            assert_eq!(frame.extent, 50.0);
        }
    }

    #[test]
    fn a_model_too_large_for_numbers_is_refused() {
        let far = DVec3::X * 1e300;
        let lines = Lines {
            solid: vec![vec![-far, far]],
            ..Lines::default()
        };
        assert!(Frame::of(&Session::new(), &lines, "top", 100).is_err());
    }

    #[test]
    fn a_lattice_is_drawn_by_its_outlines() {
        // A 40 x 20 x 10 block filled with a gyroid of cell 10, no skin:
        // the fill has no edges, only triangles.
        let mut s = padding();
        s.set_field("f_length", FieldValue::Length(10.0));
        s.ok();
        let body =
            s.cx.doc
                .state
                .features
                .iter()
                .find(|f| f.name == "PartBody")
                .unwrap()
                .id;
        s.click_empty();
        assert!(s.run("gt_tpms_fill"));
        s.click(body, false);
        s.set_field("f_gt_cell", FieldValue::Length(10.0));
        s.set_field("f_gt_wall", FieldValue::Length(1.0));
        s.set_field("f_gt_skin", FieldValue::Length(0.0));
        // The dialog's preview is a mesh: drawn dashed.
        let pic = svg(&s, "iso", 400).unwrap();
        assert!(pic.contains(r#"data-mesh="preview""#), "the preview");
        s.ok();
        assert_eq!(s.error, None);
        // Hide the block: the lattice alone.
        s.click(body, false);
        assert!(s.run("hide_show"));
        let pic = svg(&s, "iso", 400).unwrap();
        let start = pic
            .find(r#"data-mesh="TPMS Fill.1""#)
            .expect("the fill is drawn");
        let path = &pic[start..pic[start..].find("/>").unwrap() + start];
        // A gyroid's walls: many outline strokes, not a box's dozen.
        assert!(path.matches('M').count() > 200, "{}", path.len());
        // Its picture is not the one of the empty model.
        assert!(!pic.contains("nothing to show"));
        // Inside a skin the walls are hidden lines: still drawn, light.
        let fill = s.cx.doc.state.features.last().unwrap().id;
        s.activate(fill);
        s.set_field("f_gt_skin", FieldValue::Length(1.0));
        s.ok();
        assert_eq!(s.error, None);
        let pic = svg(&s, "iso", 400).unwrap();
        let start = pic
            .find(r#"data-mesh-hidden="TPMS Fill.1""#)
            .expect("the walls inside");
        let path = &pic[start..pic[start..].find("/>").unwrap() + start];
        assert!(path.matches('M').count() > 200, "{}", path.len());
    }
}

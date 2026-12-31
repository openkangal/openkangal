// SPDX-License-Identifier: AGPL-3.0-or-later
//! What lies under a point of a picture (`pick_point`): the faces a line of
//! sight goes through, nearest first, and the edges close to it. The point is
//! a pixel of the picture `render` or `render_shaded` gave for the same view and
//! size, or the line is given in the model.

use crate::look::Look;
use crate::render::{collect, Frame};
use crate::state;
use kangal_core::build::Shape;
use kangal_core::doc::FeatureId;
use kangal_core::kernel::brep::BodyKind;
use kangal_core::naming::SubRef;
use kangal_core::session::Session;
use kangal_core::view_settings::Section;
use kangal_core::DVec3;
use serde_json::{json, Value};

/// A line of sight in the model, from the eye on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ray {
    pub from: DVec3,
    /// Unit.
    pub dir: DVec3,
    /// Edges this close count as hit, mm.
    pub near: f64,
    /// What the section of the picture takes away is not met.
    pub section: Option<Section>,
}

/// Pixels round the point within which an edge is hit.
const NEAR_PIXELS: f64 = 4.0;

impl Ray {
    /// Through pixel (x, y) of the picture of `look`, `size` pixels square.
    pub fn at_pixel<'a>(
        s: &Session,
        look: impl Into<Look<'a>>,
        size: u32,
        at: [f64; 2],
    ) -> Result<Ray, String> {
        let inside = |v: f64| (0.0..=f64::from(size)).contains(&v);
        if !at.into_iter().all(inside) {
            return Err(format!(
                "the point lies outside the picture of {size} pixels"
            ));
        }
        let look: Look = look.into();
        let section = Some(s.cx.view.section).filter(|c| c.cuts() && !look.whole);
        let frame = Frame::of(s, &collect(s), look, size)?;
        let frame = frame.ok_or_else(|| crate::render::nothing_to_show(s))?;
        Ok(Ray {
            from: frame.at_pixel(at[0], at[1]) + frame.forward * 1e6,
            dir: -frame.forward,
            near: NEAR_PIXELS / frame.scale,
            section,
        })
    }

    pub fn through(from: DVec3, dir: DVec3, near: f64) -> Result<Ray, String> {
        let dir = dir.try_normalize().filter(|d| d.is_finite());
        let dir = dir.ok_or("the direction has no length")?;
        Ok(Ray {
            from,
            dir,
            near,
            section: None,
        })
    }

    /// Is the point so far along left by the section?
    fn keeps(&self, along: f64, slack: f64) -> bool {
        let at = self.from + self.dir * along;
        self.section.is_none_or(|c| c.keeps(at, slack))
    }

    /// Is the cut of `hit`, the nearest there is, filled in the picture? The
    /// ray then came into the body through the plane.
    pub fn is_filled(&self, hit: &Hit) -> bool {
        self.section.is_some_and(|c| c.caps) && hit.from_within
    }

    /// Where the triangle is hit: the distance along the ray.
    fn triangle(&self, [a, b, c]: [DVec3; 3]) -> Option<f64> {
        let (u, v) = (b - a, c - a);
        let p = self.dir.cross(v);
        let det = u.dot(p);
        if det.abs() < 1e-14 * u.length() * v.length() {
            return None;
        }
        let t = self.from - a;
        let x = t.dot(p) / det;
        let q = t.cross(u);
        let y = self.dir.dot(q) / det;
        let inside = x >= -1e-9 && y >= -1e-9 && x + y <= 1.0 + 1e-9;
        let along = v.dot(q) / det;
        (inside && along >= 0.0).then_some(along)
    }

    /// The point of segment `ab` nearest the ray: how far off, how far along.
    fn segment(&self, [a, b]: [DVec3; 2]) -> (f64, f64) {
        let flat = |p: DVec3| p - self.dir * (p - self.from).dot(self.dir);
        let (o, d) = (flat(a), flat(b) - flat(a));
        let length = d.length_squared();
        let t = if length < 1e-24 {
            0.0
        } else {
            ((self.from - o).dot(d) / length).clamp(0.0, 1.0)
        };
        let p = a + (b - a) * t;
        (
            (flat(p) - self.from).length(),
            (p - self.from).dot(self.dir),
        )
    }
}

/// One thing the ray meets.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub feature: FeatureId,
    /// The face or edge; none for a mesh, which has only itself.
    pub sub: Option<SubRef>,
    pub at: DVec3,
    /// The face of a closed body was met from its material.
    from_within: bool,
    along: f64,
}

fn faces(ray: &Ray, shape: &Shape, out: &mut Vec<Hit>) {
    let mut met: Vec<Hit> = Vec::new();
    let is_closed = matches!(shape.solid.kind(), None | Some(BodyKind::Solid));
    for (i, corners) in shape.mesh.each_corners().enumerate() {
        let Some(along) = ray.triangle(corners).filter(|a| ray.keeps(*a, 1e-6)) else {
            continue;
        };
        let t = shape.mesh.tri(i);
        let sub = (!shape.is_mesh()).then_some(SubRef::Face(t.face as usize));
        let hit = Hit {
            feature: shape.feature,
            sub,
            at: ray.from + ray.dir * along,
            from_within: is_closed && ray.dir.dot(t.normal) > 0.0,
            along,
        };
        match met.iter_mut().find(|h| h.sub == sub) {
            Some(h) if h.along > along => *h = hit,
            Some(_) => {}
            None => met.push(hit),
        }
    }
    out.append(&mut met);
}

fn edges(ray: &Ray, shape: &Shape, out: &mut Vec<Hit>) {
    let mut met: Vec<(f64, Hit)> = Vec::new();
    for (segment, of) in shape.mesh.each_edge() {
        let (off, along) = ray.segment(segment);
        if off > ray.near || along < 0.0 || !ray.keeps(along, 1e-6) {
            continue;
        }
        let sub = Some(SubRef::Edge(of));
        let hit = Hit {
            feature: shape.feature,
            sub,
            at: ray.from + ray.dir * along,
            from_within: false,
            along,
        };
        match met.iter_mut().find(|(_, h)| h.sub == sub) {
            Some(m) if m.0 > off => *m = (off, hit),
            Some(_) => {}
            None => met.push((off, hit)),
        }
    }
    out.extend(met.into_iter().map(|m| m.1));
}

/// The faces (or with `edge` the edges) the ray meets, nearest first. Edges
/// behind the nearest face are left out: they are not seen.
pub fn hits(s: &Session, ray: &Ray, edge: bool) -> Vec<Hit> {
    let shown = s.visible();
    let mut met = Vec::new();
    for shape in &shown.solids {
        faces(ray, shape, &mut met);
    }
    let by_depth = |a: &Hit, b: &Hit| a.along.total_cmp(&b.along);
    met.sort_by(by_depth);
    if edge {
        let front = met.first().map_or(f64::INFINITY, |h| h.along);
        let slack = 2.0 * ray.near + 1e-9;
        met.clear();
        for shape in &shown.solids {
            edges(ray, shape, &mut met);
        }
        met.retain(|h| h.along <= front + slack);
        met.sort_by(by_depth);
    }
    met
}

/// A hit as the tool answers it.
pub fn json(s: &Session, hit: &Hit) -> Value {
    let mut row = json!({
        "feature": state::feature_name(s, hit.feature),
        "point": [state::num(hit.at.x), state::num(hit.at.y), state::num(hit.at.z)],
    });
    let shape = s.cx.build.shape(hit.feature);
    if let (Some(shape), Some(sub)) = (shape, hit.sub) {
        let (kind, index) = match sub {
            SubRef::Face(i) => ("face", i),
            SubRef::Edge(i) => ("edge", i),
            SubRef::Vertex(i) => ("vertex", i),
        };
        row["kind"] = json!(kind);
        row["index"] = json!(index);
        row["name"] = json!(state::sub_text(s, hit.feature, &shape.name_of(sub)));
        row["display"] = json!(state::sub_display(s, shape, sub));
    }
    row
}

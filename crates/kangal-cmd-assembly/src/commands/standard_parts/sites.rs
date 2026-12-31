// SPDX-License-Identifier: AGPL-3.0-or-later
//! The places picked for standard parts: a hole or a shaft, the end the part
//! sits at, what lies below it (docs/design/standard-parts.md section 6).

use super::bores::{bores, Bore};
use crate::asm_constraint::{Element, ElementRef};
use crate::asm_flexible::Paths;
use crate::build::Shape;
use crate::command::SelItem;
use crate::naming::SubRef;
use crate::product::{component_of, part_of};
use glam::DVec3;
use kangal_kernel::curve::Curve;
use std::cell::OnceCell;

/// Bodies whose holes follow each other with no more than this between them,
/// in radii, are one stack: a chamfer, a thin gasket left out.
const LOOSE: f64 = 0.5;
/// The holes of a stack for one screw, as parts of the radius of the first.
const NARROWEST: f64 = 0.7;
const WIDEST: f64 = 1.6;
/// From this part of the radius of the first on a hole lets the screw
/// through; a narrower one holds its thread.
const CLEAR: f64 = 0.95;

/// Where a part goes.
#[derive(Clone, Debug)]
pub struct Site {
    /// What was picked.
    pub item: SelItem,
    /// The round face, the axis of the part.
    pub round: ElementRef,
    /// On the axis, where the part sits.
    pub at: DVec3,
    /// From there away from the hole or shaft. Unit.
    pub out: DVec3,
    /// The flat face it sits on.
    pub seat: Option<ElementRef>,
    pub radius: f64,
    pub hole: bool,
    /// The face was picked: the part stands on it, whatever the end of the
    /// hole or shaft.
    pub on_face: bool,
}

impl Site {
    /// The same axis with the part on the plane `element`; `None` if they do
    /// not meet.
    pub fn onto(&self, element: &Element, face: &ElementRef) -> Option<Site> {
        let Element::Plane { origin, normal } = *element else {
            return None;
        };
        let slope = self.out.dot(normal);
        (slope.abs() > 1e-6).then(|| Site {
            at: self.at + self.out * ((origin - self.at).dot(normal) / slope),
            out: normal,
            seat: Some(face.clone()),
            on_face: true,
            ..self.clone()
        })
    }
}

/// The holes in line below a site.
#[derive(Clone, Debug, PartialEq)]
pub struct Stack {
    /// From the seat to the far side, mm.
    pub depth: f64,
    /// The flat face on the far side; none: nothing can sit there.
    pub far: Option<ElementRef>,
    /// A round face of every hole in it that is as wide as the first or
    /// about so: a thread is left out.
    pub holes: Vec<ElementRef>,
}

/// The shapes of a product with their holes and shafts, looked for when
/// they are asked for.
pub struct Ground<'a> {
    shapes: &'a [Shape],
    paths: &'a Paths,
    bores: Vec<OnceCell<Vec<Bore>>>,
}

impl<'a> Ground<'a> {
    pub fn of(shapes: &'a [Shape], paths: &'a Paths) -> Ground<'a> {
        Ground {
            shapes,
            paths,
            bores: shapes.iter().map(|_| OnceCell::new()).collect(),
        }
    }

    fn bores(&self, s: usize) -> &[Bore] {
        self.bores[s].get_or_init(|| bores(&self.shapes[s].solid))
    }

    /// The hole or shaft `item` belongs to: one of its round faces or an
    /// edge at its end. `near` is the point clicked: the part goes to the
    /// end next to it, else to the upper one.
    pub fn site(&self, item: &SelItem, near: Option<DVec3>) -> Option<Site> {
        let SelItem::Sub { feature, name } = item else {
            return None;
        };
        let s = self.shapes.iter().position(|s| s.feature == *feature)?;
        let shape = &self.shapes[s];
        let sub = shape.resolve(name).ok()?;
        let (bore, near) = match sub {
            SubRef::Face(f) => {
                let bore = self.bores(s).iter().find(|b| b.faces.contains(&f))?;
                (bore, near)
            }
            SubRef::Edge(e) => {
                let Curve::Circle(c) = &shape.solid.edges[e].curve else {
                    return None;
                };
                let on = |b: &&Bore| b.is_on(c.center, c.normal());
                // The next one: a step has two on its axis.
                let far = |b: &Bore| (b.radius - c.radius).abs();
                let bore = self.bores(s).iter().filter(on);
                let bore = bore.min_by(|a, b| far(a).total_cmp(&far(b)))?;
                (bore, Some(c.center))
            }
            SubRef::Vertex(_) => return None,
        };
        let middle = (bore.span[0] + bore.span[1]) / 2.0;
        let forward = match near {
            Some(p) => (p - bore.origin).dot(bore.dir) >= middle,
            None => upward(bore.dir),
        };
        let out = if forward { bore.dir } else { -bore.dir };
        self.site_at(s, bore, out, item.clone())
    }

    /// The same hole or shaft from its other end.
    pub fn other_end(&self, site: &Site) -> Option<Site> {
        let s = self.shape_of(site)?;
        let bore = self.bore_of(s, site)?;
        self.site_at(s, bore, -site.out, site.item.clone())
    }

    /// The holes or shafts of the same part that are like `site`: as wide,
    /// opening the same way at the same height. `site` is not among them.
    pub fn alike(&self, site: &Site) -> Vec<Site> {
        let Some(s) = self.shape_of(site) else {
            return Vec::new();
        };
        let near = 1e-3 * (1.0 + site.radius);
        let like = |b: &&Bore| {
            b.hole == site.hole
                && (b.radius - site.radius).abs() <= near
                && b.dir.cross(site.out).length() <= 1e-3
                && !b.is_on(site.at, site.out)
        };
        let found = self.bores(s).iter().filter(like).filter_map(|b| {
            let face = b.faces.first()?;
            let name = self.shapes[s].name_of(SubRef::Face(*face));
            let item = SelItem::Sub {
                feature: self.shapes[s].feature,
                name,
            };
            self.site_at(s, b, site.out, item)
        });
        found
            .filter(|other| (other.at - site.at).dot(site.out).abs() <= near)
            .collect()
    }

    /// The holes whose diameter `fits` and that nothing stands in, each stack of
    /// them once, from its upper end.
    pub fn empty(&self, fits: &dyn Fn(f64) -> bool) -> Vec<Site> {
        let mut found = Vec::new();
        for s in 0..self.shapes.len() {
            for b in self.bores(s) {
                if !b.hole || !fits(2.0 * b.radius) || self.is_filled(s, b) {
                    continue;
                }
                let Some(face) = b.faces.first() else {
                    continue;
                };
                let item = SelItem::Sub {
                    feature: self.shapes[s].feature,
                    name: self.shapes[s].name_of(SubRef::Face(*face)),
                };
                let out = if upward(b.dir) { b.dir } else { -b.dir };
                found.extend(self.site_at(s, b, out, item));
            }
        }
        // Those another one goes on through.
        let below: Vec<Vec<ElementRef>> = found.iter().map(|f| self.stack(f).holes).collect();
        let is_top = |i: usize| {
            let mut others = below.iter().enumerate().filter(|(j, _)| *j != i);
            !others.any(|(_, holes)| holes.contains(&found[i].round))
        };
        let tops = (0..found.len()).filter(|i| is_top(*i));
        tops.map(|i| found[i].clone()).collect()
    }

    /// Does a shaft of another part stand in the hole `hole` of shape `s`?
    fn is_filled(&self, s: usize, hole: &Bore) -> bool {
        let [from, to] = hole.span;
        let stands_in = |b: &Bore| {
            let [low, high] = b.span_along(hole.origin, hole.dir);
            !b.hole
                && b.radius <= 1.01 * hole.radius
                && b.radius >= 0.5 * hole.radius
                && b.is_on(hole.origin, hole.dir)
                && high.min(to) - low.max(from) > 1e-3 * (1.0 + hole.radius)
        };
        let others = (0..self.shapes.len()).filter(|o| *o != s);
        others.flat_map(|o| self.bores(o)).any(stands_in)
    }

    /// The holes in line below `site`, part after part.
    pub fn stack(&self, site: &Site) -> Stack {
        let into = -site.out;
        let radii = NARROWEST * site.radius..=WIDEST * site.radius;
        let mut below: Vec<(usize, &Bore, [f64; 2])> = Vec::new();
        for s in 0..self.shapes.len() {
            let fits =
                |b: &&Bore| b.hole && radii.contains(&b.radius) && b.is_on(site.at, site.out);
            let spans = self.bores(s).iter().filter(fits);
            below.extend(spans.map(|b| (s, b, b.span_along(site.at, into))));
        }
        below.sort_by(|a, b| a.2[0].total_cmp(&b.2[0]));
        let mut stack = Stack {
            depth: 0.0,
            far: None,
            holes: Vec::new(),
        };
        for (s, bore, span) in below {
            if span[1] <= stack.depth {
                continue;
            }
            if span[0] > stack.depth + LOOSE * site.radius {
                break;
            }
            let mouth = bore.mouth(&self.shapes[s].solid, into);
            stack.depth = (mouth.at - site.at).dot(into);
            stack.far = mouth.face.map(|f| self.element(s, f));
            if bore.radius >= CLEAR * site.radius {
                let face = bore.faces.first();
                stack.holes.extend(face.map(|f| self.element(s, *f)));
            }
        }
        stack
    }

    /// The next hole in line on the side `site` looks to, and how far its
    /// face is from the seat: the gap a stand-off fills.
    pub fn across(&self, site: &Site) -> Option<(f64, Site)> {
        let radii = NARROWEST * site.radius..=WIDEST * site.radius;
        let near = 1e-3 * (1.0 + site.radius);
        let mut next: Option<(f64, usize, &Bore)> = None;
        for s in 0..self.shapes.len() {
            for b in self.bores(s) {
                let fits = b.hole && radii.contains(&b.radius) && b.is_on(site.at, site.out);
                let from = b.span_along(site.at, site.out)[0];
                if fits && from > near && next.is_none_or(|n| from < n.0) {
                    next = Some((from, s, b));
                }
            }
        }
        let (_, s, bore) = next?;
        let item = SelItem::Sub {
            feature: self.shapes[s].feature,
            name: self.shapes[s].name_of(SubRef::Face(*bore.faces.first()?)),
        };
        let far = self.site_at(s, bore, -site.out, item)?;
        let gap = (far.at - site.at).dot(site.out);
        (gap > near).then_some((gap, far))
    }

    /// How deep the hole of `site` is by itself, from its seat.
    pub fn depth(&self, site: &Site) -> f64 {
        let end = self.other_end(site);
        end.map_or(0.0, |e| (site.at - e.at).dot(site.out).abs())
    }

    fn site_at(&self, s: usize, bore: &Bore, out: DVec3, item: SelItem) -> Option<Site> {
        let mouth = bore.mouth(&self.shapes[s].solid, out);
        Some(Site {
            item,
            round: self.element(s, *bore.faces.first()?),
            at: mouth.at,
            out,
            seat: mouth.face.map(|f| self.element(s, f)),
            radius: bore.radius,
            hole: bore.hole,
            on_face: false,
        })
    }

    fn shape_of(&self, site: &Site) -> Option<usize> {
        let SelItem::Sub { feature, .. } = &site.item else {
            return None;
        };
        self.shapes.iter().position(|s| s.feature == *feature)
    }

    fn bore_of(&self, s: usize, site: &Site) -> Option<&Bore> {
        let near = 1e-6 * (1.0 + site.radius);
        let is_it = |b: &&Bore| {
            b.hole == site.hole
                && (b.radius - site.radius).abs() <= near
                && b.is_on(site.at, site.out)
        };
        // Two on one axis: the one that ends where the part sits.
        let off = |b: &Bore| {
            let mouth = b.mouth(&self.shapes[s].solid, site.out);
            mouth.at.distance(site.at)
        };
        let found = self.bores(s).iter().filter(is_it);
        found.min_by(|a, b| off(a).total_cmp(&off(b)))
    }

    /// Face `f` of shape `s` as an element of the product.
    fn element(&self, s: usize, f: usize) -> ElementRef {
        let shape = &self.shapes[s];
        ElementRef {
            component: component_of(shape.feature),
            path: self.paths.path(part_of(shape.feature)).to_vec(),
            name: shape.name_of(SubRef::Face(f)).into(),
        }
    }
}

/// Up, or to the back, or to the right: which end is taken without a click.
fn upward(dir: DVec3) -> bool {
    let axes = [dir.z, dir.y, dir.x];
    let first = axes.into_iter().find(|v| v.abs() > 1e-6);
    first.unwrap_or(1.0) > 0.0
}

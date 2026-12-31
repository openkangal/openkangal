// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the solids of an analysis answer to one test of a rule. A face is
//! judged by its triangles, whose corners lie on it.

use super::near;
use crate::analysis::{Analysis, FillRule, ItemId, Support};
use crate::analysis_bodies::{face_of_source, own_material};
use crate::analysis_fill::radius;
use crate::analysis_source::Source;
use crate::build::Shape;
use crate::i18n::Lang;
use glam::DVec3;
use kangal_kernel::surface::Surface;
use kangal_model::analysis::selection::{
    fits, EntityKind, EntityRef, SelectionHost, SurfaceShape, Test,
};
use std::cell::RefCell;
use std::collections::BTreeSet;

/// Places and radii that differ by less are the same, mm: a part drawn in
/// inches is not off by more.
const PLACE: f64 = 1e-3;
/// Directions that differ by less are the same, degrees: also that of the
/// triangles of a flat face.
const TURN: f64 = 1e-3;

struct Face<'a> {
    solid: &'a Shape,
    index: usize,
    support: Support,
    entity: EntityRef,
}

pub(super) struct Host<'a> {
    a: &'a Analysis,
    source: &'a Source,
    faces: Vec<Face<'a>>,
    /// Faces a test about directions took only a part of, by their place.
    partly: RefCell<BTreeSet<usize>>,
}

/// The entity `s` is for the rule engine. Its text is that of the names, so it
/// can be read again when the rule comes from a file.
pub fn entity_of(s: &Support) -> EntityRef {
    let text = |v: serde_json::Result<String>| v.unwrap_or_default();
    EntityRef::face(
        &text(serde_json::to_string(&(&s.component, s.body))),
        &text(serde_json::to_string(&s.face)),
        &s.label,
    )
}

fn support_of(e: &EntityRef) -> Option<Support> {
    let (component, body) = serde_json::from_str(&e.body).ok()?;
    Some(Support {
        component,
        body,
        face: serde_json::from_str(&e.id).ok()?,
        label: e.label.clone(),
        edge: None,
    })
}

impl<'a> Host<'a> {
    /// Of the bodies that take part, or of all while none is listed.
    pub fn new(a: &'a Analysis, source: &'a Source, lang: Lang) -> Host<'a> {
        let mut faces = Vec::new();
        for solid in source.solids() {
            if a.body_shown(solid.feature).is_some_and(|b| !b.on) {
                continue;
            }
            for index in 0..solid.solid.faces.len() {
                if let Some(support) = source.support_on(lang, solid, index) {
                    faces.push(Face {
                        solid,
                        index,
                        entity: entity_of(&support),
                        support,
                    });
                }
            }
        }
        Host {
            a,
            source,
            faces,
            partly: RefCell::default(),
        }
    }

    /// The faces of `found`, by body and face.
    pub fn supports(&self, found: &[EntityRef]) -> Vec<Support> {
        let taken = |f: &&Face| found.iter().any(|e| e.same(&f.entity));
        let all = self.faces.iter().filter(taken);
        all.map(|f| f.support.clone()).collect()
    }

    pub fn partly(&self) -> usize {
        self.partly.borrow().len()
    }

    /// The names of the body of `solid`.
    fn body_names(&self, solid: &Shape) -> [String; 2] {
        let listed = self.a.body_shown(solid.feature);
        [
            self.source.name(solid.feature),
            listed.map(|b| b.name.clone()).unwrap_or_default(),
        ]
    }

    fn is_of(&self, solid: &Shape, pattern: &str) -> bool {
        self.body_names(solid).iter().any(|n| fits(pattern, n))
    }

    /// The faces reached from `seeds` over edges they meet in smoothly.
    fn smooth(&self, seeds: &[EntityRef], angle: f64) -> BTreeSet<usize> {
        let mut out: BTreeSet<usize> = (0..self.faces.len())
            .filter(|&i| seeds.iter().any(|s| s.same(&self.faces[i].entity)))
            .collect();
        let mut open: Vec<usize> = out.iter().copied().collect();
        let least = angle.max(TURN).to_radians().cos();
        while let Some(from) = open.pop() {
            for to in 0..self.faces.len() {
                let (a, b) = (&self.faces[from], &self.faces[to]);
                let kin = std::ptr::eq(a.solid, b.solid) && !out.contains(&to);
                if kin && near::is_smooth(a.solid, [a.index, b.index], least) {
                    out.insert(to);
                    open.push(to);
                }
            }
        }
        out
    }

    /// The faces `keep` says yes to.
    fn all(&self, keep: impl Fn(&Face) -> bool) -> Vec<EntityRef> {
        let kept = self.faces.iter().filter(|f| keep(f));
        kept.map(|f| f.entity.clone()).collect()
    }
}

fn corners<'a>(f: &Face<'a>) -> impl Iterator<Item = DVec3> + 'a {
    let index = f.index;
    let own = f.solid.mesh.tris.iter();
    own.filter(move |t| t.face as usize == index)
        .flat_map(|t| t.p)
}

/// Has it corners, and do all of them fit?
fn whole(f: &Face, keep: impl Fn(DVec3) -> bool) -> bool {
    let mut any = false;
    corners(f).all(|p| {
        any = true;
        keep(p)
    }) && any
}

fn shape(f: &Face) -> SurfaceShape {
    match &f.solid.solid.faces[f.index].surface {
        Surface::Plane(_) => SurfaceShape::Plane,
        Surface::Cylinder(_) => SurfaceShape::Cylinder,
        Surface::Cone(_) => SurfaceShape::Cone,
        Surface::Sphere(_) => SurfaceShape::Sphere,
        Surface::Torus(_) => SurfaceShape::Torus,
        _ => SurfaceShape::Free,
    }
}

/// The part of the area of `f` that looks along `direction` within `angle`.
fn looking(f: &Face, direction: DVec3, angle: f64) -> f64 {
    let least = angle.max(TURN).to_radians().cos();
    let (mut all, mut fit) = (0.0, 0.0);
    for t in f
        .solid
        .mesh
        .tris
        .iter()
        .filter(|t| t.face as usize == f.index)
    {
        let n = (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]);
        all += n.length();
        if n.normalize_or_zero().dot(direction) >= least {
            fit += n.length();
        }
    }
    fit / all.max(f64::MIN_POSITIVE)
}

fn round(f: &Face, from: f64, to: f64, hole: Option<bool>) -> bool {
    let Some(r) = radius(f.solid, f.index) else {
        return false;
    };
    let way = hole.is_none_or(|hole| hole == (r < 0.0));
    way && (from - PLACE..=to + PLACE).contains(&r.abs())
}

impl SelectionHost for Host<'_> {
    fn follow(&self, entity: &EntityRef) -> Vec<EntityRef> {
        if let Some(same) = self.faces.iter().find(|f| f.entity.same(entity)) {
            return vec![same.entity.clone()];
        }
        let place = support_of(entity).and_then(|s| {
            let (solid, face) = face_of_source(self.source, &s)?;
            Some((solid.feature, face))
        });
        let now = self.faces.iter();
        now.filter(|f| Some((f.solid.feature, f.index)) == place)
            .map(|f| f.entity.clone())
            .collect()
    }

    fn find(&self, kind: EntityKind, test: &Test) -> Result<Vec<EntityRef>, String> {
        if kind != EntityKind::Face {
            return Err("a group holds faces only".into());
        }
        let v = |a: &[f64; 3]| DVec3::from(*a);
        Ok(match test {
            Test::All => self.all(|_| true),
            Test::OnBodies { bodies } => {
                self.all(|f| bodies.iter().any(|b| b.body == f.entity.body))
            }
            Test::Shape { shape: wanted } => self.all(|f| shape(f) == *wanted),
            Test::Radius {
                radius,
                tolerance,
                hole,
            } => self.all(|f| {
                let off = (tolerance - PLACE).max(0.0);
                round(f, radius - off, radius + off, *hole)
            }),
            Test::RadiusBetween { min, max, hole } => self.all(|f| round(f, *min, *max, *hole)),
            Test::TangentTo { seeds, angle } => {
                let reached = self.smooth(seeds, *angle);
                let reached = reached.into_iter().map(|i| self.faces[i].entity.clone());
                reached.collect()
            }
            Test::Facing { direction, angle } => {
                let direction = v(direction).normalize_or_zero();
                let mut out = Vec::new();
                for (i, f) in self.faces.iter().enumerate() {
                    let part = looking(f, direction, *angle);
                    if part > 1.0 - 1e-9 {
                        out.push(f.entity.clone());
                    } else if part > 1e-9 {
                        self.partly.borrow_mut().insert(i);
                    }
                }
                out
            }
            Test::OnPlane {
                point,
                normal,
                tolerance,
            } => {
                let (o, n) = (v(point), v(normal).normalize_or_zero());
                let off = tolerance.max(PLACE);
                self.all(|f| whole(f, |p| (p - o).dot(n).abs() <= off))
            }
            Test::Beyond { point, normal } => {
                let (o, n) = (v(point), v(normal).normalize_or_zero());
                self.all(|f| whole(f, |p| (p - o).dot(n) >= -PLACE))
            }
            Test::InBox { min, max } => {
                let (lo, hi) = (v(min) - PLACE, v(max) + PLACE);
                self.all(|f| whole(f, |p| p.cmpge(lo).all() && p.cmple(hi).all()))
            }
            Test::Within {
                point,
                axis,
                inner,
                outer,
                from,
                to,
            } => {
                let (o, n) = (v(point), v(axis).normalize_or_zero());
                self.all(|f| {
                    whole(f, |p| {
                        let along = (p - o).dot(n);
                        let off = (p - o - n * along).length();
                        (from - PLACE..=to + PLACE).contains(&along)
                            && (inner - PLACE..=outer + PLACE).contains(&off)
                    })
                })
            }
            Test::Size { min, max } => self.all(|f| {
                let own = crate::analysis_fill::area(f.solid, f.index);
                let off = 1e-4 * own;
                own + off >= *min && max.is_none_or(|max| own - off <= max)
            }),
            Test::Material { name } => self.all(|f| {
                let own = self.a.body_shown(f.solid.feature);
                let own = own.and_then(|b| own_material(self.a, b));
                let own = own.or_else(|| self.source.material(f.solid.feature));
                own.is_some_and(|m| fits(name, &m.name))
            }),
            Test::Name { pattern } => {
                self.all(|f| fits(pattern, &f.support.label) || self.is_of(f.solid, pattern))
            }
            Test::Touching { body, gap } => {
                let others: Vec<&Shape> = (self.source.solids())
                    .filter(|s| self.is_of(s, body))
                    .collect();
                self.all(|f| {
                    let mut others = others.iter().filter(|s| !std::ptr::eq(**s, f.solid));
                    others.any(|s| near::comes_near((f.solid, f.index), s, gap + PLACE))
                })
            }
            Test::InGroup { group } => {
                let id = group.parse::<ItemId>().ok();
                let own = id.and_then(|id| self.a.group(id));
                let own = own.ok_or("the group the rule names is gone")?;
                if own.rule == FillRule::Asked {
                    return Err(format!(
                        "{} finds its faces by a rule too, and a rule may not ask another one: \
                         they could go round in a circle",
                        own.name
                    ));
                }
                let own: Vec<EntityRef> = own.faces().map(entity_of).collect();
                own.iter().flat_map(|e| self.follow(e)).collect()
            }
            Test::Free => {
                let sides = (self.a.connections.iter()).flat_map(|c| [&c.first, &c.second]);
                let used = sides.flat_map(|s| self.a.faces_of_side(s));
                let used: Vec<EntityRef> = used
                    .filter(|s| s.edge.is_none())
                    .flat_map(|s| self.follow(&entity_of(&s)))
                    .collect();
                self.all(|f| !used.iter().any(|u| u.same(&f.entity)))
            }
            Test::BoundaryOf { .. } => return Err("a group holds faces only".into()),
        })
    }
}

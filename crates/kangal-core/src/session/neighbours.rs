// SPDX-License-Identifier: AGPL-3.0-or-later
//! Quick selection of neighbours: from what is picked to the tangent chain,
//! the loop, what has the same radius, colour or kind, and so on
//! (docs/design/selection.md). The commands are transparent: while a
//! command's box waits for objects they start from what the box holds and
//! put what they find into it.

use super::Session;
use crate::command::SelItem;
use crate::doc::{FeatureId, FeatureKind};
use crate::geom2;
use crate::kernel::brep::Solid;
use crate::kernel::curve::Curve;
use crate::kernel::surface::Surface;
use crate::kernel::wireframe as kw;
use crate::naming::SubRef;
use crate::selecting::going_on::Turn;
use crate::selecting::SelectOp;
use crate::sketch::{Element, ElementId, Sketch};
use glam::DVec2;

/// The neighbour commands, in menu order.
pub const NEIGHBOURS: [&str; 9] = [
    "select_tangent",
    "select_loop",
    "select_connected",
    "select_same_radius",
    "select_same_colour",
    "select_same_type",
    "select_same_feature",
    "select_parents",
    "select_children",
];

/// Two radii closer than this are the same (mm).
const SAME_RADIUS: f64 = 1e-6;
/// Two ends of sketch curves closer than this meet (mm).
const SAME_POINT: f64 = 1e-6;

/// What a neighbour command compares: the kind of a curve or surface.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    Curve(std::mem::Discriminant<Curve>),
    Surface(std::mem::Discriminant<Surface>),
    Vertex,
}

fn kind_of(solid: &Solid, sub: SubRef) -> Option<Shape> {
    Some(match sub {
        SubRef::Edge(e) => Shape::Curve(std::mem::discriminant(&solid.edges.get(e)?.curve)),
        SubRef::Face(f) => Shape::Surface(std::mem::discriminant(&solid.faces.get(f)?.surface)),
        SubRef::Vertex(_) => Shape::Vertex,
    })
}

/// The radius of a circular edge, a cylinder, a sphere, or the tube of a
/// torus (a fillet's radius); `None` for anything without one.
pub fn radius_of(solid: &Solid, sub: SubRef) -> Option<f64> {
    match sub {
        SubRef::Edge(e) => match &solid.edges.get(e)?.curve {
            Curve::Circle(c) => Some(c.radius),
            _ => None,
        },
        SubRef::Face(f) => match &solid.faces.get(f)?.surface {
            Surface::Cylinder(c) => Some(c.radius),
            Surface::Sphere(s) => Some(s.radius),
            Surface::Torus(t) => Some(t.minor),
            _ => None,
        },
        SubRef::Vertex(_) => None,
    }
}

/// Every edge (not a seam) or every face or every vertex of `solid`, like
/// `sub`.
fn alike(solid: &Solid, sub: SubRef) -> Vec<SubRef> {
    match sub {
        SubRef::Edge(_) => (0..solid.edges.len())
            .filter(|&e| !solid.edges[e].seam)
            .map(SubRef::Edge)
            .collect(),
        SubRef::Face(_) => (0..solid.faces.len()).map(SubRef::Face).collect(),
        SubRef::Vertex(_) => (0..solid.vertices.len()).map(SubRef::Vertex).collect(),
    }
}

/// The edges of the loops of `face`, one list per loop, without seams.
fn loops(solid: &Solid, face: usize) -> Vec<Vec<usize>> {
    solid.faces[face]
        .loops
        .iter()
        .map(|l| {
            let mut edges: Vec<usize> = l.iter().map(|ce| ce.edge).collect();
            edges.retain(|&e| !solid.edges[e].seam);
            edges.dedup();
            edges
        })
        .filter(|l| !l.is_empty())
        .collect()
}

/// The loop an edge stands for: one that also has another of the `seeds`,
/// else the first of its loops not wholly in `have` (so that the command run
/// again goes on to the loop of the other face).
fn loop_of(solid: &Solid, edge: usize, seeds: &[usize], have: &[usize]) -> Vec<usize> {
    let mut all: Vec<Vec<usize>> = Vec::new();
    for f in solid.edge_faces(edge) {
        for l in loops(solid, f) {
            if l.contains(&edge) && !all.contains(&l) {
                all.push(l);
            }
        }
    }
    // A wire has no faces: its connected chain.
    if all.is_empty() {
        return kw::chain(solid, &[edge], None, false);
    }
    let shared = |l: &&Vec<usize>| seeds.iter().any(|s| *s != edge && l.contains(s));
    let fresh = |l: &&Vec<usize>| l.iter().any(|e| !have.contains(e));
    all.iter()
        .find(|l| shared(l) && fresh(l))
        .or_else(|| all.iter().find(fresh))
        .or_else(|| all.first())
        .cloned()
        .unwrap_or_default()
}

/// The ring around `sub`: the edges that meet it at a vertex, the faces that
/// meet it at an edge, the vertices at the far ends of its edges.
fn ring(solid: &Solid, sub: SubRef) -> Vec<SubRef> {
    let ends = |e: usize| [solid.edges[e].start, solid.edges[e].end];
    match sub {
        SubRef::Edge(e) => (0..solid.edges.len())
            .filter(|&o| !solid.edges[o].seam && ends(o).iter().any(|v| ends(e).contains(v)))
            .map(SubRef::Edge)
            .collect(),
        SubRef::Face(f) => loops(solid, f)
            .into_iter()
            .flatten()
            .flat_map(|e| solid.edge_faces(e))
            .map(SubRef::Face)
            .collect(),
        SubRef::Vertex(v) => (0..solid.edges.len())
            .filter(|&e| ends(e).contains(&v))
            .flat_map(ends)
            .map(SubRef::Vertex)
            .collect(),
    }
}

/// The subs `id` finds on `solid` from `seeds` (all on it); `have` are the
/// subs already picked, `turn` how far a tangent chain may turn.
fn on_solid(id: &str, solid: &Solid, seeds: &[SubRef], have: &[SubRef], turn: Turn) -> Vec<SubRef> {
    let edges = |subs: &[SubRef]| -> Vec<usize> {
        subs.iter()
            .filter_map(|s| match s {
                SubRef::Edge(e) => Some(*e),
                _ => None,
            })
            .collect()
    };
    let faces: Vec<usize> = seeds
        .iter()
        .filter_map(|s| match s {
            SubRef::Face(f) => Some(*f),
            _ => None,
        })
        .collect();
    let seed_edges = edges(seeds);
    let mut out: Vec<SubRef> = Vec::new();
    match id {
        "select_tangent" => {
            if !seed_edges.is_empty() {
                out.extend(
                    kw::chain_turning(solid, &seed_edges, None, Some(turn.edges))
                        .into_iter()
                        .map(SubRef::Edge),
                );
            }
            if !faces.is_empty() {
                out.extend(
                    kw::faces_turning(solid, &faces, turn.faces)
                        .into_iter()
                        .map(SubRef::Face),
                );
            }
        }
        "select_loop" => {
            let have = edges(have);
            for &e in &seed_edges {
                out.extend(
                    loop_of(solid, e, &seed_edges, &have)
                        .into_iter()
                        .map(SubRef::Edge),
                );
            }
            for &f in &faces {
                out.extend(loops(solid, f).into_iter().flatten().map(SubRef::Edge));
            }
        }
        "select_connected" => out.extend(seeds.iter().flat_map(|&s| ring(solid, s))),
        "select_same_radius" => {
            for &seed in seeds {
                let Some(r) = radius_of(solid, seed) else {
                    continue;
                };
                out.extend(alike(solid, seed).into_iter().filter(|&s| {
                    radius_of(solid, s).is_some_and(|o| (o - r).abs() <= SAME_RADIUS)
                }));
            }
        }
        "select_same_type" => {
            for &seed in seeds {
                let kind = kind_of(solid, seed);
                out.extend(
                    alike(solid, seed)
                        .into_iter()
                        .filter(|&s| kind_of(solid, s) == kind),
                );
            }
        }
        _ => {}
    }
    out
}

/// The two ends of an open sketch curve with the directions out of the
/// curve there; `None` for a closed curve, a point or an infinite line.
fn ends(e: &Element) -> Option<[(DVec2, DVec2); 2]> {
    if e.infinite || e.curve.is_closed_curve() {
        return None;
    }
    let span = geom2::param_span(&e.curve);
    if span <= 0.0 {
        return None;
    }
    let at = |u: f64| geom2::point_at(&e.curve, u);
    let h = span * 1e-5;
    let out = |a: f64, b: f64| (at(a), (at(a) - at(b)).normalize_or_zero());
    Some([out(0.0, h), out(span, span - h)])
}

/// The sketch elements joined end to end with `seeds`; with `turn` only
/// while they turn by no more than that (radians).
fn sketch_chain(
    sketch: &Sketch,
    seeds: &[ElementId],
    turn: Option<f64>,
    rings: usize,
) -> Vec<ElementId> {
    let all: Vec<_> = sketch
        .elements
        .iter()
        .filter_map(|e| Some((e.id, ends(e)?)))
        .collect();
    // Two directions out of a joint, one turned by `t` from going straight on,
    // add up to this.
    let most = turn.map(|t| 2.0 * (0.5 * t).sin());
    let mut out = seeds.to_vec();
    let mut from = 0;
    for _ in 0..rings {
        let upto = out.len();
        for k in from..upto {
            let Some((_, a)) = all.iter().find(|x| x.0 == out[k]) else {
                continue;
            };
            for (id, b) in &all {
                let joined = a.iter().any(|(p, d)| {
                    b.iter().any(|(q, e)| {
                        p.distance(*q) <= SAME_POINT && most.is_none_or(|m| (*d + *e).length() <= m)
                    })
                });
                if joined && !out.contains(id) {
                    out.push(*id);
                }
            }
        }
        if out.len() == upto {
            break;
        }
        from = upto;
    }
    out
}

fn in_sketch(id: &str, sketch: &Sketch, seeds: &[ElementId], turn: Turn) -> Vec<ElementId> {
    let of = |wanted: &dyn Fn(&Element, &Element) -> bool| -> Vec<ElementId> {
        let seeds: Vec<&Element> = seeds.iter().filter_map(|&s| sketch.element(s)).collect();
        sketch
            .elements
            .iter()
            .filter(|e| seeds.iter().any(|s| wanted(s, e)))
            .map(|e| e.id)
            .collect()
    };
    match id {
        "select_tangent" => sketch_chain(sketch, seeds, Some(turn.curves), usize::MAX),
        "select_loop" => sketch_chain(sketch, seeds, None, usize::MAX),
        "select_connected" => sketch_chain(sketch, seeds, None, 1),
        "select_same_radius" => of(&|a, b| {
            matches!((geom2::circle_of(&a.curve), geom2::circle_of(&b.curve)),
                (Some(a), Some(b)) if (a.1 - b.1).abs() <= SAME_RADIUS)
        }),
        "select_same_type" => of(&|a, b| {
            a.role == b.role && std::mem::discriminant(&a.curve) == std::mem::discriminant(&b.curve)
        }),
        _ => Vec::new(),
    }
}

impl Session {
    /// What the neighbour commands start from: what the waiting box of the
    /// running command holds, else the selection.
    fn neighbour_seeds(&self) -> Vec<SelItem> {
        if self.active.is_some() {
            self.held_in_box()
        } else {
            self.cx.selection.clone()
        }
    }

    /// Whether neighbour command `id` has something to start from now.
    pub(super) fn neighbours_enabled(&self, id: &str) -> bool {
        if self.active.is_some() && !self.takes_trap() {
            return false;
        }
        self.neighbour_seeds().iter().any(|item| match item {
            SelItem::Element { .. } => !matches!(
                id,
                "select_same_colour" | "select_same_feature" | "select_parents" | "select_children"
            ),
            SelItem::Feature(f) => {
                self.cx.doc.feature(*f).is_some()
                    && matches!(
                        id,
                        "select_same_colour"
                            | "select_same_type"
                            | "select_same_feature"
                            | "select_parents"
                            | "select_children"
                    )
            }
            SelItem::Sub { feature, name } => match id {
                "select_same_radius" => self.cx.build.shape(*feature).is_some_and(|shape| {
                    shape
                        .resolve(name)
                        .is_ok_and(|sub| radius_of(&shape.solid, sub).is_some())
                }),
                "select_parents" | "select_children" => self.cx.doc.feature(*feature).is_some(),
                _ => true,
            },
            _ => false,
        })
    }

    /// The neighbour commands the context menu of selection box `key`
    /// offers: those that find something from what it holds.
    pub fn slot_neighbours(&self, key: &str) -> Vec<&'static str> {
        let active = self.dialog().is_some_and(|rows| {
            rows.iter().any(|r| {
                r.key == key
                    && matches!(
                        r.value,
                        crate::command::FieldValue::Slot { active: true, .. }
                    )
            })
        });
        if !active {
            return Vec::new();
        }
        NEIGHBOURS
            .into_iter()
            .filter(|id| self.neighbours_enabled(id))
            .collect()
    }

    /// Runs neighbour command `id`: what it finds joins the selection, or
    /// goes into the waiting box.
    pub(super) fn select_neighbours(&mut self, id: &str) {
        let seeds = self.neighbour_seeds();
        let mut found = self.neighbours(id, &seeds);
        found.retain(|item| !seeds.contains(item));
        if found.is_empty() {
            self.cx.note = Some(("note_no_neighbours", String::new()));
            self.take_note();
            return;
        }
        if self.active.is_some() {
            self.feed_box(found, SelectOp::Add);
        } else {
            self.combine(found, SelectOp::Add, true);
        }
    }

    /// What command `id` finds from `seeds`, each object once (some of the
    /// seeds may be among it).
    pub fn neighbours(&self, id: &str, seeds: &[SelItem]) -> Vec<SelItem> {
        let turn = Turn::of(&self.cx.options);
        let mut out: Vec<SelItem> = Vec::new();
        let mut add = |item: SelItem| {
            if !out.contains(&item) {
                out.push(item);
            }
        };
        // Sketch elements, sketch by sketch.
        let mut sketches: Vec<(FeatureId, Vec<ElementId>)> = Vec::new();
        for item in seeds {
            if let SelItem::Element { sketch, id } = item {
                match sketches.iter_mut().find(|s| s.0 == *sketch) {
                    Some(s) => s.1.push(*id),
                    None => sketches.push((*sketch, vec![*id])),
                }
            }
        }
        for (sketch, elements) in sketches {
            if let Some(s) = self.cx.doc.sketch(sketch) {
                for id in in_sketch(id, s, &elements, turn) {
                    add(SelItem::Element { sketch, id });
                }
            }
        }
        // Faces, edges and vertices, body by body.
        for shape in &self.cx.build.shapes {
            let subs: Vec<SubRef> = seeds
                .iter()
                .filter_map(|item| match item {
                    SelItem::Sub { feature, name }
                        if self
                            .cx
                            .build
                            .shape(*feature)
                            .is_some_and(|s| s.feature == shape.feature) =>
                    {
                        shape.resolve(name).ok()
                    }
                    _ => None,
                })
                .collect();
            if subs.is_empty() {
                continue;
            }
            let found = match id {
                "select_same_colour" => self.same_colour(shape, &subs),
                "select_same_feature" => {
                    let owner = |s: SubRef| shape.owner(&shape.name_of(s));
                    let owners: Vec<FeatureId> = subs.iter().map(|&s| owner(s)).collect();
                    let mut like: Vec<SubRef> = Vec::new();
                    for &s in &subs {
                        if !like.contains(&s) {
                            like.extend(alike(&shape.solid, s));
                        }
                    }
                    like.retain(|&s| owners.contains(&owner(s)));
                    like
                }
                _ => on_solid(id, &shape.solid, &subs, &subs, turn),
            };
            for sub in found {
                if let Some(item) = self.sub_item(shape.feature, sub) {
                    add(item);
                }
            }
        }
        // Whole features.
        for item in seeds {
            let feature = match item {
                SelItem::Feature(f) => *f,
                SelItem::Sub { feature, .. }
                    if matches!(id, "select_parents" | "select_children") =>
                {
                    *feature
                }
                _ => continue,
            };
            for f in self.feature_neighbours(id, feature) {
                add(SelItem::Feature(f));
            }
        }
        out
    }

    /// The faces of `shape` drawn in the colour of one of `subs` (faces).
    fn same_colour(&self, shape: &crate::build::Shape, subs: &[SubRef]) -> Vec<SubRef> {
        let graphics = &self.cx.doc.state.graphics;
        let looks = graphics.looks(shape.feature, &shape.named());
        let color = |f: usize| looks[f].color;
        let wanted: Vec<_> = subs
            .iter()
            .filter_map(|s| match s {
                SubRef::Face(f) if *f < shape.faces.len() => Some(color(*f)),
                _ => None,
            })
            .collect();
        (0..shape.faces.len())
            .filter(|&f| wanted.contains(&color(f)))
            .map(SubRef::Face)
            .collect()
    }

    fn feature_neighbours(&self, id: &str, feature: FeatureId) -> Vec<FeatureId> {
        let doc = &self.cx.doc;
        let Some(f) = doc.feature(feature) else {
            return Vec::new();
        };
        let of = |wanted: &dyn Fn(&crate::doc::Feature) -> bool| -> Vec<FeatureId> {
            doc.state
                .features
                .iter()
                .filter(|o| self.space_shows(doc.hidden_in_set(o.id)) && wanted(o))
                .map(|o| o.id)
                .collect()
        };
        match id {
            "select_parents" => doc.parents(feature),
            "select_children" => doc.children(feature),
            "select_same_type" => {
                of(&|o| std::mem::discriminant(&o.kind) == std::mem::discriminant(&f.kind))
            }
            "select_same_colour" => {
                let color = |o: &crate::doc::Feature| {
                    let g = doc.state.graphics.of(o.id);
                    match o.kind {
                        FeatureKind::Sketch(_)
                        | FeatureKind::RefLine(_)
                        | FeatureKind::RefPoint(_) => (true, g.line_color),
                        _ => (false, g.fill),
                    }
                };
                let wanted = color(f);
                of(&|o| !o.kind.is_container() && color(o) == wanted)
            }
            // The feature's content: what its profile and its references of
            // the same body are made of.
            "select_same_feature" => {
                if doc.is_container(feature) {
                    doc.members(feature)
                } else {
                    f.kind.profile_sketch().into_iter().collect()
                }
            }
            _ => Vec::new(),
        }
    }

    /// Select All: everything of the visible space the filter and the scope
    /// let the view pick; in the Sketcher every element of the sketch.
    pub fn all_selectable(&self) -> Vec<SelItem> {
        let doc = &self.cx.doc;
        if let Some(sketch) = self.cx.active_sketch {
            return doc.sketch(sketch).map_or_else(Vec::new, |s| {
                s.elements
                    .iter()
                    .map(|e| SelItem::Element { sketch, id: e.id })
                    .collect()
            });
        }
        if let Some(p) = doc.product() {
            return p
                .components
                .iter()
                .map(|c| SelItem::Feature(crate::product::view_id(c.id, 0)))
                .filter(|i| matches!(i, SelItem::Feature(f) if self.shows_solid(*f)))
                .collect();
        }
        doc.state
            .features
            .iter()
            .filter(|f| {
                !f.kind.is_container()
                    && !matches!(f.kind, FeatureKind::Plane(_) | FeatureKind::AxisSystems)
                    && self.space_shows(doc.hidden_in_set(f.id))
                    && !self.isolated_away(f.id)
            })
            .map(|f| SelItem::Feature(f.id))
            .filter(|item| self.pickable(item))
            .collect()
    }
}

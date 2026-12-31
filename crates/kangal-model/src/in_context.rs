// SPDX-License-Identifier: AGPL-3.0-or-later
//! Design in context (docs/design/in-context.md): a part edited inside the
//! product that holds it, and the external references made from the
//! geometry of the other components.
//!
//! While a part is edited in context its session holds a [`Scene`]: the
//! solids of the other components of the product, placed in the part's own
//! frame (the inverse of the edited instance's placement). They are added
//! to the part's build under ids of their own ([`crate::product::context_item`]),
//! drawn dimmed and never edited. A pick of one of their faces, edges or
//! vertices by a command that wants a plane, a line, a point, a curve or a
//! surface copies it
//! into the part: an explicit Plane, Line or Point (`PlaneDef::Explicit`,
//! `LineDef::Explicit`, `PointDef::Explicit`) in the geometrical set
//! External References, with the [`Link`] that finds its source again. The
//! workspace keeps the copy where the source is (`Workspace::sync_externals`)
//! and reports a link whose source is gone (`err_ref_external_lost`); Isolate
//! cuts the link and keeps the geometry.

mod copied;
mod cut;
mod offers;

pub use copied::{Copied, CopyAs};
pub use cut::cut;
pub use offers::{Offer, OfferRef, Offers};

use crate::build::Shape;
use crate::doc::{FeatureId, FeatureKind};
use crate::graphics::{FaceLook, LineLook};
use crate::naming::{SubName, SubRef};
use crate::product::ComponentId;
use crate::reference::{LineDef, PlaneDef, PointDef, Resolved};
use crate::sketch::Sketch;
use glam::DVec3;
use kangal_kernel::brep::{Solid, Surface};
use kangal_kernel::curve::Curve;
use kangal_kernel::geom::Plane;
use kangal_kernel::transform::Transform;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The name of the geometrical set that holds the external references
/// (the usual name).
pub const SET_NAME: &str = "External References";

/// The set an isolated external reference moves to (the usual
/// name): just after External References.
pub const ISOLATED_SET_NAME: &str = "Isolated External References";

/// How far a copy may lie from its source before the workspace moves it
/// (mm, and for unit directions).
const SAME: f64 = 1e-9;

/// The opacity of the other components while a part is edited in context
/// (percent).
pub const CONTEXT_OPACITY: u8 = 35;

/// Where an external reference comes from: enough to find its source again in
/// the product it was made in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Link {
    /// The permanent id of the product (`FileMeta::id`).
    pub product: String,
    /// The edited part's instance in that product: component ids from the
    /// product down (through product documents it holds).
    pub instance: Vec<ComponentId>,
    /// The source's instance, the same way.
    pub source: Vec<ComponentId>,
    /// The permanent id of the source's part document.
    pub document: String,
    /// The feature of the source part whose result holds the element (its
    /// body, or a feature with a result of its own).
    pub feature: FeatureId,
    /// The face, edge or vertex, by topological name; `None`: the feature
    /// itself, a plane, line or point, or the plane of a sketch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub element: Option<SubName>,
    /// The offered element it took: found by this, not by `element`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offer: Option<OfferRef>,
    /// It keeps its place when the source moves, until it follows again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub frozen: bool,
    /// The day the copy was last taken from its source, `2027-01-31`. `None`:
    /// the file does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taken: Option<String>,
}

impl Link {
    /// Do both copy one and the same element?
    pub fn is_same_source(&self, other: &Link) -> bool {
        self.product == other.product
            && self.instance == other.instance
            && self.source == other.source
            && self.document == other.document
            && self.feature == other.feature
            && self.element == other.element
    }
}

/// How a link stands to its source, as the workspace saw it last.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkState {
    /// The copy is as the source is.
    Current,
    /// The source is another now; a frozen copy does not follow.
    Newer,
    /// The product or the source is not open: nobody can tell.
    Closed,
    /// The source is not found, with the key of why.
    Lost(&'static str),
    /// Following it would come back to itself, by this way.
    Ring(String),
}

/// Where the source of one shape of a [`Scene`] is.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneSource {
    pub path: Vec<ComponentId>,
    pub document: String,
    pub feature: FeatureId,
    /// The source is the edited part itself (another instance of it): it
    /// is shown, never linked to.
    pub same_part: bool,
    /// The name of a plane, line, point or sketch: its copy keeps it.
    pub name: Option<String>,
    /// What its part offers.
    pub offers: Arc<Offers>,
    /// Of a solid: the instance it is, `Pump.1\Flange.2`, and the names of
    /// the features of its part.
    pub component: String,
    pub names: Arc<BTreeMap<FeatureId, String>>,
}

/// A plane, line or point of another component, in the edited part's frame.
#[derive(Clone, Debug)]
pub struct SceneElement {
    pub id: FeatureId,
    pub geometry: Resolved,
    /// The corners a plane is drawn with, in its own part's size.
    pub corners: Option<[DVec3; 4]>,
    pub look: LineLook,
}

/// A sketch of another component, in the edited part's frame.
#[derive(Clone)]
pub struct SceneSketch {
    pub id: FeatureId,
    pub sketch: Sketch,
    pub plane: Plane,
    pub look: LineLook,
}

/// A part edited in context: the product around it.
#[derive(Clone, Default)]
pub struct Scene {
    /// The product's permanent id and the workspace document it is.
    pub product: String,
    pub product_doc: u64,
    /// The product's name, for the top row of the part's tree.
    pub product_name: String,
    /// The edited instance (`Link::instance`).
    pub instance: Vec<ComponentId>,
    /// The other components' solids in the part's frame, with their looks
    /// (dimmed).
    pub shapes: Vec<Shape>,
    pub looks: Vec<Vec<FaceLook>>,
    /// The planes, lines, points and sketches those components show.
    pub elements: Vec<SceneElement>,
    pub sketches: Vec<SceneSketch>,
    /// Where each of all these is: `context_item(n)` is the n-th.
    pub sources: Vec<SceneSource>,
    /// What the scene was made from: made again when it changes.
    pub key: SceneKey,
}

/// What a [`Scene`] is made from (`Workspace::scene_key`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SceneKey {
    pub parts: Vec<(String, u64, u64)>,
    pub products: Vec<crate::product::Product>,
}

impl Scene {
    /// The next id, of what comes from `source`.
    pub fn add_source(&mut self, source: SceneSource) -> FeatureId {
        self.sources.push(source);
        crate::product::context_item(self.sources.len() - 1)
    }

    /// Empties the scene of what the other components show.
    pub fn clear(&mut self) {
        self.shapes.clear();
        self.looks.clear();
        self.elements.clear();
        self.sketches.clear();
        self.sources.clear();
    }

    /// What a pick of the whole of `id` stands for: a plane, line or point,
    /// or the plane a sketch lies on.
    pub fn whole(&self, id: FeatureId) -> Option<Resolved> {
        let element = self.elements.iter().find(|e| e.id == id);
        let sketch = self.sketches.iter().find(|s| s.id == id);
        element
            .map(|e| e.geometry)
            .or_else(|| sketch.map(|s| Resolved::Plane(s.plane)))
    }

    /// The source of context shape `id`, if it is one of the scene's.
    pub fn source(&self, id: FeatureId) -> Option<&SceneSource> {
        self.sources.get(crate::product::context_index(id)?)
    }

    pub fn shape(&self, id: FeatureId) -> Option<&Shape> {
        self.shapes.iter().find(|s| s.feature == id)
    }

    pub fn looks_of(&self, id: FeatureId) -> Option<&Vec<FaceLook>> {
        let i = self.shapes.iter().position(|s| s.feature == id)?;
        self.looks.get(i)
    }
}

/// What a face, edge or vertex of `solid` is as a reference element: a
/// planar face a plane, a straight edge a line, a vertex a point; a
/// cylindrical or conical face its axis (a line one unit long), a
/// spherical face its centre. Curved edges and other faces are refused.
pub fn element_geometry(solid: &Solid, sub: SubRef) -> Result<Resolved, &'static str> {
    match sub {
        SubRef::Vertex(v) => Ok(Resolved::Point(solid.vertices[v])),
        SubRef::Edge(e) => {
            let e = &solid.edges[e];
            match &e.curve {
                Curve::Line(_) => Ok(Resolved::Line {
                    start: e.eval(e.t0),
                    end: e.eval(e.t1),
                }),
                _ => Err("err_ref_external_kind"),
            }
        }
        SubRef::Face(f) => match solid.faces[f].surface {
            Surface::Plane(_) => solid.faces[f]
                .plane()
                .map(Resolved::Plane)
                .ok_or("err_ref_external_kind"),
            Surface::Cylinder(c) => Ok(Resolved::Line {
                start: c.frame.origin,
                end: c.frame.origin + c.frame.z,
            }),
            Surface::Cone(c) => Ok(Resolved::Line {
                start: c.frame.origin,
                end: c.frame.origin + c.frame.z,
            }),
            Surface::Sphere(s) => Ok(Resolved::Point(s.frame.origin)),
            _ => Err("err_ref_external_kind"),
        },
    }
}

/// `r` moved by `t`.
pub fn moved(r: Resolved, t: &Transform) -> Resolved {
    match r {
        Resolved::Point(p) => Resolved::Point(t.point(p)),
        Resolved::Line { start, end } => Resolved::Line {
            start: t.point(start),
            end: t.point(end),
        },
        Resolved::Plane(p) => Resolved::Plane(p.transformed(t)),
        Resolved::Frame { origin, x, y, z } => Resolved::Frame {
            origin: t.point(origin),
            x: t.direction(x),
            y: t.direction(y),
            z: t.direction(z),
        },
    }
}

fn arr(v: DVec3) -> [f64; 3] {
    v.to_array()
}

/// The reference element that stores `r` with `link`: its kind and the
/// base of its name. `None` for an axis system.
pub fn explicit_kind(r: Resolved, link: Link) -> Option<(FeatureKind, &'static str)> {
    let link = Some(link);
    Some(match r {
        Resolved::Point(p) => (
            FeatureKind::RefPoint(PointDef::Explicit { at: arr(p), link }),
            "Point",
        ),
        Resolved::Line { start, end } => (
            FeatureKind::RefLine(LineDef::Explicit {
                start: arr(start),
                end: arr(end),
                link,
            }),
            "Line",
        ),
        Resolved::Plane(p) => (
            FeatureKind::RefPlane(PlaneDef::Explicit {
                origin: arr(p.origin),
                x: arr(p.x),
                y: arr(p.y),
                link,
            }),
            "Plane",
        ),
        Resolved::Frame { .. } => return None,
    })
}

/// The link of an external reference, if `kind` is one (not isolated).
pub fn link_of(kind: &FeatureKind) -> Option<&Link> {
    match kind {
        FeatureKind::RefPoint(PointDef::Explicit { link, .. })
        | FeatureKind::RefLine(LineDef::Explicit { link, .. })
        | FeatureKind::RefPlane(PlaneDef::Explicit { link, .. }) => link.as_ref(),
        FeatureKind::DatumShape(x) => x.link.as_ref(),
        _ => None,
    }
}

/// The same, to change it.
pub fn link_mut(kind: &mut FeatureKind) -> Option<&mut Link> {
    match kind {
        FeatureKind::RefPoint(PointDef::Explicit { link, .. })
        | FeatureKind::RefLine(LineDef::Explicit { link, .. })
        | FeatureKind::RefPlane(PlaneDef::Explicit { link, .. }) => link.as_mut(),
        FeatureKind::DatumShape(x) => x.link.as_mut(),
        _ => None,
    }
}

/// Isolate: the external reference `kind` keeps its geometry and forgets
/// its source. False when it is not a linked one.
pub fn isolate(kind: &mut FeatureKind) -> bool {
    match kind {
        FeatureKind::RefPoint(PointDef::Explicit { link, .. })
        | FeatureKind::RefLine(LineDef::Explicit { link, .. })
        | FeatureKind::RefPlane(PlaneDef::Explicit { link, .. }) => link.take().is_some(),
        FeatureKind::DatumShape(x) => x.link.take().is_some(),
        _ => false,
    }
}

/// Writes `r` into the explicit element `kind` when it lies elsewhere
/// (the source moved or changed). True when it changed.
pub fn follow(kind: &mut FeatureKind, r: Resolved) -> bool {
    let far = |a: &[f64; 3], b: DVec3| DVec3::from_array(*a).distance(b) > SAME;
    match (kind, r) {
        (FeatureKind::RefPoint(PointDef::Explicit { at, .. }), Resolved::Point(p)) => {
            let changed = far(at, p);
            *at = arr(p);
            changed
        }
        (
            FeatureKind::RefLine(LineDef::Explicit { start, end, .. }),
            Resolved::Line { start: a, end: b },
        ) => {
            let changed = far(start, a) || far(end, b);
            *start = arr(a);
            *end = arr(b);
            changed
        }
        (FeatureKind::RefPlane(PlaneDef::Explicit { origin, x, y, .. }), Resolved::Plane(p)) => {
            let changed = far(origin, p.origin) || far(x, p.x) || far(y, p.y);
            *origin = arr(p.origin);
            *x = arr(p.x);
            *y = arr(p.y);
            changed
        }
        _ => false,
    }
}

/// The plane an explicit plane stores.
pub fn stored_plane(origin: &[f64; 3], x: &[f64; 3], y: &[f64; 3]) -> Plane {
    Plane {
        origin: DVec3::from_array(*origin),
        x: DVec3::from_array(*x),
        y: DVec3::from_array(*y),
    }
}

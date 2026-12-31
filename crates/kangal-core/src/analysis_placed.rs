// SPDX-License-Identifier: AGPL-3.0-or-later
//! The solids an analysis can take, each at its place and with where it
//! comes from (docs/design/analysis-bodies.md): the bodies of a part, or
//! those of all components of a product. In an analysis they are shown and
//! picked under `analysis::shown_id`, which the document can store.

use crate::absent::{Absent, Why};
use crate::analysis::{shown_id, Support};
use crate::analysis_mechanism::of_product;
use crate::analysis_source::Source;
use crate::analysis_source_read::{placed_print, shape_print, together};
use crate::build::{Shape, ShapeData};
use crate::doc::FeatureId;
use crate::i18n::Lang;
use crate::material::{MaterialTable, Target};
use crate::naming::{SubName, SubRef};
use crate::product::{ComponentId, Link};
use crate::session::Session;
use crate::standard_part::library::Choice;
use crate::standard_part::whole_part;
use crate::workspace::assembly::Origin;
use kangal_kernel::brep::BodyKind;
use kangal_kernel::transform::Transform;
use std::collections::BTreeMap;
use std::sync::Arc;

/// The names of the features of a part.
pub type Names = Arc<BTreeMap<FeatureId, String>>;

/// A solid of the analysed document.
#[derive(Clone, Debug)]
pub struct PlacedBody {
    /// The id it is shown under.
    pub shown: FeatureId,
    /// The components down to its part; empty in a part.
    pub component: Vec<ComponentId>,
    /// The permanent id of its part.
    pub part: String,
    /// The body in its part.
    pub body: FeatureId,
    /// `Pump.1\Flange.2`, or the name of the body in a part.
    pub name: String,
    /// From its part to where it is.
    pub at: Transform,
    /// Hidden in the product.
    pub hidden: bool,
    /// What decides its shape and place.
    pub fingerprint: String,
    /// The names of the features of its part.
    pub names: Names,
    /// What it is if its part is a standard part.
    pub standard: Option<Arc<Choice>>,
}

/// The standard part session `s` holds, if it is one.
pub(crate) fn standard_of(s: &Session) -> Option<Arc<Choice>> {
    whole_part(&s.cx.doc).map(|(_, p)| Arc::new(p.choice.clone()))
}

/// The names of the features of the part `s` holds.
pub(crate) fn names_of(s: &Session) -> Names {
    let features = s.cx.doc.state.features.iter();
    Arc::new(features.map(|f| (f.id, f.name.clone())).collect())
}

fn is_solid(shape: &Shape) -> bool {
    shape.solid.kind() == Some(BodyKind::Solid)
}

/// The solids of a part.
pub(crate) fn of_part(
    shapes: &[Shape],
    part: &str,
    names: &Names,
    print: &str,
    standard: Option<Arc<Choice>>,
) -> Vec<PlacedBody> {
    let placed = |s: &Shape| PlacedBody {
        shown: s.feature,
        component: Vec::new(),
        part: part.to_owned(),
        body: s.feature,
        name: names.get(&s.feature).cloned().unwrap_or_default(),
        at: Transform::identity(),
        hidden: false,
        fingerprint: print.to_owned(),
        names: names.clone(),
        standard: standard.clone(),
    };
    shapes.iter().filter(|s| is_solid(s)).map(placed).collect()
}

/// `shape` shown under `id`.
fn shown_as(shape: &Shape, id: FeatureId) -> Shape {
    Shape::new(ShapeData {
        feature: id,
        solid: shape.solid.clone(),
        mesh: shape.mesh.again(),
        faces: shape.faces.clone(),
        merged: shape.merged.clone(),
        lone: shape.lone.clone(),
        moved: shape.moved,
        index: shape.index.again(),
        from: Some(shape.moved_from(&Transform::identity())),
    })
}

/// What a product needs of each of its parts.
struct PartNow {
    names: Names,
    print: String,
    not_updated: bool,
    standard: Option<Arc<Choice>>,
}

impl Source {
    /// The product session `s` holds, pointed to by `link`. `origins` says
    /// where each of its shapes comes from; `part` finds the sessions of
    /// its parts by their permanent ids.
    pub(crate) fn of_product<'a>(
        s: &Session,
        link: Link,
        origins: &[Origin],
        part: impl Fn(&str) -> Option<&'a Session>,
    ) -> Source {
        let mut parts: BTreeMap<&str, PartNow> = BTreeMap::new();
        let mut shapes = Vec::new();
        let mut placed: Vec<PlacedBody> = Vec::new();
        let mut materials = MaterialTable::default();
        for (shape, o) in s.assembly.shapes.iter().zip(origins) {
            let Some(session) = part(&o.part).filter(|_| is_solid(shape)) else {
                continue;
            };
            let now = parts.entry(o.part.as_str()).or_insert_with(|| PartNow {
                names: names_of(session),
                print: shape_print(session),
                not_updated: session.needs_update() || session.cx.build.any_failed(),
                standard: standard_of(session),
            });
            let shown = shown_id(&o.path, o.body);
            if placed.iter().any(|p| p.shown == shown) {
                continue;
            }
            let table = &session.cx.doc.state.materials;
            materials.set(Target::Body(shown), table.of_body(o.body).cloned());
            shapes.push(shown_as(shape, shown));
            placed.push(PlacedBody {
                shown,
                component: o.path.clone(),
                part: o.part.clone(),
                body: o.body,
                name: o.name.clone(),
                at: o.at,
                hidden: o.hidden,
                fingerprint: placed_print(&now.print, &o.at),
                names: now.names.clone(),
                standard: now.standard.clone(),
            });
        }
        tell_apart(&mut placed);
        let print = together(&placed);
        let not_updated = parts.values().any(|p| p.not_updated);
        let mut source = Source::new(s, link, shapes, placed, materials, print, not_updated);
        source.mechanisms = Arc::new(of_product(s, origins));
        source.absent = s.cx.constraints.absent.clone();
        // A scan can be looked at in a product, not analysed.
        for (_, o) in (s.assembly.shapes.iter().zip(origins)).filter(|(k, _)| k.is_mesh()) {
            let known = source.absent.iter().any(|a| a.instance == o.name)
                || source.placed.iter().any(|p| p.component == o.path);
            if let (false, Some(&component)) = (known, o.path.first()) {
                source.absent.push(Absent {
                    component,
                    instance: o.name.clone(),
                    why: Why::NoSolid,
                });
            }
        }
        let below = s.cx.doc.product().map_or(&[][..], |p| &p.documents);
        source.failed = below
            .iter()
            .filter_map(|l| part(&l.id))
            .find_map(|s| Some(format!("{}, {}", s.cx.doc.state.name, s.first_failure()?)));
        source
    }

    /// Is a product analysed: its solids are those of components?
    pub fn is_product(&self) -> bool {
        self.link.kind == crate::product::LinkKind::Product
    }

    /// The solids that can be analysed, with where they come from.
    pub fn placed(&self) -> &[PlacedBody] {
        &self.placed
    }

    /// Face `face` of `solid`, a solid of this document, as the analysis
    /// stores it.
    pub fn support_on(&self, lang: Lang, solid: &Shape, face: usize) -> Option<Support> {
        let placed = self.placed_as(solid.feature)?;
        solid.faces.get(face)?;
        let SubName::Face(name) = solid.name_of(SubRef::Face(face)) else {
            return None;
        };
        Some(Support {
            component: placed.component.clone(),
            body: placed.body,
            face: name,
            label: self.label(lang, solid.feature, &name),
            edge: None,
        })
    }

    /// Where the solid shown under `shown` comes from.
    pub fn placed_as(&self, shown: FeatureId) -> Option<&PlacedBody> {
        self.placed.iter().find(|p| p.shown == shown)
    }
}

/// A part with several solids gives their names too.
fn tell_apart(placed: &mut [PlacedBody]) {
    let mut count: BTreeMap<Vec<ComponentId>, usize> = BTreeMap::new();
    for p in placed.iter() {
        *count.entry(p.component.clone()).or_default() += 1;
    }
    for p in placed.iter_mut().filter(|p| count[&p.component] > 1) {
        let body = p.names.get(&p.body).cloned().unwrap_or_default();
        p.name = format!("{}\\{body}", p.name);
    }
}

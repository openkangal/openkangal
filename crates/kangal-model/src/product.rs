// SPDX-License-Identifier: AGPL-3.0-or-later
//! The product document (docs/design/assembly.md): components placed in
//! space, each an instance of a part or product document, or a component of
//! the product itself (New Component). Also the `.kproduct` file
//! (docs/format/kproduct.md).
//!
//! A product is held by a [`crate::doc::Document`] like a part: its state
//! (`DocState::product`) is part of the undo history and of the "modified"
//! test, and the document's [`crate::identity::FileMeta`] is its identity.
//! It has no features. What its components look like is resolved by the
//! workspace from the documents they refer to (`workspace_assembly.rs`).

pub use crate::asm_constraint::{
    AngleMode, Constraint, ConstraintId, ConstraintKind, ElementRef, Orientation,
};
use crate::doc::envelope;
use crate::doc::{Document, FeatureId, LoadError, Problem};
use crate::identity::FileMeta;
use crate::instance_name::short_form;
pub use crate::numbering::{number_text, number_value, Numbering};
use crate::params::ParamRef;
use glam::{DMat3, DVec3};
use kangal_kernel::transform::Transform;
pub use kangal_sketch::link::{Link, LinkKind, LinkRevision};
pub use kangal_sketch::refs::root_item;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::borrow::Cow;
use std::collections::BTreeMap;

/// The file format's name (the `format` member).
pub const FORMAT_NAME: &str = crate::name::ending::PRODUCT;
pub use kangal_sketch::link::PRODUCT_EXTENSION as EXTENSION;
/// The media type of a product file.
pub const MEDIA_TYPE: &str = crate::name::media_type!("product");
/// The uniform type identifier (Apple).
pub const UTI: &str = crate::name::type_identifier!("product");
/// The name of the file type in dialogs.
pub const FILE_TYPE_NAME: &str = concat!(crate::name::shown!(), " product");
/// Version of the `.kproduct` format written by this build.
pub const FORMAT_VERSION: u32 = 1;

/// The id of a component, unique in its product document (nested
/// components of the document included), never reused.
pub type ComponentId = u64;

/// A rigid placement: a rotation (rows of an orthonormal matrix with
/// determinant +1) and a translation in mm. The component's points are
/// `rotation * p + translation` in the frame of the product that holds it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Placement {
    pub rotation: [[f64; 3]; 3],
    pub translation: [f64; 3],
}

impl Default for Placement {
    fn default() -> Self {
        Placement::IDENTITY
    }
}

impl Placement {
    pub const IDENTITY: Placement = Placement {
        rotation: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        translation: [0.0, 0.0, 0.0],
    };

    /// A placement that only moves by `v`.
    pub fn translation(v: DVec3) -> Placement {
        Placement {
            translation: v.to_array(),
            ..Placement::IDENTITY
        }
    }

    /// The isometry, or `None` when the rotation is not a rotation
    /// (orthonormal, determinant +1) or a value is not finite.
    pub fn transform(&self) -> Option<Transform> {
        let r = self.rotation;
        let rot = DMat3::from_cols(
            DVec3::new(r[0][0], r[1][0], r[2][0]),
            DVec3::new(r[0][1], r[1][1], r[2][1]),
            DVec3::new(r[0][2], r[1][2], r[2][2]),
        );
        let t = Transform::from_parts(rot, DVec3::from_array(self.translation))?;
        (rot.determinant() > 0.0).then_some(t)
    }

    pub fn from_transform(t: &Transform) -> Placement {
        let m = t.rot;
        Placement {
            rotation: [
                [m.x_axis.x, m.y_axis.x, m.z_axis.x],
                [m.x_axis.y, m.y_axis.y, m.z_axis.y],
                [m.x_axis.z, m.y_axis.z, m.z_axis.z],
            ],
            translation: t.translation.to_array(),
        }
    }
}

/// What a component is an instance of.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Source {
    /// A part or product document, by its permanent id (a [`Link`] of the
    /// product's `documents` table).
    Document(String),
    /// A component of this product that has no file of its own (made by
    /// New Component): a sub-product stored in the product's file.
    Component {
        /// Its name (part number): `Product2`.
        name: String,
        components: Vec<Component>,
    },
}

/// One instance in a product.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Component {
    pub id: ComponentId,
    /// The instance name: `Bracket.1`. Unique among its siblings.
    pub instance: String,
    /// Where the instance is, in the frame of the product that holds it.
    #[serde(default)]
    pub placement: Placement,
    pub source: Source,
    /// The number Generate Numbering gave it: `1`, `2`, or `A`, `B`; the same
    /// for every instance of one document.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
    /// The colour the instance shows in this product, over its document's own:
    /// `[r, g, b]`, 0 to 255. STEP export writes it as the instance's style.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
    /// How much of its faces is there, percent, over what its document says:
    /// 100 opaque, less lets what lies behind through.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<u8>,
    /// Hide/Show in this product: a hidden instance is not drawn and not picked
    /// in the view.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    /// Switched off: it is not there for the view, clash, constraints, files,
    /// lists and masses (component_state.rs).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub off: bool,
    /// Not loaded: its document is not opened, the view shows its box
    /// (unloaded.rs).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unloaded: bool,
    /// Lists, balloons and costs leave it out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub not_listed: bool,
    /// Masses leave it out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub weightless: bool,
    /// It is never put together as such: lists count its parts in its place.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lifted: bool,
    /// The mass typed for it, kg, in place of what its solids weigh.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mass: Option<f64>,
    /// An instance of a product document whose own components move apart from
    /// it (asm_flexible.rs).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flexible: bool,
    /// Where a flexible instance has the components at the top of its document,
    /// each in the frame of the instance.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inner: Vec<crate::asm_constraint::Member>,
    /// The row of the part's design table, or the version of the product
    /// document, this instance shows (variant.rs); none: the document as it
    /// stands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub which: Option<crate::variant::Which>,
    #[serde(flatten, default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

impl Component {
    /// The components below it (a component of this product's own).
    pub fn children(&self) -> &[Component] {
        match &self.source {
            Source::Component { components, .. } => components,
            Source::Document(_) => &[],
        }
    }

    /// The document id it is an instance of, if it is one of a document.
    pub fn document(&self) -> Option<&str> {
        match &self.source {
            Source::Document(id) => Some(id),
            Source::Component { .. } => None,
        }
    }

    /// The id of what it shows: its document's, or that of the variant of it
    /// (`variant.rs`).
    pub fn shown_id(&self) -> Option<Cow<'_, str>> {
        let id = self.document()?;
        Some(match &self.which {
            Some(which) => Cow::Owned(which.id_of(id)),
            None => Cow::Borrowed(id),
        })
    }
}

/// What a product document holds. Kept in `DocState::product`, so every
/// change is undoable and counts as a modification.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Product {
    /// The id the next component gets.
    pub next_id: ComponentId,
    /// The documents the components point to.
    #[serde(default)]
    pub documents: Vec<Link>,
    /// The assembly constraints (asm_constraint.rs), in tree order. Their
    /// ids come from `next_id` too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub constraints: Vec<Constraint>,
    /// The mechanisms (kinematics/). Their ids and their joints' come from
    /// `next_id` too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mechanisms: Vec<crate::kinematics::Mechanism>,
    /// The holes drilled in the product (product_cuts/). Their ids come from
    /// `next_id` too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cuts: Vec<crate::product_cuts::ProductCut>,
    /// The welds between its parts (welds/). Their ids come from `next_id` too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub welds: Vec<crate::welds::Seam>,
    /// The number the next weld gets, at least; 0: none was ever made.
    #[serde(default, skip_serializing_if = "no_weld")]
    pub next_weld: u32,
    /// Rows and mirrored components that follow (asm_follow/), in tree order.
    /// Their ids come from `next_id` too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub features: Vec<crate::asm_follow::ProductFeature>,
    /// The last clash check kept with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clash: Option<crate::clash::KeptCheck>,
    /// More checks, each by its name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub more_checks: Vec<crate::clash::KeptCheck>,
    /// Ways of taking it apart (taking_apart/), and cuts to look into it
    /// (kept_cuts.rs). Neither moves anything.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub explosions: Vec<crate::taking_apart::Explosion>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sections: Vec<crate::kept_cuts::KeptCut>,
    /// The components at the top of the product, in tree order.
    #[serde(default)]
    pub components: Vec<Component>,
    /// The numbers Generate Numbering ever gave, by what they are of
    /// (`Product::number_key`). One whose part is gone stays, so that no other
    /// part gets it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub numbers: BTreeMap<String, String>,
    /// Its versions (product_versions.rs); the product stands as one of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub versions: Option<crate::product_versions::Versions>,
    /// What is known of the documents without opening them, by the id of what
    /// a component shows, and the rule that last said which ones are loaded
    /// (unloaded.rs).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub cards: BTreeMap<String, crate::unloaded::Card>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub load_rule: Option<crate::unloaded::LoadRule>,
    /// The Definition property of the product.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub definition: Option<String>,
    /// The Source property: made here or bought.
    #[serde(default, skip_serializing_if = "SourceKind::is_unknown")]
    pub source: SourceKind,
    #[serde(flatten, default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

/// Where a product comes from (the Source property).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SourceKind {
    #[default]
    Unknown,
    Made,
    Bought,
}

impl SourceKind {
    pub const ALL: [SourceKind; 3] = [SourceKind::Unknown, SourceKind::Made, SourceKind::Bought];
    /// The dialog's choice keys, in the order of [`Self::ALL`].
    pub const KEYS: &'static [&'static str] = &[
        "prop_source_unknown",
        "prop_source_made",
        "prop_source_bought",
    ];

    pub fn is_unknown(&self) -> bool {
        *self == SourceKind::Unknown
    }

    pub fn index(self) -> usize {
        self as usize
    }
}

/// Where a component lies in a product: the list of its siblings and its
/// index there.
fn find_in(list: &[Component], id: ComponentId) -> Option<&Component> {
    for c in list {
        if c.id == id {
            return Some(c);
        }
        if let Some(found) = find_in(c.children(), id) {
            return Some(found);
        }
    }
    None
}

fn find_in_mut(list: &mut [Component], id: ComponentId) -> Option<&mut Component> {
    for c in list {
        if c.id == id {
            return Some(c);
        }
        if let Source::Component { components, .. } = &mut c.source {
            if let Some(found) = find_in_mut(components, id) {
                return Some(found);
            }
        }
    }
    None
}

fn remove_in(list: &mut Vec<Component>, id: ComponentId) -> Option<Component> {
    if let Some(i) = list.iter().position(|c| c.id == id) {
        return Some(list.remove(i));
    }
    for c in list.iter_mut() {
        if let Source::Component { components, .. } = &mut c.source {
            if let Some(gone) = remove_in(components, id) {
                return Some(gone);
            }
        }
    }
    None
}

fn walk<'a>(list: &'a [Component], out: &mut Vec<&'a Component>) {
    for c in list {
        out.push(c);
        walk(c.children(), out);
    }
}

/// An empty product; the first component gets id 1.
impl Default for Product {
    fn default() -> Product {
        Product::new()
    }
}

fn no_weld(n: &u32) -> bool {
    *n == 0
}

impl Product {
    pub fn new() -> Product {
        Product {
            next_id: 1,
            constraints: Vec::new(),
            mechanisms: Vec::new(),
            cuts: Vec::new(),
            welds: Vec::new(),
            next_weld: 0,
            features: Vec::new(),
            clash: None,
            more_checks: Vec::new(),
            explosions: Vec::new(),
            sections: Vec::new(),
            documents: Vec::new(),
            components: Vec::new(),
            numbers: BTreeMap::new(),
            versions: None,
            cards: BTreeMap::new(),
            load_rule: None,
            definition: None,
            source: SourceKind::Unknown,
            extra: Map::new(),
        }
    }

    /// Every component of the document, nested ones included, depth first.
    pub fn all(&self) -> Vec<&Component> {
        let mut out = Vec::new();
        walk(&self.components, &mut out);
        out
    }

    pub fn component(&self, id: ComponentId) -> Option<&Component> {
        find_in(&self.components, id)
    }

    pub fn component_mut(&mut self, id: ComponentId) -> Option<&mut Component> {
        find_in_mut(&mut self.components, id)
    }

    /// The components directly below `parent` (`None`: the product itself).
    pub fn children(&self, parent: Option<ComponentId>) -> Option<&[Component]> {
        match parent {
            None => Some(&self.components),
            Some(id) => match &self.component(id)?.source {
                Source::Component { components, .. } => Some(components),
                Source::Document(_) => None,
            },
        }
    }

    pub(crate) fn children_mut(
        &mut self,
        parent: Option<ComponentId>,
    ) -> Option<&mut Vec<Component>> {
        match parent {
            None => Some(&mut self.components),
            Some(id) => match &mut self.component_mut(id)?.source {
                Source::Component { components, .. } => Some(components),
                Source::Document(_) => None,
            },
        }
    }

    /// Where component `id` is in the frame of the product: its placement
    /// carried by those of the components that hold it.
    pub fn world(&self, id: ComponentId) -> Option<Transform> {
        if crate::asm_flexible::inner_of(id).is_some() {
            return self.inner_world(id);
        }
        let mut t = self.component(id)?.placement.transform()?;
        let mut at = id;
        while let Some(parent) = self.parent_of(at) {
            t = t.then(&self.component(parent)?.placement.transform()?);
            at = parent;
        }
        Some(t)
    }

    /// Puts component `id` at `world` (in the frame of the product): its
    /// placement becomes `world` seen from the component that holds it.
    pub fn set_world(&mut self, id: ComponentId, world: &Transform) -> bool {
        if crate::asm_flexible::inner_of(id).is_some() {
            return self.set_inner_world(id, world);
        }
        let parent = match self.parent_of(id) {
            Some(p) => match self.world(p) {
                Some(t) => t,
                None => return false,
            },
            None => Transform::identity(),
        };
        let local = world.then(&parent.inverse());
        match self.component_mut(id) {
            Some(c) => {
                c.placement = Placement::from_transform(&local);
                true
            }
            None => false,
        }
    }

    /// The component at the top of the product that holds `id` (`id`
    /// itself at the top).
    pub fn top_of(&self, id: ComponentId) -> ComponentId {
        let mut at = id;
        while let Some(parent) = self.parent_of(at) {
            at = parent;
        }
        at
    }

    /// The component just below `owner` (the product at the top for
    /// `None`) that holds `id`, `id` itself among them; `None` when `id`
    /// is not below `owner`.
    pub fn child_in(&self, owner: Option<ComponentId>, id: ComponentId) -> Option<ComponentId> {
        // A component inside a flexible instance counts as one beside it.
        if let Some((holder, _)) = crate::asm_flexible::inner_of(id) {
            let top = self.child_in(owner, holder)?;
            return Some(if top == holder { id } else { top });
        }
        self.component(id)?;
        let mut at = id;
        loop {
            let parent = self.parent_of(at);
            if parent == owner {
                return Some(at);
            }
            at = parent?;
        }
    }

    /// The products a constraint can belong to, the deepest first: the
    /// sub-products that own one, then the product at the top.
    pub fn owners(&self) -> Vec<Option<ComponentId>> {
        let depth = |c: ComponentId| {
            let (mut n, mut at) = (0, c);
            while let Some(p) = self.parent_of(at) {
                n += 1;
                at = p;
            }
            n
        };
        let mut list: Vec<ComponentId> = self.constraints.iter().filter_map(|k| k.owner).collect();
        list.sort_by_key(|&c| (std::cmp::Reverse(depth(c)), c));
        list.dedup();
        let mut out: Vec<Option<ComponentId>> = list.into_iter().map(Some).collect();
        out.push(None);
        out
    }

    /// Whether an active Fix constraint of product `owner` holds `id` or
    /// a component below it: the component stays where it is in `owner`.
    pub fn fixed_in(&self, owner: Option<ComponentId>, id: ComponentId) -> bool {
        self.constraints.iter().any(|k| {
            k.active
                && k.owner == owner
                && matches!(k.kind, ConstraintKind::Fix { component, .. }
                    if self.child_in(Some(id), component).is_some() || component == id)
        })
    }

    /// The fixed component that keeps `id` from moving: `id` itself or one
    /// below it.
    pub fn fixed_within(&self, id: ComponentId) -> Option<&Component> {
        let c = self.component(id)?;
        if self.is_fixed(id) {
            return Some(c);
        }
        c.children().iter().find_map(|k| self.fixed_within(k.id))
    }

    /// Whether an active Fix constraint holds component `id`.
    pub fn is_fixed(&self, id: ComponentId) -> bool {
        self.fix_of(id).is_some_and(|c| c.active)
    }

    /// The Fix constraint of component `id`, if it has one.
    pub fn fix_of(&self, id: ComponentId) -> Option<&Constraint> {
        self.constraints
            .iter()
            .find(|c| matches!(c.kind, ConstraintKind::Fix { component, .. } if component == id))
    }

    /// A Fix constraint on component `id` where it is now: in space (the
    /// default), with its placement in the product's frame.
    pub fn fix_here(&self, id: ComponentId) -> ConstraintKind {
        ConstraintKind::Fix {
            component: id,
            at: self.world(id).map(|t| Placement::from_transform(&t)),
        }
    }

    /// Where the active Fix in space of component `id` wants it, in the
    /// product's frame, when it is not there now.
    pub fn fix_moved(&self, id: ComponentId) -> Option<Transform> {
        let k = self.fix_of(id).filter(|k| k.active)?;
        if self.rests(k) {
            return None;
        }
        let ConstraintKind::Fix { at: Some(at), .. } = k.kind else {
            return None;
        };
        let want = at.transform()?;
        let now = self.world(id)?;
        let same = now.rot.abs_diff_eq(want.rot, 1e-9)
            && now.translation.abs_diff_eq(want.translation, 1e-7);
        (!same).then_some(want)
    }

    pub fn constraint(&self, id: ConstraintId) -> Option<&Constraint> {
        self.constraints.iter().find(|c| c.id == id)
    }

    pub fn constraint_mut(&mut self, id: ConstraintId) -> Option<&mut Constraint> {
        self.constraints.iter_mut().find(|c| c.id == id)
    }

    /// Adds a constraint of `kind` on `elements`, named after its kind
    /// (`Coincidence.1`, ...: the first number free); returns its id.
    pub fn add_constraint(
        &mut self,
        kind: ConstraintKind,
        elements: Vec<ElementRef>,
    ) -> ConstraintId {
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        let base = kind.name();
        let name = (1..)
            .map(|k| format!("{base}.{k}"))
            .find(|n| !self.constraints.iter().any(|c| &c.name == n))
            .expect("a free name");
        self.constraints.push(Constraint {
            id,
            name,
            kind,
            elements,
            active: true,
            owner: None,
            members: Vec::new(),
            limits: None,
            tangent: None,
            extra: Map::new(),
        });
        id
    }

    /// Drops the constraints whose components are gone.
    pub fn prune_constraints(&mut self) {
        let ids: Vec<ComponentId> = self.all().iter().map(|c| c.id).collect();
        // A Fix Together loses the member gone and stays while it still
        // holds two.
        for c in &mut self.constraints {
            if c.kind == crate::asm_constraint::ConstraintKind::FixTogether {
                c.members.retain(|m| ids.contains(&m.component));
            }
        }
        self.constraints.retain(|c| {
            c.components().iter().all(|k| ids.contains(k))
                && (c.kind != crate::asm_constraint::ConstraintKind::FixTogether
                    || c.members.len() >= 2)
        });
        self.prune_mechanisms(&ids);
        self.prune_cuts(&ids);
        self.prune_seams(&ids);
        self.prune_features(&ids);
    }

    /// The component that holds `id` (`None` for a component at the top).
    pub fn parent_of(&self, id: ComponentId) -> Option<ComponentId> {
        if let Some((holder, _)) = crate::asm_flexible::inner_of(id) {
            return Some(holder);
        }
        self.all()
            .into_iter()
            .find(|c| c.children().iter().any(|k| k.id == id))
            .map(|c| c.id)
    }

    pub fn link(&self, id: &str) -> Option<&Link> {
        self.documents.iter().find(|l| l.id == id)
    }

    /// The name of what component `c` is an instance of (its part number),
    /// as the product recorded it.
    pub fn reference_name<'a>(&'a self, c: &'a Component) -> &'a str {
        match &c.source {
            Source::Document(id) => self.link(id).map_or("?", Link::part_number),
            Source::Component { name, .. } => name,
        }
    }

    /// The instance name the next instance of `name` gets below `parent`:
    /// `name.n`, n one more than the highest number in use there.
    pub fn next_instance(&self, parent: Option<ComponentId>, name: &str) -> String {
        let prefix = format!("{name}.");
        let n = self
            .children(parent)
            .unwrap_or_default()
            .iter()
            .filter_map(|c| c.instance.strip_prefix(&prefix)?.parse::<u32>().ok())
            .max()
            .unwrap_or(0);
        format!("{name}.{}", n + 1)
    }

    /// What the next instance of `document` below `parent` is numbered
    /// under: the part number, or the short form of it that the instances
    /// there have.
    fn numbered_under(
        &self,
        parent: Option<ComponentId>,
        document: &str,
        part_number: &str,
    ) -> String {
        let there = self.children(parent).unwrap_or_default().iter();
        there
            .filter(|c| c.document() == Some(document))
            .find_map(|c| short_form(&c.instance, part_number))
            .unwrap_or(part_number)
            .to_owned()
    }

    /// Adds an instance of `link` below `parent` (the product or a
    /// component of its own) at `placement`, recording the link. `None`
    /// when `parent` is not a component of the product's own.
    pub fn insert_document(
        &mut self,
        parent: Option<ComponentId>,
        link: Link,
        placement: Placement,
    ) -> Option<ComponentId> {
        let name = self.numbered_under(parent, &link.id, link.part_number());
        self.insert_named(parent, link, placement, &name)
    }

    /// [`Product::insert_document`] with the instance numbered under `name`
    /// and not under the part number.
    pub fn insert_named(
        &mut self,
        parent: Option<ComponentId>,
        link: Link,
        placement: Placement,
        name: &str,
    ) -> Option<ComponentId> {
        self.children(parent)?;
        let instance = self.next_instance(parent, name);
        let doc = link.id.clone();
        match self.documents.iter_mut().find(|l| l.id == link.id) {
            Some(known) => {
                known.name = link.name;
                known.part_number = link.part_number;
                known.kind = link.kind;
                if link.path.is_some() {
                    known.path = link.path;
                }
            }
            None => self.documents.push(link),
        }
        self.push(parent, instance, placement, Source::Document(doc))
    }

    /// Adds a component of the product's own (New Component) named `name`.
    pub fn insert_component(
        &mut self,
        parent: Option<ComponentId>,
        name: String,
    ) -> Option<ComponentId> {
        self.children(parent)?;
        let instance = self.next_instance(parent, &name);
        self.push(
            parent,
            instance,
            Placement::IDENTITY,
            Source::Component {
                name,
                components: Vec::new(),
            },
        )
    }

    fn push(
        &mut self,
        parent: Option<ComponentId>,
        instance: String,
        placement: Placement,
        source: Source,
    ) -> Option<ComponentId> {
        let id = self.next_id.max(1);
        let mut made = Component {
            id,
            instance,
            placement,
            source,
            number: None,
            color: None,
            opacity: None,
            hidden: false,
            off: false,
            unloaded: false,
            not_listed: false,
            weightless: false,
            lifted: false,
            mass: None,
            flexible: false,
            inner: Vec::new(),
            which: None,
            extra: Map::new(),
        };
        // One that was numbered before has its number again.
        made.number = self.held_number(parent, &made).map(str::to_owned);
        self.children_mut(parent)?.push(made);
        self.next_id = id + 1;
        Some(id)
    }

    /// Puts the components below `parent` in the order `order` (Graph Tree
    /// Reordering): `order` must hold each of them once. False, nothing
    /// changed, otherwise.
    pub fn reorder(&mut self, parent: Option<ComponentId>, order: &[ComponentId]) -> bool {
        let Some(list) = self.children_mut(parent) else {
            return false;
        };
        if order.len() != list.len()
            || list.iter().any(|c| !order.contains(&c.id))
            || (1..order.len()).any(|i| order[..i].contains(&order[i]))
        {
            return false;
        }
        list.sort_by_key(|c| order.iter().position(|&o| o == c.id));
        true
    }

    /// Adds a copy of component `id` beside it at `placement` (Define
    /// Multi Instantiation): a new instance of the same document, or for
    /// a component of the product's own a copy of it and of what is below
    /// it, every copy with a new id. The copy is named as the next
    /// instance of its reference. Constraints are not copied.
    pub fn copy_component(&mut self, id: ComponentId, placement: Placement) -> Option<ComponentId> {
        fn renumber(c: &mut Component, next: &mut ComponentId) {
            c.id = *next;
            *next += 1;
            if let Source::Component { components, .. } = &mut c.source {
                for k in components {
                    renumber(k, next);
                }
            }
        }
        let parent = self.parent_of(id);
        let original = self.component(id)?;
        let reference = self.reference_name(original);
        let name = match original.document() {
            Some(document) => self.numbered_under(parent, document, reference),
            None => reference.to_owned(),
        };
        let instance = self.next_instance(parent, &name);
        let mut copy = original.clone();
        let mut next = self.next_id.max(1);
        renumber(&mut copy, &mut next);
        copy.instance = instance;
        copy.placement = placement;
        let new = copy.id;
        self.children_mut(parent)?.push(copy);
        self.next_id = next;
        Some(new)
    }

    /// Removes component `id` with what is below it, and the links no
    /// component uses any more.
    pub fn remove(&mut self, id: ComponentId) -> Option<Component> {
        let gone = remove_in(&mut self.components, id)?;
        self.prune_links();
        self.prune_constraints();
        Some(gone)
    }

    /// Takes component `id` out of the tree and leaves all else as it is.
    pub(crate) fn take_component(&mut self, id: ComponentId) -> Option<Component> {
        remove_in(&mut self.components, id)
    }

    /// Drops the links no component uses.
    pub fn prune_links(&mut self) {
        let used: Vec<String> = self
            .all()
            .iter()
            .filter_map(|c| c.document().map(str::to_owned))
            .collect();
        self.documents.retain(|l| used.contains(&l.id));
    }

    /// The ids of the documents the product points to directly.
    pub fn document_ids(&self) -> Vec<&str> {
        self.documents.iter().map(|l| l.id.as_str()).collect()
    }

    /// Does the product hold together? Ids unique and below `next_id`,
    /// every document a component names in the table, placements rigid,
    /// instance names unique among siblings.
    pub fn check(&self) -> Result<(), Problem> {
        let problem = |key: &'static str, detail: String| Problem::Product { key, detail };
        let all = self.all();
        let mut seen = Vec::with_capacity(all.len());
        for c in &all {
            if seen.contains(&c.id) {
                return Err(problem("chk_component_duplicate", c.id.to_string()));
            }
            seen.push(c.id);
            if c.id >= self.next_id {
                return Err(problem("chk_component_next_id", c.id.to_string()));
            }
            if c.mass.is_some() && c.typed_mass().is_none() {
                return Err(problem("chk_component_mass", c.instance.clone()));
            }
            if c.placement.transform().is_none()
                || c.inner.iter().any(|m| m.at.transform().is_none())
            {
                return Err(problem("chk_component_placement", c.instance.clone()));
            }
            if let Some(doc) = c.document() {
                if self.link(doc).is_none() {
                    return Err(problem("chk_component_document", c.instance.clone()));
                }
            }
        }
        let mut lists = vec![&self.components[..]];
        lists.extend(all.iter().map(|c| c.children()));
        for list in lists {
            for (i, c) in list.iter().enumerate() {
                if list[..i].iter().any(|o| o.instance == c.instance) {
                    return Err(problem("chk_component_instance", c.instance.clone()));
                }
            }
        }
        let mut ids: Vec<&str> = self.document_ids();
        ids.sort_unstable();
        if ids.windows(2).any(|w| w[0] == w[1]) {
            return Err(problem("chk_component_link", String::new()));
        }
        for k in &self.constraints {
            if seen.contains(&k.id) {
                return Err(problem("chk_constraint_duplicate", k.id.to_string()));
            }
            seen.push(k.id);
            if k.id >= self.next_id {
                return Err(problem("chk_component_next_id", k.id.to_string()));
            }
            if k.components().iter().any(|c| self.component(*c).is_none()) {
                return Err(problem("chk_constraint_component", k.name.clone()));
            }
            if !k.kind.takes(k.elements.len()) {
                return Err(problem("chk_constraint_elements", k.name.clone()));
            }
            let fits = |l| crate::asm_limits::check(&k.kind, l).is_ok();
            if k.limits.is_some_and(|l| k.value().is_none() || !fits(l)) {
                return Err(problem("chk_constraint_limits", k.name.clone()));
            }
        }
        if self.versions.as_ref().is_some_and(|v| !v.holds_together()) {
            return Err(problem("chk_product_versions", String::new()));
        }
        self.check_mechanisms(&mut seen)
            .and_then(|()| self.check_cuts(&mut seen))
            .and_then(|()| self.check_seams(&mut seen))
            .map_err(|(key, detail)| problem(key, detail))?;
        self.check_features(&mut seen)
            .map_err(|name| problem("chk_product_feature", name))
    }
}

// ---- the shapes of a product view ------------------------------------------------------

/// The bits of a view id that hold the component; the bits above count the
/// solids of one part of that component (a part with several bodies), and
/// above them the part's number among the leaf parts of a component that
/// is a sub-product document (0 for a component that is a part). A view
/// id stays below the flag bits (`CONTEXT_BIT` and up).
const COMPONENT_BITS: u32 = 32;
const SOLID_BITS: u32 = 14;
const LEAF_BITS: u32 = 13;

/// The bit of the ids that stand for a constraint in a selection (a row of
/// the Constraints node), above every view id.
const CONSTRAINT_BIT: u64 = 1 << 61;

/// What a selection holds for constraint `id`.
pub fn constraint_item(id: ConstraintId) -> FeatureId {
    FeatureId(id | CONSTRAINT_BIT)
}

/// The constraint a selected id stands for, if it is one.
pub fn constraint_of(f: FeatureId) -> Option<ConstraintId> {
    (f.0 & CONSTRAINT_BIT != 0).then_some(f.0 & !CONSTRAINT_BIT)
}

const CONTEXT_BIT: u64 = 1 << 59;

/// The id of shape `n` of the context a part is edited in (the other
/// components of its product, in-context.md): it is no feature of the
/// part.
pub fn context_item(n: usize) -> FeatureId {
    FeatureId(n as u64 | CONTEXT_BIT)
}

/// Is `f` a shape of the context a part is edited in?
pub fn is_context_item(f: FeatureId) -> bool {
    f.0 & CONTEXT_BIT != 0 && f.0 & (CONSTRAINT_BIT | ROOT_BIT) == 0
}

/// The index of context shape `f` (`context_item`).
pub fn context_index(f: FeatureId) -> Option<usize> {
    is_context_item(f).then_some((f.0 & !CONTEXT_BIT) as usize)
}

use kangal_sketch::refs::ROOT_BIT;

/// Does selected id `f` stand for the product itself?
pub fn is_root_item(f: FeatureId) -> bool {
    f == root_item()
}

/// The id the view gives solid `k` of component or part `c` (`part_id`):
/// the component's own id for its first solid, so selecting the component
/// in the tree selects what the view shows of it.
pub fn view_id(c: ComponentId, k: u64) -> FeatureId {
    FeatureId(c | (k.min((1 << SOLID_BITS) - 1) << COMPONENT_BITS))
}

/// The component of `p` that view or tree id `id` stands for. None for
/// the ids of a constraint (a row of the Constraints node), the product
/// itself and a shape of the context a part is edited in: their low bits
/// are no component, though they may equal one's id.
pub fn component_at(p: &Product, id: FeatureId) -> Option<&Component> {
    if id.0 & (CONSTRAINT_BIT | ROOT_BIT | CONTEXT_BIT) != 0 {
        return None;
    }
    p.component(component_of(id))
}

/// The component a view id belongs to.
pub fn component_of(id: FeatureId) -> ComponentId {
    id.0 & ((1 << COMPONENT_BITS) - 1)
}

/// Leaf part `leaf` of component `c` (a sub-product document's parts are
/// numbered in the order they are shown): `c` itself for leaf 0. What Check
/// Clash pairs, since parts of one sub-product clash with each other.
pub fn part_id(c: ComponentId, leaf: u64) -> u64 {
    c | (leaf.min((1 << LEAF_BITS) - 1) << (COMPONENT_BITS + SOLID_BITS))
}

/// The bits a view id may use: everything below the flag bits
/// (`CONTEXT_BIT` and up).
const VIEW_BITS: u64 = (1 << (COMPONENT_BITS + SOLID_BITS + LEAF_BITS)) - 1;

/// The leaf part (`part_id`) a view id belongs to. The flag bits of a
/// selection id (a constraint row, the product, a context shape) are no
/// part of it: they never leak into the leaf number (review R10).
pub fn part_of(id: FeatureId) -> u64 {
    id.0 & VIEW_BITS & !(((1 << SOLID_BITS) - 1) << COMPONENT_BITS)
}

/// The number among its component's leaf parts of the part a view id
/// belongs to (`part_id`).
pub fn leaf_of(id: FeatureId) -> u64 {
    part_of(id) >> (COMPONENT_BITS + SOLID_BITS)
}

// ---- file locations --------------------------------------------------------------------

fn windows_like(s: &str) -> bool {
    s.contains('\\') || s.get(1..2) == Some(":")
}

/// The folder of a file location (`C:\a\b.kpart` -> `C:\a`), or `None`
/// when the location names no folder.
pub fn folder_of(location: &str) -> Option<&str> {
    location.rfind(['/', '\\']).map(|i| &location[..i])
}

/// The file name of a location.
pub fn file_name(location: &str) -> &str {
    location.rsplit(['/', '\\']).next().unwrap_or(location)
}

fn is_absolute(path: &str) -> bool {
    path.starts_with('/') || path.starts_with('\\') || path.get(1..2) == Some(":")
}

/// `location` when no file is there, else the first free name beside it:
/// `Part1.kpart`, then `Part1-2.kpart`, `Part1-3.kpart`... `exists`
/// tells whether a file is at a location (front ends: their storage).
pub fn free_location(location: &str, mut exists: impl FnMut(&str) -> bool) -> String {
    if !exists(location) {
        return location.to_owned();
    }
    let name = file_name(location);
    let folder = &location[..location.len() - name.len()];
    let (stem, ext) = match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => (stem, format!(".{ext}")),
        _ => (name, String::new()),
    };
    (2..)
        .map(|n| format!("{folder}{stem}-{n}{ext}"))
        .find(|l| !exists(l))
        .expect("a free name")
}

/// `folder` joined with the relative `path` (whose separators are `/`),
/// written with the separator `folder` uses. An absolute `path` is itself.
pub fn join(folder: &str, path: &str) -> String {
    if is_absolute(path) {
        return path.to_owned();
    }
    let sep = if windows_like(folder) { '\\' } else { '/' };
    let mut parts: Vec<&str> = folder.split(['/', '\\']).collect();
    for piece in path.split('/') {
        match piece {
            "" | "." => {}
            ".." if parts
                .last()
                .is_some_and(|l| !l.is_empty() && *l != ".." && !l.ends_with(':')) =>
            {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    parts.join(&sep.to_string())
}

/// The path of `location` relative to `folder`, with `/` between folders,
/// or `None` when there is none (another drive, a location without a
/// folder).
pub fn relative(folder: &str, location: &str) -> Option<String> {
    let fold = windows_like(folder) || windows_like(location);
    let key = |s: &str| if fold { s.to_lowercase() } else { s.to_owned() };
    let from: Vec<&str> = folder.split(['/', '\\']).collect();
    let to: Vec<&str> = location.split(['/', '\\']).collect();
    // Two different roots (drives, or one rooted and one not): no path.
    let rooted = |s: &str| is_absolute(s);
    if to.len() < 2
        || from.is_empty()
        || rooted(folder) != rooted(location)
        || (rooted(folder) && key(from[0]) != key(to[0]))
    {
        return None;
    }
    let common = from
        .iter()
        .zip(&to)
        .take_while(|(a, b)| key(a) == key(b))
        .count()
        .min(to.len() - 1);
    let mut parts: Vec<&str> = vec![".."; from.len() - common];
    parts.extend(&to[common..]);
    Some(parts.join("/"))
}

// ---- the file --------------------------------------------------------------------------

/// The `document` member of a product file.
#[derive(Serialize, Deserialize)]
struct Body {
    name: String,
    /// The product's part number when it is not its name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    part_number: Option<String>,
    /// The standard properties beside the part number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    nomenclature: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    revision: Option<String>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    custom: std::collections::BTreeMap<String, String>,
    /// User parameters and formulas; a constraint's value is the `Feature`
    /// reference whose `feature` is the constraint's id.
    #[serde(default, skip_serializing_if = "crate::params::Parameters::is_empty")]
    parameters: crate::params::Parameters,
    /// The named views (`DocState::views`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    views: Vec<crate::named_views::NamedView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    units: Option<crate::units::UnitSystem>,
    /// The sheets as they were last ordered (`DocState::shop`).
    #[serde(
        default,
        skip_serializing_if = "crate::shop_notes::ShopNotes::is_empty"
    )]
    shop: crate::shop_notes::ShopNotes,
    #[serde(flatten)]
    product: Product,
}

fn map_ref(
    r: &crate::params::ParamRef,
    f: &dyn Fn(FeatureId) -> FeatureId,
) -> crate::params::ParamRef {
    use crate::params::ParamRef;
    match r {
        ParamRef::Feature { feature, path } => ParamRef::feature(f(*feature), path.clone()),
        other => other.clone(),
    }
}

/// `product` with the parameters its versions set passed through `f`, as
/// [`map_param_ids`] does.
fn map_version_ids(mut product: Product, f: &dyn Fn(FeatureId) -> FeatureId) -> Product {
    if let Some(v) = &mut product.versions {
        *v = v.with_refs(&|r| map_ref(r, f));
    }
    product
}

/// `params` with every feature reference's id passed through `f`: in the
/// document a constraint's value is a reference to its selection id
/// (`constraint_item`), in the file to the constraint's own id.
fn map_param_ids(
    params: &crate::params::Parameters,
    f: &dyn Fn(FeatureId) -> FeatureId,
) -> crate::params::Parameters {
    use crate::params::expr;
    let map = |r: &ParamRef| map_ref(r, f);
    let mut out = params.clone();
    for rel in &mut out.relations {
        rel.target = map(&rel.target);
        if let Ok(e) = expr::parse(&rel.formula, &|_| None) {
            rel.formula = e.map_refs(&map).print(&expr::stored_ref);
        }
    }
    out
}

/// The format a document text says it is (`kpart`, `kproduct`), if
/// it is a JSON object with a `format` member.
pub fn format_of(text: &str) -> Option<String> {
    let value: Value = serde_json::from_str(crate::format::without_bom(text)).ok()?;
    value.get("format")?.as_str().map(str::to_owned)
}

/// The permanent id and the format of a document text, without reading
/// the rest of it (to find a linked document among files).
pub fn identity_of(text: &str) -> Option<(String, String)> {
    let value: Value = serde_json::from_str(crate::format::without_bom(text)).ok()?;
    let format = value.get("format")?.as_str()?.to_owned();
    let id = value.get("id")?.as_str()?.to_owned();
    Some((id, format))
}

/// The product as `.kproduct` text, saved at `now`.
pub fn to_json_at(doc: &Document, now: Option<&str>) -> String {
    let mut file = Map::new();
    file.insert("format".into(), FORMAT_NAME.into());
    file.insert("version".into(), FORMAT_VERSION.into());
    doc.meta.write_envelope(&mut file, now);
    let in_file = |f: FeatureId| constraint_of(f).map_or(f, FeatureId);
    let body = Body {
        name: doc.state.name.clone(),
        part_number: doc
            .state
            .properties
            .part_number
            .clone()
            .filter(|t| *t != doc.state.name && !t.trim().is_empty()),
        description: doc.state.properties.description.clone(),
        nomenclature: doc.state.properties.nomenclature.clone(),
        revision: doc.state.properties.revision.clone(),
        custom: doc.state.properties.custom.clone(),
        parameters: map_param_ids(&doc.state.parameters, &in_file),
        views: doc.state.views.clone(),
        units: doc.state.units,
        shop: doc.state.shop.clone(),
        product: map_version_ids(
            doc.state.product.as_deref().cloned().unwrap_or_default(),
            &in_file,
        ),
    };
    file.insert(
        "document".into(),
        serde_json::to_value(&body).expect("a product is always serialisable"),
    );
    serde_json::to_string_pretty(&Value::Object(file)).expect("a product is always serialisable")
}

/// Reads `.kproduct` text and checks it.
pub fn read(text: &str) -> Result<Document, LoadError> {
    let file = envelope::open(text, FORMAT_NAME, FORMAT_VERSION)?;
    let Some(envelope) = file.as_object() else {
        return Err("err_file_format".into());
    };
    let body: Body = serde_json::from_value(file["document"].clone())
        .map_err(|_| LoadError::from("err_file_format"))?;
    let meta = FileMeta::from_envelope(envelope);
    let mut doc = Document::new_product(body.name);
    doc.state.properties.part_number = body.part_number;
    doc.state.properties.description = body.description;
    doc.state.properties.nomenclature = body.nomenclature;
    doc.state.properties.revision = body.revision;
    doc.state.properties.custom = body.custom;
    doc.state.parameters = map_param_ids(&body.parameters, &|f| constraint_item(f.0));
    doc.state.views = body.views;
    doc.state.units = body.units;
    doc.state.shop = body.shop;
    doc.meta = meta;
    let product = map_version_ids(body.product, &|f| constraint_item(f.0));
    doc.state.product = Some(product.into());
    if let Some(p) = &doc.state.product {
        p.check().map_err(|problem| LoadError {
            key: "err_file_format",
            problem: Some(problem),
        })?;
    }
    doc.check_parameters().map_err(|problem| LoadError {
        key: "err_file_format",
        problem: Some(problem),
    })?;
    doc.mark_saved();
    Ok(doc)
}

/// Can the product itself or component `id` of `p` take components (New
/// Part and the others)? A part cannot (it is refused).
pub fn takes_components(p: &Product, id: FeatureId) -> Result<(), &'static str> {
    if is_root_item(id) {
        return Ok(());
    }
    let comp = component_at(p, id).ok_or("err_asm_target_part")?;
    match &comp.source {
        Source::Component { .. } => Ok(()),
        Source::Document(d) if p.link(d).is_some_and(|l| l.kind == LinkKind::Product) => Ok(()),
        Source::Document(_) => Err("err_asm_target_part"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Review R10: the part and leaf of a view id are its own bits, and the
    /// flag bits of a selection id never reach them.
    #[test]
    fn part_and_leaf_of_an_id_ignore_the_flag_bits() {
        const _: () = assert!(VIEW_BITS < CONTEXT_BIT);
        let id = view_id(part_id(7, 3), 5);
        assert_eq!(part_of(id), part_id(7, 3));
        assert_eq!(leaf_of(id), 3);
        assert_eq!(component_of(id), 7);
        for flag in [CONTEXT_BIT, ROOT_BIT, CONSTRAINT_BIT] {
            let flagged = FeatureId(id.0 | flag);
            assert_eq!(part_of(flagged), part_id(7, 3));
            assert_eq!(leaf_of(flagged), 3);
        }
        for item in [constraint_item(7), root_item(), context_item(7)] {
            assert!(leaf_of(item) < 1 << LEAF_BITS, "{item:?}");
            assert_eq!(part_of(item) & !VIEW_BITS, 0, "{item:?}");
        }
    }

    #[test]
    fn relative_paths_go_up_and_down_and_join_back() {
        assert_eq!(
            relative("C:\\work\\asm", "C:\\work\\asm\\Bolt.kpart").as_deref(),
            Some("Bolt.kpart")
        );
        assert_eq!(
            relative("C:\\work\\asm", "c:\\work\\parts\\Bolt.kpart").as_deref(),
            Some("../parts/Bolt.kpart")
        );
        assert_eq!(relative("C:\\work", "D:\\Bolt.kpart"), None);
        assert_eq!(
            relative("/home/u/asm", "/home/u/asm/sub/Shaft.kpart").as_deref(),
            Some("sub/Shaft.kpart")
        );
        assert_eq!(
            join("C:\\work\\asm", "../parts/Bolt.kpart"),
            "C:\\work\\parts\\Bolt.kpart"
        );
        assert_eq!(
            join("/home/u/asm", "sub/Shaft.kpart"),
            "/home/u/asm/sub/Shaft.kpart"
        );
        assert_eq!(join("/home/u/asm", "/abs/Bolt.kpart"), "/abs/Bolt.kpart");
        assert_eq!(
            relative("asm", "parts/Pin.kpart").as_deref(),
            Some("../parts/Pin.kpart")
        );
        assert_eq!(join("asm", "../parts/Pin.kpart"), "parts/Pin.kpart");
        assert_eq!(folder_of("asm/Product1.kproduct"), Some("asm"));
        assert_eq!(folder_of("Product1.kproduct"), None);
    }

    #[test]
    fn instance_names_count_per_reference_and_parent() {
        let mut p = Product::new();
        let link = |id: &str, name: &str| Link {
            id: id.into(),
            kind: LinkKind::Part,
            name: name.into(),
            part_number: None,
            path: None,
            revision: None,
            extra: Map::new(),
        };
        let a = p.insert_document(None, link("b", "Bolt"), Placement::IDENTITY);
        let b = p.insert_document(None, link("b", "Bolt"), Placement::IDENTITY);
        let sub = p.insert_component(None, "Product2".into()).unwrap();
        let c = p.insert_document(Some(sub), link("b", "Bolt"), Placement::IDENTITY);
        let names: Vec<&str> = p.all().iter().map(|c| c.instance.as_str()).collect();
        assert_eq!(names, ["Bolt.1", "Bolt.2", "Product2.1", "Bolt.1"]);
        assert_eq!((a, b, c), (Some(1), Some(2), Some(4)));
        assert_eq!(p.documents.len(), 1);
        assert_eq!(p.parent_of(4), Some(sub));
        assert!(p.check().is_ok());
        p.remove(sub);
        p.remove(1);
        p.remove(2);
        assert!(p.documents.is_empty(), "unused links are dropped");
        // A part is no parent.
        let d = p.insert_document(None, link("s", "Shaft"), Placement::IDENTITY);
        assert_eq!(
            p.insert_document(d, link("b", "Bolt"), Placement::IDENTITY),
            None
        );
    }

    #[test]
    fn view_ids_keep_the_component_in_the_low_bits() {
        assert_eq!(view_id(7, 0), FeatureId(7));
        assert_eq!(component_of(view_id(7, 3)), 7);
        assert_ne!(view_id(7, 3), FeatureId(7));
        let leaf = part_id(7, 2);
        assert_eq!(component_of(view_id(leaf, 3)), 7);
        assert_eq!(part_of(view_id(leaf, 3)), leaf);
        assert_eq!(part_of(view_id(7, 3)), 7);
        assert_eq!(part_id(7, 0), 7);
        assert_eq!(leaf_of(view_id(leaf, 3)), 2);
        assert!(view_id(part_id(7, 1 << 20), 1 << 20).0 < CONTEXT_BIT);
    }

    #[test]
    fn a_placement_must_be_a_rotation() {
        let mut p = Placement::translation(DVec3::new(1.0, 2.0, 3.0));
        let t = p.transform().unwrap();
        assert_eq!(t.point(DVec3::ZERO), DVec3::new(1.0, 2.0, 3.0));
        let turn = Transform::rotation(DVec3::ZERO, DVec3::Z, std::f64::consts::FRAC_PI_2).unwrap();
        let q = Placement::from_transform(&turn);
        let back = q.transform().unwrap();
        assert!((back.point(DVec3::X) - DVec3::Y).length() < 1e-12);
        p.rotation[0][0] = -1.0;
        assert!(p.transform().is_none(), "a mirror is not a placement");
        p.rotation[0][0] = 2.0;
        assert!(p.transform().is_none());
    }
}

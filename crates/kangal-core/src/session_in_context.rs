// SPDX-License-Identifier: AGPL-3.0-or-later
//! A part edited in context, on the session's side (in-context.md): the
//! other components of the product are shapes of the build under context
//! ids; a pick of one of their faces, edges or vertices that a command
//! wants becomes an external reference of the part.

use crate::command::{Command, SelItem};
use crate::doc::{FeatureId, FeatureKind};
use crate::in_context::{self, Copied, CopyAs, Link, OfferRef, Scene};
use crate::product::is_context_item;
use crate::session::Session;

impl Session {
    /// The product the part is edited in, by name (the top row of its
    /// tree), while it is edited in context.
    pub fn context_name(&self) -> Option<&str> {
        self.context.as_ref().map(|c| c.product_name.as_str())
    }

    /// Is the part edited in context?
    pub fn in_context(&self) -> bool {
        self.context.is_some()
    }

    /// Does `item` stand for geometry of another component (a shape of the
    /// context)?
    pub(crate) fn is_context_pick(&self, item: &SelItem) -> bool {
        match item {
            SelItem::Feature(id) | SelItem::Sub { feature: id, .. } => {
                is_context_item(*id) && self.context.is_some()
            }
            _ => false,
        }
    }

    /// Would a pick of context `item` give something to build on: a face, edge
    /// or vertex of another part that may be taken?
    pub(crate) fn context_geometry(&self, item: &SelItem) -> bool {
        let mut ways = CopyAs::ALL.into_iter();
        ways.any(|way| self.context_link(item, way).is_some())
    }

    /// Does the part of context `item` let others take offered elements only,
    /// and this is none of them?
    pub(crate) fn is_kept_back(&self, item: &SelItem) -> bool {
        let (feature, element) = match item {
            SelItem::Sub { feature, name } => (feature, Some(name)),
            SelItem::Feature(id) => (id, None),
            _ => return false,
        };
        let source = self.context.as_ref().and_then(|c| c.source(*feature));
        source.is_some_and(|s| s.offers.only && s.offers.of(s.feature, element).is_none())
    }

    /// The link and the copy (in the part's frame) context `item` would make,
    /// taken as `way`. `None` also for what its part does not offer when it
    /// lets others take offered elements only.
    fn context_link(&self, item: &SelItem, way: CopyAs) -> Option<(Link, Copied)> {
        let scene = self.context.as_ref()?;
        let (feature, element, geometry) = match item {
            SelItem::Sub { feature, name } => {
                let shape = scene.shape(*feature)?;
                let sub = shape.resolve(name).ok()?;
                let geometry = Copied::of(&shape.solid, sub, way).ok()?;
                (feature, Some(name.clone()), geometry)
            }
            SelItem::Feature(id) if way == CopyAs::Element => {
                (id, None, Copied::Element(scene.whole(*id)?))
            }
            _ => return None,
        };
        let source = scene.source(*feature)?;
        if source.same_part {
            return None;
        }
        if self.is_kept_back(item) {
            return None;
        }
        let offer = source.offers.of(source.feature, element.as_ref());
        let offer = offer.map(|o| OfferRef {
            id: o.id,
            name: o.name.clone(),
        });
        let link = Link {
            product: scene.product.clone(),
            instance: scene.instance.clone(),
            source: source.path.clone(),
            document: source.document.clone(),
            feature: source.feature,
            element,
            offer,
            frozen: false,
            taken: today(),
        };
        Some((link, geometry))
    }

    /// Copies context `item` into the part: the external reference with
    /// the same link if there is one, else a new explicit Plane, Line or
    /// Point in the External References set (made when missing); a plain copy
    /// in Isolated External References where the options keep no links. The In
    /// Work Object stays where it was. No undo step of its own.
    fn adopt(&mut self, item: &SelItem, way: CopyAs) -> Option<FeatureId> {
        let (link, geometry) = self.context_link(item, way)?;
        let source_name = match (item, &link.offer) {
            (_, Some(offer)) => Some(offer.name.clone()),
            (SelItem::Feature(id), _) => self.context.as_ref()?.source(*id)?.name.clone(),
            _ => None,
        };
        let follows = self.cx.options.flag(&crate::options::table::KEEP_LINK);
        let doc = &mut self.cx.doc;
        if let Some(f) = doc.state.features.iter().find(|f| {
            let held = in_context::link_of(&f.kind);
            follows && CopyAs::of(&f.kind) == way && held.is_some_and(|l| l.is_same_source(&link))
        }) {
            return Some(f.id);
        }
        let (mut kind, base) = geometry.kind(link)?;
        let mut home = in_context::SET_NAME;
        if !follows {
            in_context::isolate(&mut kind);
            home = in_context::ISOLATED_SET_NAME;
        }
        let in_work = doc.state.in_work;
        let set = match doc
            .state
            .features
            .iter()
            .find(|f| matches!(f.kind, FeatureKind::GeometricalSet(_)) && f.name == home)
        {
            Some(f) => f.id,
            None => {
                let set = doc.add_to(
                    None,
                    "Geometrical Set",
                    FeatureKind::GeometricalSet(crate::reference::GeometricalSet::default()),
                );
                if let Some(f) = doc.feature_mut(set) {
                    f.name = home.to_owned();
                }
                set
            }
        };
        let id = doc.add_to(Some(set), base, kind);
        // The copy of a feature is called as its source, where no other
        // feature of the part is.
        let free = |n: &String| !doc.state.features.iter().any(|f| f.name == *n);
        if let Some(name) = source_name.filter(free) {
            if let Some(f) = doc.feature_mut(id) {
                f.name = name;
            }
        }
        doc.state.in_work = in_work;
        Some(id)
    }

    /// Context `item` offered to `cmd`: the external reference it makes,
    /// when `cmd` takes it (its own undo step); `None`, with the document
    /// as it was, when it does not. Commands that act on the part's tree,
    /// its bodies or a product, and Measure, never copy anything.
    pub(crate) fn adopt_for(&mut self, cmd: &dyn Command, item: &SelItem) -> Option<SelItem> {
        use crate::command::SelFilter;
        let filter = cmd.request().pick?;
        if matches!(
            filter,
            SelFilter::TreeNode
                | SelFilter::Body
                | SelFilter::BodyNode
                | SelFilter::FaceOrBody
                | SelFilter::PatternObject
                | SelFilter::Component
                | SelFilter::AsmElement
                | SelFilter::AsmEdge
                | SelFilter::AsmConstraint
                | SelFilter::Measurable
                | SelFilter::MeasureGeometry
                | SelFilter::Selectable
        ) {
            return None;
        }
        let mut ways = CopyAs::ALL.into_iter();
        ways.find_map(|way| self.adopt_as(cmd, item, way))
    }

    /// Offers `item` copied as `way` to `cmd`.
    fn adopt_as(&mut self, cmd: &dyn Command, item: &SelItem, way: CopyAs) -> Option<SelItem> {
        let before = self.cx.doc.state.clone();
        let id = self.adopt(item, way)?;
        let made = self.cx.doc.state != before;
        if made {
            self.rebuild();
        }
        match self.wanted(cmd, SelItem::Feature(id)) {
            Some(taken) => {
                if made {
                    self.cx.doc.checkpoint_from(before);
                }
                Some(taken)
            }
            None => {
                if made {
                    self.cx.doc.state = before;
                    self.rebuild();
                }
                None
            }
        }
    }

    /// Enters or leaves the context: the scene's shapes join or leave the
    /// build.
    pub(crate) fn set_context(&mut self, scene: Option<Scene>) {
        // A product's view is made by the workspace, not by an update.
        if self.cx.doc.is_product() {
            let shapes = &mut self.cx.build.shapes;
            shapes.retain(|s| !is_context_item(s.feature));
            shapes.extend(scene.iter().flat_map(|c| c.shapes.iter().cloned()));
            self.generation += 1;
        }
        self.context = scene;
        self.built_from = None;
        self.refresh();
    }

    /// The context's shapes changed (a component moved, a part changed).
    pub(crate) fn replace_context(&mut self, scene: Scene) {
        self.cx.build.shapes.retain(|s| !is_context_item(s.feature));
        self.cx.build.shapes.extend(scene.shapes.iter().cloned());
        self.context = Some(scene);
        self.refresh();
    }

    /// The external references whose source is gone changed: the update
    /// runs again to fail or mend them.
    pub(crate) fn set_lost_links(&mut self, lost: Vec<(FeatureId, &'static str)>) {
        if self.cx.doc.lost_links == lost {
            return;
        }
        self.cx.doc.lost_links = lost;
        self.built_from = None;
        self.refresh();
    }

    /// The source of external references moved or changed: their new
    /// geometry is written in (no undo step; the part then needs saving).
    pub(crate) fn follow_links(&mut self, moved: Vec<(FeatureId, Copied)>) {
        let mut changed = false;
        for (id, copy) in moved {
            let Some(f) = self.cx.doc.feature_mut(id) else {
                continue;
            };
            if copy.write(&mut f.kind) == Some(true) {
                changed = true;
                if let Some(link) = in_context::link_mut(&mut f.kind) {
                    link.taken = today();
                }
            }
        }
        if changed {
            self.refresh();
        }
    }

    /// Isolate on the selected row of the update window, for an external
    /// reference: it keeps its geometry, forgets its source and moves to
    /// Isolated External References (one undo step).
    pub(crate) fn isolate_link(&mut self, id: FeatureId) -> bool {
        let linked = self
            .cx
            .doc
            .feature(id)
            .is_some_and(|f| in_context::link_of(&f.kind).is_some());
        if !linked {
            return false;
        }
        self.cancel();
        self.cx.doc.checkpoint();
        in_context::cut(&mut self.cx.doc, id);
        self.built_from = None;
        self.refresh();
        true
    }
}

/// The day it is, `2027-01-31`; `None` where there is no clock.
fn today() -> Option<String> {
    let mut text = crate::platform::rfc3339(crate::platform::now_secs()?);
    text.truncate(10);
    Some(text)
}

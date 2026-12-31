// SPDX-License-Identifier: AGPL-3.0-or-later
//! The journal of a product (docs/design/assembly.md "Undo and journal"):
//! what changes a product without a dialog of its own, recorded as what
//! came of it (the instance inserted, where the components are after a
//! drag), so that a replay needs neither the file dialog nor the mouse.

use crate::asm_constraint::{refresh, ConstraintId, ElementRef, Member};
use crate::asm_follow::{ProductFeature, Twin};
use crate::compass::Placed;
use crate::doc::FeatureId;
use crate::instance_name;
use crate::journal::Step;
use crate::product::{ComponentId, Link, Placement, Source};
use crate::session::Session;
use glam::{DMat3, DVec3};
use serde::{Deserialize, Serialize};

/// One change of a product, or a pick in its tree that is no selection of
/// an object (`Step::Product`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProductStep {
    /// New Part, New Product, Existing Component: instances of documents
    /// below `parent`, at the origin.
    Insert {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        parent: Option<ComponentId>,
        links: Vec<Link>,
        /// Where each goes below `parent`; those without one at the origin.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        at: Vec<Placement>,
        /// The first is fixed in space.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        fix: bool,
    },
    /// Symmetry: which of the components there are now follow which others.
    /// The ids and names of the twins are given anew.
    Twins { list: Vec<Twin> },
    /// New Component.
    NewComponent {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        parent: Option<ComponentId>,
        name: String,
    },
    /// Replace Component: these became instances of the document.
    Replace {
        components: Vec<ComponentId>,
        link: Link,
    },
    /// Delete of components, constraints, joints, mechanisms and cuts (these
    /// last by their ids among the constraints').
    Remove {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        components: Vec<ComponentId>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        constraints: Vec<ConstraintId>,
    },
    /// A drag ended with these components here (in the frame of the
    /// product).
    Place { components: Vec<Member> },
    /// The compass was put on components, or (`None`) back in its corner.
    Compass {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        placed: Option<CompassRec>,
    },
    /// Hide/Show of components: each changes over.
    HideShow { components: Vec<ComponentId> },
    /// The active product (`None`: the one at the top).
    ActivateProduct {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        component: Option<ComponentId>,
    },
    /// A plane, axis or point of a part picked in the tree.
    PickElement { element: ElementRef },
}

/// Where the compass is placed (`compass::Placed`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CompassRec {
    pub origin: [f64; 3],
    /// Its axes U, V, W.
    pub axes: [[f64; 3]; 3],
    pub on: Vec<ComponentId>,
}

impl From<&Placed> for CompassRec {
    fn from(c: &Placed) -> CompassRec {
        CompassRec {
            origin: c.origin.to_array(),
            axes: [c.axes.x_axis, c.axes.y_axis, c.axes.z_axis].map(|a| a.to_array()),
            on: c.on.clone(),
        }
    }
}

impl CompassRec {
    /// `None` when its axes are no frame.
    fn placed(&self) -> Option<Placed> {
        let [x, y, z] = self.axes.map(DVec3::from_array);
        let axes = DMat3::from_cols(x, y, z);
        let square = (axes.transpose() * axes).abs_diff_eq(DMat3::IDENTITY, 1e-9);
        let origin = DVec3::from_array(self.origin);
        (square && axes.determinant() > 0.0 && origin.is_finite()).then(|| Placed {
            origin,
            axes,
            on: self.on.clone(),
        })
    }
}

impl Session {
    /// Records `edit` as a step of its own (nothing inside another step).
    pub(crate) fn record_product(&self, edit: ProductStep) {
        let _rec = self.rec(|_| Some(Step::Product { edit }));
    }

    /// The end of a drag of `components`, as a step.
    pub(crate) fn record_places(&self, components: &[ComponentId]) {
        let Some(p) = self.cx.doc.product() else {
            return;
        };
        let components = components
            .iter()
            .filter_map(|&component| {
                Some(Member {
                    component,
                    at: Placement::from_transform(&p.world(component)?),
                })
            })
            .collect();
        self.record_product(ProductStep::Place { components });
    }

    /// Carries out an `Insert` step as one undo step and records it.
    pub(crate) fn insert_links(&mut self, edit: ProductStep) {
        self.record_product(edit.clone());
        let ProductStep::Insert {
            parent,
            links,
            at,
            fix,
        } = edit
        else {
            return;
        };
        self.cx.doc.checkpoint();
        let mut made = Vec::new();
        if let Some(p) = self.cx.doc.product_mut() {
            for (i, link) in links.into_iter().enumerate() {
                let place = at.get(i).cloned().unwrap_or(Placement::IDENTITY);
                made.extend(p.insert_document(parent, link, place));
            }
            if let Some(&first) = made.first().filter(|_| fix) {
                let kind = p.fix_here(first);
                let id = p.add_constraint(kind, Vec::new());
                if let Some(k) = p.constraint_mut(id) {
                    k.owner = parent;
                }
            }
        }
        self.product_edited(made.last().copied());
    }

    /// Keeps `list` with the product; part of the step that made the images.
    pub(crate) fn add_twins(&mut self, list: Vec<Twin>) {
        self.record_product(ProductStep::Twins { list: list.clone() });
        if let Some(p) = self.cx.doc.product_mut() {
            for twin in list {
                p.add_feature("Symmetry", |id, name| {
                    ProductFeature::Twin(Twin { id, name, ..twin })
                });
            }
        }
        refresh(&mut self.cx);
    }

    /// Makes `components` instances of the document of `link` where they
    /// are, as one undo step, and records it. An instance named after the
    /// old part number (`Bolt.2`) takes the new one's next name. Returns
    /// those that were replaced and the constraints on them; `None`, and
    /// nothing done, when all are instances of that document already.
    pub(crate) fn replace_components(
        &mut self,
        components: &[ComponentId],
        link: Link,
    ) -> Option<(Vec<ComponentId>, Vec<(ConstraintId, String)>)> {
        let p = self.cx.doc.product()?;
        let other = |c: &ComponentId| {
            let k = p.component(*c).and_then(|k| k.document());
            k.is_some_and(|d| d != link.id)
        };
        let list: Vec<ComponentId> = components.iter().copied().filter(other).collect();
        if list.is_empty() {
            return None;
        }
        self.record_product(ProductStep::Replace {
            components: list.clone(),
            link: link.clone(),
        });
        self.cx.doc.checkpoint();
        let p = self.cx.doc.product_mut()?;
        match p.documents.iter_mut().find(|l| l.id == link.id) {
            Some(known) => {
                known.name = link.name.clone();
                known.part_number = link.part_number.clone();
                known.kind = link.kind;
            }
            None => p.documents.push(link.clone()),
        }
        for &c in &list {
            let Some(k) = p.component(c) else {
                continue;
            };
            let old = p.reference_name(k);
            let stem = instance_name::numbered(&k.instance).map(|(stem, _)| stem);
            let numbered =
                stem == Some(old) || instance_name::short_form(&k.instance, old).is_some();
            let parent = p.parent_of(c);
            let name = numbered.then(|| p.next_instance(parent, link.part_number()));
            if let Some(k) = p.component_mut(c) {
                k.source = Source::Document(link.id.clone());
                if let Some(name) = name {
                    k.instance = name;
                }
            }
        }
        p.prune_links();
        let touched = (p.constraints.iter())
            .filter(|k| k.components().iter().any(|c| list.contains(c)))
            .map(|k| (k.id, k.name.clone()))
            .collect();
        self.product_edited(list.first().copied());
        Some((list, touched))
    }

    /// The compass as it was left, as a step.
    pub(crate) fn record_compass(&self) {
        self.record_product(ProductStep::Compass {
            placed: self.cx.compass.as_ref().map(CompassRec::from),
        });
    }

    /// Whether `id` names something of the product: a component's solid,
    /// a constraint row or the product itself.
    pub(crate) fn product_item_exists(&self, id: FeatureId) -> bool {
        self.cx.doc.product().is_some_and(|p| {
            crate::product::is_root_item(id)
                || crate::product::constraint_of(id).is_some_and(|k| p.has_relation(k))
                || crate::product::component_at(p, id).is_some()
        })
    }

    /// Carries `edit` out again. `Err`: an i18n key of why it cannot.
    #[doc(hidden)]
    pub fn apply_product_step(&mut self, edit: &ProductStep) -> Result<(), &'static str> {
        let missing = "journal_why_component";
        let p = self.cx.doc.product().ok_or("err_asm_not_product")?;
        let known = |c: ComponentId| p.world(c).is_some();
        match edit {
            ProductStep::Insert { parent, .. } => {
                p.children(*parent).ok_or(missing)?;
                self.insert_links(edit.clone());
            }
            ProductStep::Twins { list } => {
                if !list.iter().all(|t| known(t.of) && known(t.image)) {
                    return Err(missing);
                }
                self.add_twins(list.clone());
            }
            ProductStep::NewComponent { parent, name } => {
                p.children(*parent).ok_or(missing)?;
                self.insert_own_component(*parent, name.clone());
            }
            ProductStep::Replace { components, link } => {
                if !components.iter().all(|&c| known(c)) {
                    return Err(missing);
                }
                // The command before this step asked for the file: it is
                // known here.
                self.cx.constraints.replace = None;
                self.cx.file_request = None;
                self.replace_components(components, link.clone());
            }
            ProductStep::Remove {
                components,
                constraints,
            } => {
                if !components.iter().all(|&c| known(c)) {
                    return Err(missing);
                }
                self.remove_from_product(components, constraints);
            }
            ProductStep::Place { components } => {
                let mut at = Vec::new();
                for m in components {
                    let t = m.at.transform().filter(|_| known(m.component));
                    at.push((m.component, t.ok_or(missing)?));
                }
                self.record_product(edit.clone());
                self.cx.doc.checkpoint();
                if let Some(p) = self.cx.doc.product_mut() {
                    for (c, t) in &at {
                        p.set_world(*c, t);
                    }
                }
                refresh(&mut self.cx);
            }
            ProductStep::Compass { placed } => {
                let to = placed.as_ref().map(|c| c.placed().ok_or(missing));
                self.cx.compass = to.transpose()?;
                self.record_product(edit.clone());
            }
            ProductStep::HideShow { components } => {
                if !components.iter().all(|&c| known(c)) {
                    return Err(missing);
                }
                self.hide_show_components(components);
            }
            ProductStep::ActivateProduct { component } => {
                if !self.set_active_product(*component) {
                    return Err(missing);
                }
            }
            ProductStep::PickElement { element } => {
                if !self.pick_element(element) {
                    return Err("err_asm_pick_element");
                }
            }
        }
        Ok(())
    }

    /// New Component below `parent` of this product, named `name`: one undo
    /// step, the new component selected.
    pub(crate) fn insert_own_component(&mut self, parent: Option<ComponentId>, name: String) {
        self.record_product(ProductStep::NewComponent {
            parent,
            name: name.clone(),
        });
        self.cx.doc.checkpoint();
        let made = self
            .cx
            .doc
            .product_mut()
            .and_then(|p| p.insert_component(parent, name));
        self.product_edited(made);
    }

    /// Delete in a product: `components` with what is below them, and
    /// `constraints`; one undo step.
    pub(crate) fn remove_from_product(
        &mut self,
        components: &[ComponentId],
        constraints: &[ConstraintId],
    ) {
        self.record_product(ProductStep::Remove {
            components: components.to_vec(),
            constraints: constraints.to_vec(),
        });
        self.cx.doc.checkpoint();
        if let Some(p) = self.cx.doc.product_mut() {
            for &c in components {
                p.remove(c);
            }
            p.constraints.retain(|k| !constraints.contains(&k.id));
            p.remove_kinematics(constraints);
            p.remove_cuts(constraints);
            p.remove_seams(constraints);
            p.drop_looks(constraints);
            p.remove_features(constraints);
        }
        refresh(&mut self.cx);
        self.cx.selection.clear();
        self.product_edited(None);
    }

    /// Makes `c` the active product (`Workspace::activate_product`): new
    /// constraints belong to it, moves act on the components just below
    /// it. False when it is no sub-product of the product's own.
    pub(crate) fn set_active_product(&mut self, c: Option<ComponentId>) -> bool {
        let Some(p) = self.cx.doc.product() else {
            return false;
        };
        if c.is_some_and(|c| p.children(Some(c)).is_none()) {
            return false;
        }
        if self.cx.constraints.active != c {
            self.record_product(ProductStep::ActivateProduct { component: c });
            self.cx.constraints.active = c;
            refresh(&mut self.cx);
            self.generation += 1;
        }
        true
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! The components of a product as a list to read: `list_components`, tests.

use super::super::{DocumentId, Workspace};
use super::Status;
use crate::product::{ComponentId, Placement, Source};

/// A component as `list_components` and tests read it.
#[derive(Clone, Debug, PartialEq)]
pub struct ComponentInfo {
    pub id: ComponentId,
    pub instance: String,
    /// The name of what it is an instance of (part number).
    pub reference: String,
    /// `part`, `product` or `component` (a component of the product's own).
    pub kind: &'static str,
    /// The permanent id of its document.
    pub document_id: Option<String>,
    /// Its document in this workspace, when open.
    pub document: Option<DocumentId>,
    /// The component of the product's own that holds it.
    pub parent: Option<ComponentId>,
    pub placement: Placement,
    pub status: Status,
    /// Fix Component.
    pub fixed: bool,
    /// The degrees of freedom the constraints leave it (a component at the
    /// top of the product; `None` below).
    pub dof: Option<usize>,
    /// Its own switches (component_state.rs), and the mass typed for it, kg.
    pub off: bool,
    pub not_listed: bool,
    pub weightless: bool,
    pub lifted: bool,
    pub mass: Option<f64>,
    /// The row or the version of its document it shows, by the name it had
    /// when it was chosen.
    pub shows: Option<String>,
    /// The number Generate Numbering gave it.
    pub number: Option<String>,
}

impl Workspace {
    /// The components of product document `doc` (nested ones of its own
    /// included, depth first), with their documents and states.
    pub fn components(&self, doc: DocumentId) -> Vec<ComponentInfo> {
        let Some(s) = self.document(doc) else {
            return Vec::new();
        };
        let Some(p) = s.cx.doc.product() else {
            return Vec::new();
        };
        p.all()
            .into_iter()
            .map(|c| {
                let (kind, document_id) = match &c.source {
                    Source::Component { .. } => ("component", None),
                    Source::Document(id) => (
                        p.link(id).map_or("part", |l| l.kind.key()),
                        Some(id.clone()),
                    ),
                };
                ComponentInfo {
                    id: c.id,
                    instance: c.instance.clone(),
                    reference: self.reference_of(p, c),
                    kind,
                    document: document_id.as_deref().and_then(|d| self.find_permanent(d)),
                    document_id,
                    parent: p.parent_of(c.id),
                    placement: c.placement,
                    status: s.component_status(c.id),
                    fixed: p.is_fixed(c.id),
                    dof: s.cx.constraints.status.dof(c.id),
                    off: c.off,
                    not_listed: c.not_listed,
                    weightless: c.weightless,
                    lifted: c.lifted,
                    mass: c.typed_mass(),
                    shows: c.which.as_ref().map(|w| w.name().to_owned()),
                    number: c.number.clone(),
                }
            })
            .collect()
    }
}

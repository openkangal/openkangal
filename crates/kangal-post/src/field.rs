// SPDX-License-Identifier: AGPL-3.0-or-later
//! A result of any kind on the mesh: name, unit, step, and where its numbers
//! sit.

use glam::DVec3;
use kangal_field::solid::Solid;
use kangal_field::{FieldKind, FieldLocation};
use serde::{Deserialize, Serialize};

use crate::element::{kind, shape};
use crate::error::PostError;
use crate::model::{Model, Place};

/// Where the numbers of a field sit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Location {
    /// One value per node, continuous over the solid.
    Node,
    /// One value per element of all blocks, constant in it.
    Element,
    /// A value for each node of each element, element after element: results
    /// before they are averaged, with jumps between elements.
    ElementNode,
}

/// How the shear components of a tensor are stored.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shear {
    /// As in the tensor itself (stress).
    #[default]
    Tensor,
    /// Twice the tensor's (strain, as the solvers give it).
    Engineering,
}

/// The step a result belongs to: a time, a mode, a frequency, a load factor.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub index: usize,
    pub value: f64,
    pub unit: String,
}

/// What a field is, apart from its numbers.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FieldInfo {
    pub name: String,
    pub unit: String,
    pub step: Option<Step>,
    /// Read for tensors only.
    pub shear: Shear,
}

/// A checked field. Tensors have the components xx yy zz yz xz xy.
#[derive(Clone, Debug)]
pub struct ResultField {
    info: FieldInfo,
    location: Location,
    kind: FieldKind,
    data: Vec<f64>,
}

impl ResultField {
    /// Checks the count of the numbers against the mesh, and that each is
    /// finite.
    pub fn new(
        model: &Model,
        info: FieldInfo,
        location: Location,
        kind: FieldKind,
        data: Vec<f64>,
    ) -> Result<ResultField, PostError> {
        let field = ResultField {
            info,
            location,
            kind,
            data,
        };
        field.check(model)?;
        if field.data.iter().any(|x| !x.is_finite()) {
            return Err(PostError::NotFinite {
                field: field.info.name,
            });
        }
        Ok(field)
    }

    /// The field stored on the mesh under `info.name`.
    pub fn from_mesh(model: &Model, info: FieldInfo) -> Result<ResultField, PostError> {
        let Some(stored) = model.mesh().fields.get(&info.name) else {
            return Err(PostError::UnknownField(info.name));
        };
        let location = match stored.location {
            FieldLocation::Node => Location::Node,
            FieldLocation::Element => Location::Element,
        };
        ResultField::new(model, info, location, stored.kind, stored.data.clone())
    }

    pub fn info(&self) -> &FieldInfo {
        &self.info
    }
    pub fn name(&self) -> &str {
        &self.info.name
    }
    pub fn location(&self) -> Location {
        self.location
    }
    pub fn kind(&self) -> FieldKind {
        self.kind
    }
    pub fn data(&self) -> &[f64] {
        &self.data
    }

    /// Number of nodes, elements or element nodes with a value.
    pub fn entry_count(&self) -> usize {
        self.data.len() / self.kind.components()
    }

    /// Refuses a field made for another mesh.
    pub(crate) fn check(&self, model: &Model) -> Result<(), PostError> {
        let entries = match self.location {
            Location::Node => model.node_count(),
            Location::Element => model.element_count(),
            Location::ElementNode => model.node_start(model.element_count()),
        };
        let expected = entries * self.kind.components();
        if self.data.len() == expected {
            Ok(())
        } else {
            Err(PostError::FieldSize {
                field: self.info.name.clone(),
                expected,
                got: self.data.len(),
            })
        }
    }

    /// Refuses two fields whose numbers do not mean the same.
    pub(crate) fn check_like(&self, other: &ResultField) -> Result<(), PostError> {
        let reason = if self.kind != other.kind || self.info.shear != other.info.shear {
            "the results are of different kinds"
        } else if self.info.unit != other.info.unit {
            "the results have different units"
        } else if self.location != other.location || self.data.len() != other.data.len() {
            "the results do not sit on the same mesh places"
        } else {
            return Ok(());
        };
        Err(PostError::Mismatch {
            field: other.info.name.clone(),
            reason,
        })
    }

    /// The numbers of one entry; the unused ones are zero.
    pub(crate) fn entry(&self, i: usize) -> [f64; 6] {
        let n = self.kind.components();
        let mut value = [0.0; 6];
        value[..n].copy_from_slice(&self.data[i * n..(i + 1) * n]);
        value
    }

    /// Where an entry sits; an element's value sits at its centre.
    pub(crate) fn entry_point(&self, model: &Model, i: usize) -> DVec3 {
        match self.location {
            Location::Node => model.node(i as u32),
            Location::Element => model.centre(i as u32),
            Location::ElementNode => model.node(self.entry_node(model, i)),
        }
    }

    /// The element of an entry, unless it belongs to a node of the mesh.
    pub(crate) fn entry_element(&self, model: &Model, i: usize) -> Option<u32> {
        match self.location {
            Location::Node => None,
            Location::Element => Some(i as u32),
            Location::ElementNode => Some(element_of(model, i)),
        }
    }

    /// The node of an entry of a field with values per element node.
    pub(crate) fn entry_node(&self, model: &Model, i: usize) -> u32 {
        let element = element_of(model, i);
        model.element(element)[i - model.node_start(element as usize)]
    }

    /// The value in an element, by its shape functions; unused numbers are
    /// zero.
    pub(crate) fn at(&self, model: &Model, element: u32, natural: DVec3) -> [f64; 6] {
        if self.location == Location::Element {
            return self.entry(element as usize);
        }
        let nodes = model.element(element);
        let start = model.node_start(element as usize);
        let mut sum = [0.0; 6];
        for (i, (&node, n)) in nodes.iter().zip(shape(nodes.len(), natural)).enumerate() {
            let entry = match self.location {
                Location::Node => node as usize,
                _ => start + i,
            };
            for (s, v) in sum.iter_mut().zip(self.entry(entry)) {
                *s += n * v;
            }
        }
        sum
    }

    /// The components of the field at a place.
    pub fn value(&self, model: &Model, place: &Place) -> Result<Vec<f64>, PostError> {
        self.check(model)?;
        model.check_elements(std::iter::once(place.element))?;
        let value = self.at(model, place.element, place.natural);
        Ok(value[..self.kind.components()].to_vec())
    }

    /// A field like this one with other numbers.
    pub(crate) fn with_data(&self, name: String, data: Vec<f64>) -> ResultField {
        ResultField {
            info: FieldInfo {
                name,
                ..self.info.clone()
            },
            data,
            ..*self
        }
    }
}

fn element_of(model: &Model, entry: usize) -> u32 {
    let (mut low, mut high) = (0, model.element_count());
    while high - low > 1 {
        let middle = (low + high) / 2;
        if model.node_start(middle) <= entry {
            low = middle;
        } else {
            high = middle;
        }
    }
    low as u32
}

/// The field with one value per node: the mean over the elements at the node,
/// weighted by their volume. A field at nodes comes back as it is. Averaging
/// across two materials hides the jump between them.
pub fn average_to_nodes(model: &Model, field: &ResultField) -> Result<ResultField, PostError> {
    field.check(model)?;
    if field.location == Location::Node {
        return Ok(field.clone());
    }
    let components = field.kind.components();
    let mut data = vec![0.0; model.node_count() * components];
    let mut weight = vec![0.0; model.node_count()];
    for e in 0..model.element_count() {
        let nodes = model.element(e as u32);
        let ty = kind(nodes.len());
        let volume = match ty.is_tet() {
            true => (model.mesh()).tet_volume([nodes[0], nodes[1], nodes[2], nodes[3]]),
            false => Solid::of(model.mesh(), ty, nodes).volume(),
        }
        .abs();
        for (i, &node) in nodes.iter().enumerate() {
            let entry = match field.location {
                Location::Element => e,
                _ => model.node_start(e) + i,
            };
            let node = node as usize;
            weight[node] += volume;
            for (c, sum) in data[node * components..(node + 1) * components]
                .iter_mut()
                .enumerate()
            {
                *sum += volume * field.data[entry * components + c];
            }
        }
    }
    for (values, w) in data.chunks_mut(components).zip(weight) {
        if w > 0.0 {
            values.iter_mut().for_each(|v| *v /= w);
        }
    }
    Ok(ResultField {
        location: Location::Node,
        ..field.with_data(field.info.name.clone(), data)
    })
}

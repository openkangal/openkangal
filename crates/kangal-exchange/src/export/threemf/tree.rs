// SPDX-License-Identifier: AGPL-3.0-or-later
//! A product as 3MF with its tree (docs/design/hand-over.md, "A product as a
//! mesh file"): every part document one object, however often it is used; a
//! part of several bodies and a sub-product an object of `components`. An
//! object stands in the file before those that name it, so the deepest come
//! first. Colours are on the objects with triangles: the standard gives an
//! object of components none.
//!
//! A place p' = R p + t is written as the three rows of R transposed, then t:
//! the standard writes points as rows that are multiplied from the left.

use super::super::assembly::Assembly;
use super::super::gltf::GltfError;
use super::super::ExportSettings;
use super::{clean, escape, mesh_object, package, Bases, Body};
use glam::{DMat3, DVec3};
use std::fmt::Write;

/// The twelve numbers of a place.
pub(super) fn numbers(rot: DMat3, t: DVec3) -> String {
    let rows = [rot.x_axis, rot.y_axis, rot.z_axis, t];
    let all = rows.iter().flat_map(|v| v.to_array());
    all.map(|v| clean(v).to_string())
        .collect::<Vec<_>>()
        .join(" ")
}

struct Tree<'a> {
    of: &'a Assembly,
    xml: String,
    /// The object of each product, once it is written; 0: it has nothing.
    objects: Vec<Option<usize>>,
    next: usize,
    /// The bases of the bodies, product by product.
    bases: Vec<Vec<Option<usize>>>,
}

/// The base materials come first.
const BASES: usize = 1;

impl Tree<'_> {
    fn id(&mut self) -> usize {
        self.next += 1;
        self.next
    }

    /// The object of product `k`, written after all it is made of; `None`:
    /// there is nothing in it.
    fn object(&mut self, k: usize) -> Option<usize> {
        if let Some(known) = self.objects[k] {
            return (known > 0).then_some(known);
        }
        let of = self.of;
        let product = &of.products[k];
        let children: Vec<(usize, String)> = (product.children.iter())
            .filter_map(|c| {
                let id = self.object(c.product)?;
                Some((id, numbers(c.placement.rot, c.placement.translation)))
            })
            .collect();
        let number = escape(&product.part_number);
        let number = match number.is_empty() {
            true => String::new(),
            false => format!(" partnumber=\"{number}\""),
        };
        let look = |base: Option<usize>| {
            base.map_or_else(String::new, |b| format!(" pid=\"{BASES}\" pindex=\"{b}\""))
        };
        let single = children.is_empty() && product.bodies.len() == 1;
        let mut bodies = Vec::new();
        for (body, base) in product.bodies.iter().zip(self.bases[k].clone()) {
            let id = self.id();
            let more = look(base);
            if single && !product.part_number.is_empty() {
                let named = Body {
                    name: product.part_number.clone(),
                    ..body.clone()
                };
                mesh_object(&mut self.xml, id, &named, &(number.clone() + &more));
            } else {
                mesh_object(&mut self.xml, id, body, &more);
            }
            bodies.push(id);
        }
        let id = match (single, bodies.len() + children.len()) {
            (true, _) => bodies[0],
            (_, 0) => 0,
            _ => {
                let id = self.id();
                let xml = &mut self.xml;
                let _ = writeln!(
                    xml,
                    "<object id=\"{id}\" type=\"model\" name=\"{}\"{number}><components>",
                    escape(&product.part_number)
                );
                for b in &bodies {
                    let _ = writeln!(xml, "<component objectid=\"{b}\"/>");
                }
                for (c, place) in &children {
                    let _ = writeln!(xml, "<component objectid=\"{c}\" transform=\"{place}\"/>");
                }
                xml.push_str("</components></object>\n");
                id
            }
        };
        self.objects[k] = Some(id);
        (id > 0).then_some(id)
    }
}

/// The model part of the whole. It lies at positive coordinates, as the
/// standard asks: what would not is shifted there as one, unless the
/// settings put it over the origin.
pub(super) fn model_xml(of: &Assembly, set: &ExportSettings) -> Result<String, GltfError> {
    // Refuses what is no tree.
    let (lo, hi) = of.bounds()?;
    if !lo.cmple(hi).all() {
        return Err(GltfError::Empty);
    }
    let mut bases = Bases::default();
    let of_body: Vec<Vec<Option<usize>>> = (of.products.iter())
        .map(|p| p.bodies.iter().map(|b| bases.of(b)).collect())
        .collect();
    let mut tree = Tree {
        of,
        xml: String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <model unit=\"millimeter\" xml:lang=\"en-US\" \
             xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\">\n<resources>\n",
        ),
        objects: vec![None; of.products.len()],
        next: BASES,
        bases: of_body,
    };
    bases.write(&mut tree.xml, BASES);
    let root = tree.object(0).ok_or(GltfError::Empty)?;
    let (turn, shift) = set.matrix((lo, hi));
    let mut move_by = turn * shift;
    if !set.grounded {
        let low = (turn * lo).min(turn * hi);
        move_by += (-low).max(DVec3::ZERO);
    }
    let mut xml = tree.xml;
    let place = match turn == DMat3::IDENTITY && move_by == DVec3::ZERO {
        true => String::new(),
        false => format!(" transform=\"{}\"", numbers(turn, move_by)),
    };
    let _ = writeln!(
        xml,
        "</resources>\n<build>\n<item objectid=\"{root}\"{place}/>\n</build>\n</model>"
    );
    Ok(xml)
}

/// The file of `of`, placed as `set` says.
pub(in crate::export) fn encode_model(
    of: &Assembly,
    set: &ExportSettings,
) -> Result<Vec<u8>, GltfError> {
    Ok(package(&model_xml(of, set)?))
}

#[cfg(test)]
#[path = "tree_tests.rs"]
mod tests;

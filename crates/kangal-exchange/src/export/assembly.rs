// SPDX-License-Identifier: AGPL-3.0-or-later
//! A part or a whole product as triangles (docs/design/hand-over.md, "A
//! product as a mesh file"): the model a STEP file is written from
//! ([`step::Model`]), every part meshed once, and where each of its instances
//! stands. 3MF keeps the tree; STL and OBJ take the bodies at their places.

use super::gltf::{GltfError, MOST_NODES};
use super::names::Names;
use super::step::{Model, Occurrence};
use super::{budget, threemf, Appearance, Body, ExportSettings, Format, Tolerance};
use glam::DVec3;
use kangal_kernel::brep::BodyKind;
use kangal_kernel::geom::Mesh;
use kangal_kernel::transform::Transform;

/// The most triangles a file without places may hold: some 2.5 GB as STL.
const MOST_TRIANGLES: usize = 50_000_000;

/// A product with its bodies as triangles in its own axes.
#[derive(Clone, Debug)]
pub struct Made {
    pub part_number: String,
    pub bodies: Vec<Body>,
    pub children: Vec<Occurrence>,
}

/// The products of a model, the first the root.
#[derive(Clone, Debug, Default)]
pub struct Assembly {
    pub products: Vec<Made>,
    /// The bodies without faces, left out, by name.
    pub skipped: Vec<String>,
    /// The bodies meshed coarser than asked, and how far off they are, mm.
    pub coarser: Vec<(String, f64)>,
}

/// A place where a product with bodies of its own stands.
#[derive(Clone, Debug)]
pub struct Instance {
    /// The names from the root down: `Gearbox.1\Pin.2`; the part number for
    /// the root itself.
    pub name: String,
    pub product: usize,
    /// From the axes of the product to those of the root.
    pub at: Transform,
}

/// `mesh` where `at` puts it, its triangles still facing outwards.
pub fn moved(mesh: &Mesh, at: &Transform) -> Mesh {
    let mut out = Mesh::default();
    for t in &mesh.tris {
        let [a, b, c] = t.p.map(|p| at.point(p));
        match at.is_mirror() {
            true => out.push_tri(a, c, b, t.face),
            false => out.push_tri(a, b, c, t.face),
        }
    }
    out
}

impl Assembly {
    /// The parts of `model`, their solids meshed within `tol`.
    pub fn of(model: &Model, tol: Tolerance) -> Result<Assembly, GltfError> {
        let mut out = Assembly::default();
        for product in &model.products {
            let mut bodies = Vec::new();
            for body in &product.bodies {
                let mesh = match &body.mesh {
                    Some(m) => m.clone(),
                    None if matches!(body.solid.kind(), Some(BodyKind::Wire | BodyKind::Point)) => {
                        Mesh::default()
                    }
                    None => {
                        let (mesh, off) = budget::mesh_within(&body.solid, tol);
                        out.coarser.extend(off.map(|off| (body.name.clone(), off)));
                        mesh
                    }
                };
                if mesh.tris.is_empty() {
                    out.skipped.push(body.name.clone());
                    continue;
                }
                let look = Appearance {
                    colour: body.colour,
                    material: body.material.clone(),
                };
                bodies.push(Body {
                    name: body.name.clone(),
                    mesh,
                    beams: None,
                    appearance: Some(look).filter(|a| !a.is_empty()),
                });
            }
            out.products.push(Made {
                part_number: product.part_number.clone(),
                bodies,
                children: product.children.clone(),
            });
        }
        if out.instances()?.is_empty() {
            return Err(GltfError::Empty);
        }
        Ok(out)
    }

    /// Every place of a product with bodies, in the order of the tree.
    pub fn instances(&self) -> Result<Vec<Instance>, GltfError> {
        let root = self.products.first().ok_or(GltfError::BadModel)?;
        let mut out = Vec::new();
        let top = (root.part_number.as_str(), Transform::identity());
        self.walk(0, top, true, &mut Vec::new(), &mut out)?;
        Ok(out)
    }

    fn walk(
        &self,
        k: usize,
        (name, at): (&str, Transform),
        root: bool,
        above: &mut Vec<usize>,
        out: &mut Vec<Instance>,
    ) -> Result<(), GltfError> {
        if above.contains(&k) {
            return Err(GltfError::Cycle);
        }
        let product = self.products.get(k).ok_or(GltfError::BadModel)?;
        if !product.bodies.is_empty() {
            if out.len() >= MOST_NODES {
                return Err(GltfError::TooLarge);
            }
            out.push(Instance {
                name: name.to_owned(),
                product: k,
                at,
            });
        }
        above.push(k);
        for c in &product.children {
            let below = match root {
                true => c.name.clone(),
                false => format!("{name}\\{}", c.name),
            };
            let place = c.placement.then(&at);
            self.walk(c.product, (below.as_str(), place), false, above, out)?;
        }
        above.pop();
        Ok(())
    }

    /// All bodies at their places, for a format that has none: named after
    /// their instance, and after the body where a part has several.
    pub fn placed(&self) -> Result<Vec<Body>, GltfError> {
        let instances = self.instances()?;
        let of = |k: usize| -> usize {
            let bodies = self.products[k].bodies.iter();
            bodies.map(|b| b.mesh.tris.len()).sum()
        };
        let count: usize = instances.iter().map(|i| of(i.product)).sum();
        if count > MOST_TRIANGLES {
            return Err(GltfError::TooLarge);
        }
        let mut out = Vec::new();
        for i in &instances {
            let bodies = &self.products[i.product].bodies;
            for b in bodies {
                out.push(Body {
                    name: match bodies.len() {
                        1 => i.name.clone(),
                        _ => format!("{}\\{}", i.name, b.name),
                    },
                    mesh: moved(&b.mesh, &i.at),
                    beams: None,
                    appearance: b.appearance.clone(),
                });
            }
        }
        Ok(out)
    }

    /// How many times each product stands in the whole.
    pub fn counts(&self) -> Result<Vec<usize>, GltfError> {
        let mut out = vec![0; self.products.len()];
        for i in self.instances()? {
            out[i.product] += 1;
        }
        Ok(out)
    }

    /// The corners of the box round everything.
    pub(super) fn bounds(&self) -> Result<(DVec3, DVec3), GltfError> {
        let (mut lo, mut hi) = (DVec3::MAX, DVec3::MIN);
        for i in self.instances()? {
            let tris = self.products[i.product].bodies.iter();
            for p in tris.flat_map(|b| &b.mesh.tris).flat_map(|t| t.p) {
                let p = i.at.point(p);
                (lo, hi) = (lo.min(p), hi.max(p));
            }
        }
        Ok((lo, hi))
    }
}

/// The mesh file of `of` in the format of `set`: 3MF with its tree, the
/// others with every body at its place.
pub fn encode(of: &Assembly, set: &ExportSettings) -> Result<Vec<u8>, GltfError> {
    if set.format == Format::ThreeMf {
        return threemf::encode_model(of, set);
    }
    let mut bodies = of.placed()?;
    set.place(&mut bodies);
    Ok(super::encode(set.format, &bodies))
}

/// A part with a file of its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartFile {
    /// With its ending.
    pub name: String,
    pub part_number: String,
    /// How many of it the whole has.
    pub count: usize,
    pub bytes: Vec<u8>,
}

/// A file for each part, in its own axes, as `set` says.
pub fn part_files(of: &Assembly, set: &ExportSettings) -> Result<Vec<PartFile>, GltfError> {
    let mut names = Names::default();
    let mut out = Vec::new();
    for (product, count) in of.products.iter().zip(of.counts()?) {
        if count == 0 {
            continue;
        }
        let mut bodies = product.bodies.clone();
        set.place(&mut bodies);
        out.push(PartFile {
            name: names.free(&product.part_number, set.format.extension()),
            part_number: product.part_number.clone(),
            count,
            bytes: super::encode(set.format, &bodies),
        });
    }
    Ok(out)
}

#[cfg(test)]
#[path = "assembly_tests.rs"]
pub(in crate::export) mod tests;

// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies that are there drawn once more in a preview: the copies of a
//! component, a part from a file (docs/design/view-display.md §7, "Smooth by
//! itself").

use super::{Build, Shape};
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::{Exact, Mesh};
use std::sync::Arc;

/// The solids taken so far, each with the shape it is of.
pub type Taken = Vec<(Shape, Arc<Solid>)>;

impl Build {
    /// The mesh of `shape` for a preview: it keeps the solid, so that the
    /// view can draw it as finely as it is looked at. Shapes that are one
    /// part in many places share the solid through `taken`.
    pub fn preview_of(&self, shape: &Shape, taken: &mut Taken) -> Mesh {
        let mut mesh = shape.mesh.lent().into_owned();
        // An imported mesh and an implicit result have no other triangles.
        let implicit = self.implicit.iter().any(|(f, _)| *f == shape.feature);
        if shape.is_mesh() || implicit {
            mesh.exact.clear();
            return mesh;
        }
        let (base, at) = shape.base();
        let known = taken.iter().find(|(s, _)| Shape::ptr_eq(s, base));
        let solid = match known {
            Some((_, solid)) => solid.clone(),
            None => {
                let solid = Arc::new(base.solid.clone());
                taken.push((base.clone(), solid.clone()));
                solid
            }
        };
        mesh.exact = vec![Exact {
            solid,
            at: at.copied().unwrap_or_default(),
        }];
        mesh
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Form, ShapeData};
    use super::*;
    use crate::doc::FeatureId;
    use glam::DVec3;
    use kangal_kernel::geom::Frame;
    use kangal_kernel::primitive::make_cylinder;
    use kangal_kernel::tess::tessellate;
    use kangal_kernel::transform::Transform;

    #[test]
    fn the_places_of_a_part_share_its_solid() {
        let solid = make_cylinder(&Frame::WORLD, 5.0, 20.0).unwrap();
        let mesh = tessellate(&solid);
        let shape = |solid: Solid, mesh: Mesh, from| {
            let form = Form::new(mesh, &[]);
            Shape::new(ShapeData {
                feature: FeatureId(1),
                index: form.index(),
                solid,
                mesh: form.mesh(),
                faces: Vec::new(),
                merged: Vec::new(),
                lone: Vec::new(),
                moved: None,
                from,
            })
        };
        let first = shape(solid.clone(), mesh.clone(), None);
        let t = Transform::translation(DVec3::X * 50.0);
        let from = Some(first.moved_from(&t));
        let second = shape(solid.transformed(&t), mesh.moved(&t), from);
        let build = Build::default();
        let mut taken = Taken::new();
        let mut all = build.preview_of(&first, &mut taken);
        all.join(build.preview_of(&second, &mut taken));
        assert_eq!(taken.len(), 1);
        let [a, b] = &all.exact[..] else {
            panic!("two places: {}", all.exact.len());
        };
        assert!(Arc::ptr_eq(&a.solid, &b.solid));
        assert_eq!((a.at, b.at), (Transform::identity(), t));
        // Moved as a whole, the solids go along.
        let moved = all.moved(&t);
        assert_eq!(moved.exact[0].at, t);
    }
}

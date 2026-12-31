// SPDX-License-Identifier: AGPL-3.0-or-later
//! A form gives in every place what the mesh moved there would.

use super::*;
use kangal_kernel::geom::Frame;
use kangal_kernel::primitive::make_cylinder;
use kangal_kernel::tess::tessellate;

fn same(a: &Mesh, b: &Mesh) {
    assert_eq!(a.tris.len(), b.tris.len());
    for (x, y) in a.tris.iter().zip(&b.tris) {
        assert!(x.p == y.p && x.normal == y.normal && x.face == y.face);
    }
    assert!(a.edges == b.edges && a.edge_of == b.edge_of);
}

/// A round body in few triangles, and in many.
fn meshes() -> [Mesh; 2] {
    let solid = make_cylinder(&Frame::WORLD, 5.0, 20.0).unwrap();
    let few = tessellate(&solid);
    // The same again and again: each face comes back in many runs.
    let mut many = few.clone();
    while many.tris.len() < 20_000 {
        many.tris.extend(&few.tris);
    }
    [few, many]
}

fn is_packed(form: &Form) -> bool {
    matches!(form.0.mesh, Own::Packed(..))
}

fn is_whole(form: &Form) -> bool {
    match &form.0.mesh {
        Own::Whole(_) => true,
        Own::Packed(_, whole) => whole.get().is_some(),
    }
}

#[test]
fn a_mesh_comes_back_as_it_was() {
    let [few, many] = meshes();
    assert!(!is_packed(&Form::new(few, &[])));
    let form = Form::new(many.clone(), &[]);
    assert!(is_packed(&form));
    let mesh = form.mesh();
    same(&mesh.lent(), &many);
    assert!(mesh.each_edge().map(|e| e.0).eq(many.edges.iter().copied()));
    assert_eq!(mesh.count(), many.tris.len());
    for i in [0, 7, many.tris.len() / 2, many.tris.len() - 1] {
        let (a, b) = (mesh.tri(i), many.tris[i]);
        assert!(a.p == b.p && a.normal == b.normal && a.face == b.face);
    }
    assert!(!is_whole(&form), "nothing asked for the whole mesh");
    same(&mesh, &many);
    assert!(is_whole(&form));
}

/// Normals of its own cannot be told from the corners: such a mesh stays.
#[test]
fn a_mesh_with_normals_of_its_own_is_not_packed() {
    let [_, mut many] = meshes();
    many.tris[5].normal = DVec3::X;
    assert!(!is_packed(&Form::new(many, &[])));
}

#[test]
fn a_place_gives_what_the_moved_mesh_gives() {
    let turn = Transform::rotation(DVec3::ZERO, DVec3::new(1.0, 2.0, 2.0), 0.8).unwrap();
    let t = turn.then(&Transform::translation(DVec3::new(30.0, -4.0, 7.0)));
    for mesh in meshes() {
        let moved = mesh.moved(&t);
        let form = Form::new(mesh, &[]);
        let (here, index) = (form.mesh().placed(&t), form.index().placed(&t));
        assert_eq!(here.bounds(), moved.bounds());
        assert_eq!(here.volume(), moved.volume());
        let there = PickIndex::new(&moved, &[]);
        for k in 0..60 {
            let a = k as f64 * 0.37;
            let origin = DVec3::new(200.0 * a.cos(), 200.0 * a.sin(), 90.0);
            let dir = (DVec3::new(30.0, -4.0, 7.0) - origin).normalize();
            let ray = Ray { origin, dir };
            let (d, i) = index.raycast(&here, &ray).expect("met");
            let (e, _) = there.raycast(&moved, &ray).expect("met");
            assert!((d - e).abs() < 1e-9, "ray {k}: {d} and {e} at {t:?}");
            let n = here.tri(i).normal;
            assert!(n.dot(dir) < 0.0, "met from outside");
            assert!(index.blocked(&here, &ray, d + 1e-6));
            assert!(!index.blocked(&here, &ray, d - 1e-6));
        }
        if is_packed(&form) {
            assert!(!is_whole(&form), "nothing asked for the whole mesh");
        }
        same(&here.lent(), &moved);
        // And as the mesh itself.
        same(&here, &moved);
        // There and back again is the first place.
        let back = here.placed(&t.inverse());
        assert!(
            back.bounds()
                .unwrap()
                .0
                .distance(form.mesh().bounds().unwrap().0)
                < 1e-9
        );
    }
}

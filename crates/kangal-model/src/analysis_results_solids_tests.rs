// SPDX-License-Identifier: AGPL-3.0-or-later
//! Volume meshes in a results file: they come back, and a reader without
//! them still finds the rest.

use super::*;
use crate::analysis_fields::{Fields, Skin, Step};
use crate::analysis_results::{decode, encode, Entry};
use glam::DVec3;
use kangal_analysis::flow::RoomGrid;
use kangal_kernel::stored::Writer;

/// A tetrahedron as form 1 writes it: this must not change.
fn tetrahedron() -> Vec<u8> {
    let mut w = Writer::default();
    w.index(4);
    for p in [DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::Z] {
        w.vec3(p);
    }
    // One block of four-node elements.
    [1, 0, 4, 0, 1, 2, 3].iter().for_each(|n| w.index(*n));
    // A set of nodes, no set of elements, a set of sides.
    w.index(1);
    w.text("face 0");
    [3, 0, 1, 2].iter().for_each(|n| w.index(*n));
    w.index(0);
    w.index(1);
    w.text("face 0");
    w.index(1);
    w.index(0);
    w.u8(3);
    // Four counts, nine measures, one note, nothing unmet.
    [4, 1, 4, 0].iter().for_each(|n| w.index(*n));
    (0..9).for_each(|i| w.u64(f64::from(i).to_bits()));
    w.index(1);
    w.text("a note");
    w.index(0);
    w.finish().unwrap()
}

fn kept(of: MeshOf, stamp: &str) -> KeptMesh {
    KeptMesh {
        of,
        stamp: stamp.into(),
        mesh: Arc::new(Meshed::from_bytes(&tetrahedron()).unwrap()),
    }
}

/// A study with values at nodes and a room, which stands at the end.
fn entries() -> Vec<Entry> {
    let room = RoomGrid {
        origin: [0.0; 3],
        step: 0.5,
        count: [2, 1, 1],
        depth: vec![0.25, 0.5],
        velocity: vec![[1.0, 2.0, 3.0]; 2],
        pressure: vec![4.0, 8.0],
        temperature: Vec::new(),
        share: Vec::new(),
        mach: Vec::new(),
        unburnt: Vec::new(),
        ..RoomGrid::default()
    };
    let fields = Fields {
        skin: Arc::new(Skin {
            nodes: vec![DVec3::ZERO, DVec3::X, DVec3::Y],
            triangles: vec![[0, 1, 2]],
            parabolic: false,
            faces: vec![0],
        }),
        steps: vec![Step {
            von_mises: vec![1.0, 2.0, 4.0],
            room: Some(Arc::new(room)),
            ..Step::default()
        }],
    };
    vec![(5, "s".into(), Arc::new(fields))]
}

#[test]
fn a_mesh_is_written_in_the_form_it_is_read_in() {
    let mesh = Meshed::from_bytes(&tetrahedron()).unwrap();
    assert_eq!((mesh.nodes(), mesh.elements()), (4, 1));
    assert_eq!(mesh.to_bytes(), Some(tetrahedron()));
}

#[test]
fn meshes_come_back_and_the_fields_beside_them_too() {
    let plain = encode("doc", &entries());
    let refined = MeshOf::Refined { study: 5, place: 0 };
    let all = [
        kept(MeshOf::Solid, "a"),
        kept(MeshOf::Body, "b"),
        kept(refined, "s"),
    ];
    let file = with_meshes(plain.clone(), &all);
    assert_eq!(decode(&file, "doc").unwrap(), entries());
    let back = meshes_in(&file);
    let told: Vec<(MeshOf, &str)> = back.iter().map(|m| (m.of, m.stamp.as_str())).collect();
    let expected = [(MeshOf::Solid, "a"), (MeshOf::Body, "b"), (refined, "s")];
    assert_eq!(told, expected);
    assert_eq!(back[2].mesh.to_bytes(), Some(tetrahedron()));
    // Without meshes it is the plain file.
    assert_eq!(with_meshes(plain.clone(), &[]), plain);
    assert!(meshes_in(&plain).is_empty());
}

/// A mesh of a later form, or of something not known, is passed over and the
/// next one is read from its right place.
#[test]
fn an_unknown_mesh_is_passed_over() {
    let file = with_meshes(
        encode("doc", &entries()),
        &[kept(MeshOf::Solid, "a"), kept(MeshOf::Body, "b")],
    );
    let as_text = |from: &str, to: &str| {
        let at = file.windows(from.len()).position(|w| w == from.as_bytes());
        let mut out = file.clone();
        out.splice(at.unwrap()..at.unwrap() + from.len(), to.bytes());
        out
    };
    for other in [
        as_text("\"solid\"", "\"later\""),
        as_text("\"form\":1", "\"form\":2"),
    ] {
        let back = meshes_in(&other);
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].stamp, "b");
    }
    assert!(meshes_in(&file[..40]).is_empty());
}

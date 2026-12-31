// SPDX-License-Identifier: AGPL-3.0-or-later
//! Duplicate, delete, and the change of mesh of studies joined by feeds.

use crate::fixture::Bench;
use crate::*;
use serde_json::json;

#[test]
fn a_duplicate_has_the_setup_new_ids_and_no_solution() {
    let mut b = Bench::computed();
    let id = b.id("Frequency.2");
    let copy = b.doc.duplicate(&b.kinds, id, MeshCopy::Shared).unwrap();
    assert_eq!(b.name(copy), "Frequency.3");
    let (old, new) = (b.doc.study(id).unwrap(), b.doc.study(copy).unwrap());
    assert_eq!((new.mesh, &new.feeds), (old.mesh, &old.feeds));
    assert_eq!(new.solution.done, None);
    assert_ne!(new.conditions[0].id, old.conditions[0].id);
    assert_eq!(new.conditions[0].name, "Clamp.7");
    assert_eq!(check(&b.doc, &b.kinds), Ok(()));
    // The mesh is there; the original stays as it is.
    let report = b.compute(&Targets::All);
    assert_eq!(b.made(&report), (vec![], vec!["Frequency.3".to_owned()]));
    let done = |id| b.doc.study(id).unwrap().solution.done.clone().unwrap();
    assert_eq!(done(id).stamp, done(copy).stamp);
}

#[test]
fn a_duplicate_with_its_own_mesh_leaves_the_first_mesh_alone() {
    let mut b = Bench::computed();
    let id = b.id("Static.4");
    let copy = b.doc.duplicate(&b.kinds, id, MeshCopy::Copied).unwrap();
    let mesh = b.doc.study(copy).unwrap().mesh.unwrap();
    assert_eq!(b.name(mesh), "Mesh.3");
    b.doc
        .mesh_mut(mesh)
        .unwrap()
        .settings
        .insert("size".into(), json!(1));
    let report = b.compute(&Targets::All);
    let made = (vec!["Mesh.3".to_owned()], vec!["Static.5".to_owned()]);
    assert_eq!(b.made(&report), made);
    // A fed study cannot leave the mesh of its source.
    let fed = b.id("Frequency.2");
    let (from, meshes) = (b.id("Static.1"), b.doc.meshes.len());
    let found = b.doc.duplicate(&b.kinds, fed, MeshCopy::Copied);
    assert!(matches!(found, Err(Problem::OtherMesh { from: f, .. }) if f == from));
    assert_eq!(b.doc.meshes.len(), meshes);
}

#[test]
fn shared_items_can_be_duplicated() {
    let mut b = Bench::computed();
    let mesh = b.id("Mesh.1");
    let copy = b.doc.duplicate(&b.kinds, mesh, MeshCopy::Shared).unwrap();
    assert_eq!(b.doc.mesh(copy).unwrap().done, None);
    assert!(b.doc.users_of(copy).is_empty());
    let set = b.id("Material.1");
    let copy = b.doc.duplicate(&b.kinds, set, MeshCopy::Shared).unwrap();
    assert_eq!(b.name(copy), "Material.3");
    let geometry = b.id("Cover");
    let copy = b
        .doc
        .duplicate(&b.kinds, geometry, MeshCopy::Shared)
        .unwrap();
    assert_eq!(b.name(copy), "Cover.1");
}

#[test]
fn delete_says_who_uses_the_item() {
    let mut b = Bench::computed();
    let before = b.doc.clone();
    let (mesh, source) = (b.id("Mesh.1"), b.id("Static.1"));
    let InUse(users) = b.doc.delete(&[mesh], false).unwrap_err();
    assert_eq!(users.len(), 6);
    assert!(users
        .iter()
        .all(|(id, u)| *id == mesh && u.how == How::Uses));
    let InUse(users) = b.doc.delete(&[source], false).unwrap_err();
    let by = b.id("Frequency.2");
    let how = How::Fed(Quantity::StressState);
    assert_eq!(users, [(source, Use { by, how })]);
    assert_eq!(b.doc, before);
    // With the study it feeds, nobody is left who takes it.
    assert_eq!(b.doc.delete(&[source, by], false), Ok(2));
    assert_eq!(check(&b.doc, &b.kinds), Ok(()));
}

#[test]
fn what_lost_its_input_is_incomplete_not_computed_without() {
    let mut b = Bench::computed();
    let (mesh, source) = (b.id("Mesh.2"), b.id("Static.1"));
    b.doc.delete(&[source, mesh], true).unwrap();
    assert_eq!(check(&b.doc, &b.kinds), Ok(()));
    let input = Missing::Input(Quantity::StressState);
    assert_eq!(b.status("Frequency.2"), Status::Incomplete(vec![input]));
    let no_mesh = Status::Incomplete(vec![Missing::Mesh]);
    assert_eq!(b.status("Static.4"), no_mesh);
    // Linked again, it can be computed.
    let id = b.id("Frequency.2");
    b.doc.study_mut(id).unwrap().feeds[0].from = Some(b.id("Static.2"));
    let report = b.compute(&Targets::All);
    assert_eq!(b.made(&report).1, ["Frequency.2"]);
    // The whole cover.
    let cover = b.id("Cover");
    b.doc.delete(&[cover], true).unwrap();
    assert_eq!(check(&b.doc, &b.kinds), Ok(()));
    let Status::Incomplete(missing) = b.status("Static.4") else {
        panic!("it has no geometry")
    };
    assert!(missing.contains(&Missing::Geometry));
}

#[test]
fn a_deleted_solution_is_computed_again_and_ids_are_not_given_twice() {
    let mut b = Bench::computed();
    let study = b.id("Static.4");
    let solution = b.doc.study(study).unwrap().solution.id;
    assert_eq!(b.doc.delete(&[solution, 5000], false), Ok(1));
    assert_eq!(b.stale(), ["Static.4"]);
    b.compute(&Targets::All);
    assert_eq!(b.doc.study(study).unwrap().solution.id, solution);
    let next = b.doc.next_id;
    let force = b.id("Force.1");
    b.doc.delete(&[force], false).unwrap();
    assert_eq!(b.doc.take_id(), next);
}

#[test]
fn studies_joined_by_feeds_change_their_mesh_together() {
    let mut b = Bench::computed();
    let (source, fed) = (b.id("Static.1"), b.id("Frequency.2"));
    let geometry = b.id("Bracket");
    let mesh = b.doc.add_mesh(geometry);
    let uses = Uses {
        mesh: Some(mesh),
        ..Uses::of(b.doc.study(source).unwrap())
    };
    let alone = b.doc.set_uses(&b.kinds, &[source], uses);
    let (from, to) = (source, fed);
    assert_eq!(alone, Err(Problem::OtherMesh { from, to }));
    let joined = b.doc.joined_by_feeds(fed);
    assert_eq!(joined, [source, fed]);
    b.doc.set_uses(&b.kinds, &joined, uses).unwrap();
    let report = b.compute(&Targets::All);
    assert_eq!(b.made(&report).0, ["Mesh.3"]);
    assert_eq!(b.made(&report).1, ["Static.1", "Frequency.2"]);
}

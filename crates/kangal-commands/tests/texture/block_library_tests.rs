// SPDX-License-Identifier: AGPL-3.0-or-later
//! The library of a user's own blocks (docs/design/artisan-core.md §19): two
//! people share a folder, one saves a block and changes it, the other places
//! it linked and takes the change when they choose to.

use crate::artisan::{ArtisanEdit, Fragment};
use crate::artisan_cluster::{ClusterEdit, Definition, CLUSTER};
use crate::block_library::{Linked, NewBlock};
use crate::common::products::Disk;
use crate::doc::FeatureId;
use crate::options::{table::BLOCKS_FOLDER, RowValue};
use crate::workspace::Workspace;
use kangal_artisan::{Node, NodeId, PortRef, Value};

const SLIDER: &str = "input.slider@1";

fn person() -> Workspace {
    let mut ws = Workspace::new();
    let folder = RowValue::Text("/firm/blocks".into());
    ws.cx.options.set(&BLOCKS_FOLDER, &folder).unwrap();
    ws
}

fn edit(ws: &mut Workspace, g: FeatureId, e: ArtisanEdit) -> Option<u32> {
    ws.artisan_edit(g, &e).unwrap()
}

fn cluster(change: ClusterEdit) -> ArtisanEdit {
    ArtisanEdit::Cluster { change }
}

fn node(ws: &Workspace, g: FeatureId, id: NodeId) -> Node {
    let graph = &ws.artisan(g).unwrap().graph.graph;
    graph.node(id).unwrap().clone()
}

/// A graph with a cluster "Sum" of a slider at 4 and an adder, whose free
/// input is its own.
fn with_sum(ws: &mut Workspace) -> (FeatureId, NodeId) {
    assert!(ws.run("artisan_create"));
    let g = ws.graphs()[0].0;
    let mut add = |ty: &str| NodeId(ws.place_block(g, ty).unwrap());
    let (outer, inner, sum) = (add(SLIDER), add(SLIDER), add("math.add@1"));
    let four = ArtisanEdit::SetConstant {
        node: inner,
        port: "value".into(),
        values: vec![Value::Number(4.0)],
    };
    edit(ws, g, four);
    let port = crate::artisan::registry().get(SLIDER).unwrap().outputs[0].name;
    for (from, to) in [(outer, "a"), (inner, "b")] {
        let (from, to) = (PortRef::new(from, port), PortRef::new(sum, to));
        edit(ws, g, ArtisanEdit::Connect { from, to });
    }
    let make = ClusterEdit::Make {
        nodes: vec![inner, sum],
        name: "Sum".into(),
    };
    (g, NodeId(edit(ws, g, cluster(make)).unwrap()))
}

fn block(ws: &Workspace, g: FeatureId, id: NodeId) -> NewBlock {
    NewBlock {
        name: "Sum".into(),
        group: "Numbers".into(),
        note: "Adds four".into(),
        picture: String::new(),
        blocks: Fragment::of(&ws.artisan(g).unwrap().graph, &[id]),
        replaces: None,
    }
}

/// Changes the slider inside the cluster `id` to 9 and saves it again.
fn save_again(ws: &mut Workspace, disk: &mut Disk, g: FeatureId, id: NodeId, seen: u32) {
    let d = Definition::of(&node(ws, g, id)).unwrap();
    let inner = d.blocks.nodes.iter().find(|n| n.ty == SLIDER).unwrap().id;
    let nine = ArtisanEdit::SetConstant {
        node: inner,
        port: "value".into(),
        values: vec![Value::Number(9.0)],
    };
    edit(ws, g, nine.within(&[id]));
    let there = ws.block_library().find("sum").unwrap().about.id.clone();
    let new = NewBlock {
        replaces: Some((there, seen)),
        ..block(ws, g, id)
    };
    ws.save_to_library(new).unwrap();
    disk.serve(ws);
}

#[test]
fn a_linked_block_says_what_changed_and_changes_when_told_to() {
    let mut disk = Disk::new();
    let mut maker = person();
    let (g, own) = with_sum(&mut maker);
    let sum = block(&maker, g, own);
    maker.save_to_library(sum).unwrap();
    disk.serve(&mut maker);
    let file = "/firm/blocks/Sum.kblocks";
    assert!(disk.files.contains_key(file), "{:?}", disk.files.keys());

    let mut user = person();
    user.want_block_library(false);
    disk.serve(&mut user);
    let there = user.block_library().blocks()[0].clone();
    assert_eq!((there.about.version, &*there.about.group), (1, "Numbers"));
    assert_eq!(there.picture(), "math.add@1");
    assert!(user.run("artisan_create"));
    let h = user.graphs()[0].0;
    let fragment = user.library_fragment(&there.about.id, true).unwrap();
    let offset = [0.0, 0.0];
    let paste = ArtisanEdit::Paste { fragment, offset };
    let placed = NodeId(edit(&mut user, h, paste).unwrap());
    let state = |ws: &Workspace, g, id| Linked::of(&node(ws, g, id), ws.block_library());
    let now = state(&user, h, placed).unwrap();
    assert_eq!((now.version, now.other, now.changed_here), (1, None, false));
    // A copy follows nothing.
    assert_eq!(state(&maker, g, own), None);

    save_again(&mut maker, &mut disk, g, own, 1);
    user.want_block_library(true);
    disk.serve(&mut user);
    assert_eq!(state(&user, h, placed).unwrap().other, Some(2));
    let result = |ws: &Workspace| {
        let report = ws.artisan_report(h, false).unwrap();
        report.node(placed).unwrap().outputs[0].first.clone()
    };
    let port = &node(&user, h, placed);
    let def = crate::artisan::registry().of(port).unwrap();
    let one = ArtisanEdit::SetConstant {
        node: placed,
        port: def.inputs[0].name.into(),
        values: vec![Value::Number(1.0)],
    };
    edit(&mut user, h, one);
    assert_eq!(result(&user), ["5"], "nothing changes by itself");
    let change = user.library_update(&node(&user, h, placed)).unwrap();
    edit(&mut user, h, change);
    assert_eq!(result(&user), ["10"], "the value at its input stays");
    let now = state(&user, h, placed).unwrap();
    assert_eq!((now.version, now.other, now.changed_here), (2, None, false));
    // The part opens the same without the library.
    let text = user.document_text();
    let mut alone = Workspace::new();
    assert!(alone.opened(&text, None));
    let nodes = &alone.artisan(h).unwrap().graph.graph.nodes;
    assert!(nodes.iter().any(|n| n.ty == CLUSTER));
}

#[test]
fn what_somebody_saved_meanwhile_is_not_lost() {
    let mut disk = Disk::new();
    let mut one = person();
    let (g, own) = with_sum(&mut one);
    let sum = block(&one, g, own);
    one.save_to_library(sum).unwrap();
    disk.serve(&mut one);
    // The same name again is another block's.
    let sum = block(&one, g, own);
    one.save_to_library(sum).unwrap();
    disk.serve(&mut one);
    let said = one.status_text.clone().unwrap_or_default();
    assert!(said.contains("choose another name"), "{said}");

    let mut two = person();
    let (k, other) = with_sum(&mut two);
    two.want_block_library(false);
    disk.serve(&mut two);
    save_again(&mut one, &mut disk, g, own, 1);
    let kept = disk.files.clone();
    save_again(&mut two, &mut disk, k, other, 1);
    let said = two.status_text.clone().unwrap_or_default();
    assert!(said.contains("meanwhile"), "{said}");
    assert_eq!(disk.files, kept);
    assert_eq!(two.block_library().blocks()[0].about.version, 2);

    // A file that is none is named, the others stand.
    disk.files
        .insert("/firm/blocks/x.kblocks".into(), "x".into());
    two.want_block_library(true);
    disk.serve(&mut two);
    assert_eq!(two.block_library().blocks().len(), 1);
    assert_eq!(two.block_library().problems.len(), 1);
}

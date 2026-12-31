// SPDX-License-Identifier: AGPL-3.0-or-later
//! Artisan as a workbench (docs/design/artisan-core.md §16): blocks from
//! the ribbon's commands, the part's parameters as blocks that read and
//! drive them, the refusal of cycles, and the ready examples.

use crate::artisan::{ArtisanEdit, DIMENSION};
use crate::artisan_blocks::blocks;
use crate::artisan_examples::EXAMPLES;
use crate::artisan_workbench::{Source, TAB};
use crate::command::{FieldValue, FileRequest};
use crate::doc::FeatureId;
use crate::params::ParamKind;
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::DVec2;
use kangal_artisan::{NodeId, PortRef, Value};
use std::f64::consts::PI;

fn id_of(s: &Session, name: &str) -> FeatureId {
    let features = &s.cx.doc.state.features;
    let found = features.iter().find(|f| f.name == name);
    found.unwrap_or_else(|| panic!("no {name}")).id
}

fn volume(s: &Session) -> f64 {
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let solid = &s.cx.build.shapes[0].solid;
    assert_eq!(kangal_kernel::check_solid(solid), Ok(()));
    crate::measure::solid_properties(solid).unwrap().volume
}

/// A disc of radius 60, 10 thick, and the user parameter `width` = 25.
fn disc() -> Session {
    let mut s = Session::new();
    assert!(s.run("sketch"));
    let xy = id_of(&s, "xy plane");
    s.click(xy, false);
    let id = s.cx.active_sketch.expect("the plane was accepted");
    s.cx.doc.sketch_mut(id).unwrap().add(SketchEntity::Circle {
        center: DVec2::ZERO,
        radius: 60.0,
    });
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(10.0));
    s.ok();
    assert_eq!(s.error, None);
    s.add_parameter_value(ParamKind::Length, Some("width"), 25.0)
        .unwrap();
    s
}

fn edit(s: &mut Session, g: FeatureId, e: ArtisanEdit) -> Result<Option<u32>, String> {
    s.artisan_edit(g, &e)
}

/// A dimension block of the parameter called `name`.
fn dimension(s: &mut Session, g: FeatureId, name: &str) -> NodeId {
    let target = s.cx.doc.resolve_param(name).expect("a parameter");
    let fragment = s
        .artisan_source_fragment(g, &Source::Parameter(target))
        .unwrap();
    let offset = [0.0, 0.0];
    let made = edit(s, g, ArtisanEdit::Paste { fragment, offset });
    NodeId(made.unwrap().unwrap())
}

fn wire(s: &mut Session, g: FeatureId, a: NodeId, b: NodeId) -> Result<Option<u32>, String> {
    let from = PortRef::new(a, "value");
    let to = PortRef::new(b, "value");
    edit(s, g, ArtisanEdit::Connect { from, to })
}

fn type_value(s: &mut Session, g: FeatureId, node: NodeId, v: f64) {
    let e = ArtisanEdit::SetConstant {
        node,
        port: "value".into(),
        values: vec![Value::Number(v)],
    };
    edit(s, g, e).unwrap();
}

#[test]
fn the_ribbon_puts_blocks_into_a_graph_and_leaving_returns() {
    let mut s = disc();
    assert!(s.set_ribbon_tab("tab_surface"));
    assert!(s.set_ribbon_tab(TAB));
    assert!(s.graphs().is_empty(), "opening the workbench adds nothing");
    for b in blocks() {
        assert!(s.run(b.command), "{}", b.command);
    }
    let [(g, _)] = s.graphs()[..] else {
        panic!("one graph for every block")
    };
    let doc = s.artisan(g).unwrap().graph.clone();
    let types: Vec<&str> = doc.graph.nodes.iter().map(|n| n.ty.as_str()).collect();
    assert_eq!(types, blocks().map(|b| b.node).collect::<Vec<_>>());
    // No block lies on another.
    let at: Vec<_> = doc.layout.positions.values().collect();
    assert!((1..at.len()).all(|i| !at[..i].contains(&at[i])));
    assert!(s.run("artisan_leave"));
    assert_eq!(s.ribbon_tab(), Some("tab_surface"));
}

#[test]
fn a_wire_drives_the_length_of_a_pad() {
    let mut s = disc();
    assert!(s.run("artisan_create"));
    let g = s.graphs()[0].0;
    let width = dimension(&mut s, g, "width");
    let length = dimension(&mut s, g, "Pad.1\\FirstLimit\\Length");
    // Unwired it reads.
    let read = s.artisan_report(g, false).unwrap();
    let of = |n| read.node(n).unwrap().clone();
    assert_eq!(of(length).outputs[0].first, ["10"]);
    assert_eq!(of(width).label.as_deref(), Some("width"));
    // Wired it drives: the pad is 25 long.
    wire(&mut s, g, width, length).unwrap();
    assert!((volume(&s) - PI * 3600.0 * 25.0).abs() < 1e-6);
    // The parameter it follows is changed: so is the pad.
    let p = s.cx.doc.resolve_param("width").unwrap();
    s.set_parameter_value(&p, 40.0).unwrap();
    assert!((volume(&s) - PI * 3600.0 * 40.0).abs() < 1e-6);
    // The driven length cannot be typed elsewhere.
    let l = s.cx.doc.resolve_param("Pad.1\\FirstLimit\\Length").unwrap();
    assert!(s.set_parameter_value(&l, 5.0).is_err());
    // Saved and opened, it still drives.
    let text = s.document_text();
    let mut again = Session::new();
    assert!(again.opened(&text, None));
    assert!((volume(&again) - PI * 3600.0 * 40.0).abs() < 1e-6);
    // Undone wire by wire: the pad keeps its own length again.
    s.run("undo");
    s.run("undo");
    assert!((volume(&s) - PI * 3600.0 * 10.0).abs() < 1e-6);
}

#[test]
fn driving_what_the_graph_reads_is_refused_in_words() {
    let mut s = disc();
    assert!(s.run("artisan_create"));
    let g = s.graphs()[0].0;
    let read = dimension(&mut s, g, "width");
    let write = dimension(&mut s, g, "width");
    let e = wire(&mut s, g, read, write).unwrap_err();
    assert!(e.contains("cycle") && e.contains("width"), "{e}");
    // Through a formula too: width = length * 2, and length from width.
    let w = s.cx.doc.resolve_param("width").unwrap();
    s.set_formula(&w, "`Pad.1\\FirstLimit\\Length` * 2")
        .unwrap();
    let length = dimension(&mut s, g, "Pad.1\\FirstLimit\\Length");
    let e = wire(&mut s, g, read, length).unwrap_err();
    assert!(e.contains("cycle") && e.contains("width"), "{e}");
    // The geometry of the pad cannot drive the pad.
    let pad = crate::command::SelItem::Feature(id_of(&s, "Pad.1"));
    let fragment = s.artisan_source_fragment(g, &Source::Item(pad)).unwrap();
    let offset = [0.0, 300.0];
    let body = edit(&mut s, g, ArtisanEdit::Paste { fragment, offset });
    let body = NodeId(body.unwrap().unwrap());
    let ty = "geometry.measure@1".to_owned();
    let measure = edit(&mut s, g, ArtisanEdit::AddNode { ty, at: None });
    let measure = NodeId(measure.unwrap().unwrap());
    let link = |a, p: &str, b, q: &str| ArtisanEdit::Connect {
        from: PortRef::new(a, p),
        to: PortRef::new(b, q),
    };
    edit(&mut s, g, link(body, "geometry", measure, "geometry")).unwrap();
    let e = edit(&mut s, g, link(measure, "volume", length, "value")).unwrap_err();
    assert!(e.contains("cycle") && e.contains("Pad.1"), "{e}");
}

#[test]
fn a_value_the_parameter_cannot_take_fails_with_its_reason() {
    let mut s = disc();
    s.add_parameter_value(ParamKind::Integer, Some("n"), 6.0)
        .unwrap();
    assert!(s.run("artisan_create"));
    let g = s.graphs()[0].0;
    let n = dimension(&mut s, g, "n");
    type_value(&mut s, g, n, 8.0);
    let value = |s: &Session| {
        let p = s.cx.doc.resolve_param("n").unwrap();
        s.cx.doc.param_value(&p).unwrap().0
    };
    assert_eq!(value(&s), 8.0);
    // Two values for one parameter.
    let e = ArtisanEdit::SetConstant {
        node: n,
        port: "value".into(),
        values: vec![Value::Number(1.0), Value::Number(2.0)],
    };
    edit(&mut s, g, e).unwrap();
    let error = s.artisan_results(g).unwrap().error.clone().unwrap();
    assert!(error.contains("n: 2 values"), "{error}");
    assert_eq!(value(&s), 8.0, "the parameter keeps its last value");
}

#[test]
fn every_parameter_of_the_part_becomes_a_block_in_a_named_group() {
    let mut s = disc();
    assert!(s.run("artisan_parameters"));
    let g = s.graphs()[0].0;
    let doc = s.artisan(g).unwrap().graph.clone();
    assert!(doc.graph.nodes.iter().all(|n| n.ty == DIMENSION));
    assert_eq!(doc.graph.nodes.len(), s.cx.doc.param_rows().len());
    let names: Vec<&str> = doc.layout.groups.iter().map(|x| x.name.as_str()).collect();
    assert!(
        names.contains(&"Parameters") && names.contains(&"Pad.1"),
        "{names:?}"
    );
    assert!(
        (volume(&s) - PI * 36000.0).abs() < 1e-6,
        "nothing is driven"
    );
}

#[test]
fn every_example_opens_and_makes_a_valid_solid() {
    for e in EXAMPLES {
        let mut s = Session::new();
        let g = s.open_artisan_example(e.key).unwrap();
        let results = s.artisan_results(g).unwrap();
        assert_eq!(results.error, None, "{}", e.key);
        for (node, state) in &results.states {
            assert_eq!(*state, kangal_artisan::NodeState::Ok, "{} {node}", e.key);
        }
        assert!(volume(&s) > 1000.0, "{}", e.key);
        assert_eq!(s.cx.build.shapes[0].solid.lumps.len(), 1, "{}", e.key);
    }
}

#[test]
fn the_flange_example_has_the_volume_of_its_dimensions() {
    let mut s = Session::new();
    s.open_artisan_example("flange").unwrap();
    let area = |d: f64| PI * d * d / 4.0;
    let want = (area(160.0) - area(60.0) - 8.0 * area(13.0)) * 18.0;
    assert!((volume(&s) - want).abs() < 1e-6 * want, "{}", volume(&s));
}

/// The slider of the graph `g` with the name `name` set to `v`.
fn slide(s: &mut Session, g: FeatureId, name: &str, v: f64) {
    let layout = &s.artisan(g).unwrap().graph.layout;
    let node = layout.names.iter().find(|n| n.1 == name);
    let node = *node.unwrap().0;
    let edit = ArtisanEdit::SetConstant {
        node,
        port: "value".into(),
        values: vec![Value::Number(v)],
    };
    s.artisan_edit(g, &edit).unwrap();
}

#[test]
fn the_part_follows_the_item_that_fits() {
    let mut s = Session::new();
    let g = s.open_artisan_example("gear").unwrap();
    // The gear has the teeth, the bore and the width of its row.
    let is_gear = |s: &Session, teeth: usize, outside: f64, bore: f64| {
        let solid = &s.cx.build.shapes[0].solid;
        // Eight sides for each tooth, the bore (one face or two), two ends.
        let sides = solid.faces.len() - 2 - 8 * teeth;
        assert!((1..=2).contains(&sides), "{sides}");
        // The tips lie on the outer diameter, the roots 2.25 modules below.
        let module = outside / (teeth as f64 + 2.0);
        let radius = |v: &crate::DVec3| v.truncate().length();
        let on = |r: f64| {
            solid
                .vertices
                .iter()
                .filter(|v| (radius(v) - r).abs() < 1e-6)
                .count()
        };
        assert_eq!(on(outside / 2.0), 4 * teeth);
        assert_eq!(on(outside / 2.0 - 2.25 * module), 4 * teeth);
        // Tooth and gap are as wide on the pitch circle: about half of the
        // ring between roots and tips is there.
        let disc = |d: f64| PI / 4.0 * d * d * 20.0;
        let root = disc(outside - 4.5 * module);
        let part = (volume(s) + disc(bore) - root) / (disc(outside) - root);
        assert!((0.42..0.58).contains(&part), "{part}");
    };
    is_gear(&s, 30, 64.0, 12.0);
    slide(&mut s, g, "Teeth at least", 41.0);
    is_gear(&s, 50, 104.0, 15.0);
}

#[test]
fn a_catalogue_is_filled_from_a_file_and_read_again() {
    use crate::item::{block::CATALOGUE, of_node};
    use crate::session_catalogue::Block;
    let mut s = Session::new();
    assert!(s.run("artisan_create"));
    let g = s.graphs()[0].0;
    let node = NodeId(s.place_block(g, CATALOGUE).unwrap());
    let feature = Some(g);
    let block = Block {
        feature,
        inside: Vec::new(),
        node,
    };
    assert!(s.read_catalogue_again(&block).is_err());
    s.choose_catalogue_file(&block);
    let Some(FileRequest::Text { field, .. }) = s.cx.file_request.take() else {
        panic!("no file is asked for");
    };
    s.text_file(field, "tubes.csv", "Name,Wall (mm)\nA,1.5\nB,2\n");
    let count = |s: &Session| {
        let graph = &s.artisan(g).unwrap().graph.graph;
        of_node(graph.node(node).unwrap()).unwrap().items.len()
    };
    assert_eq!(count(&s), 2);
    s.read_catalogue_again(&block).unwrap();
    let asked = s.cx.file_request.take();
    let again = |r: &FileRequest| matches!(r, FileRequest::TextAgain { location, .. } if location == "tubes.csv");
    assert!(asked.as_ref().is_some_and(again), "{asked:?}");
    s.text_file(field, "tubes.csv", "Name,Wall (mm)\nA,1.5\nB,2\nC,3\n");
    assert_eq!(count(&s), 3);
    assert_eq!(s.status_text.as_deref(), Some("new items: 1"));
    // One that is no table changes nothing and says why.
    s.choose_catalogue_file(&block);
    s.text_file(field, "tubes.csv", "");
    assert_eq!(count(&s), 3);
    assert!(s.run("undo"));
    assert_eq!(count(&s), 2);
}

#[test]
fn blocks_put_into_a_cluster_give_the_same_part_and_come_back() {
    use crate::artisan_cluster::{ClusterEdit, CLUSTER};
    let mut s = Session::new();
    let g = s.open_artisan_example("flange").unwrap();
    let before = volume(&s);
    let nodes: Vec<(NodeId, String)> = {
        let graph = &s.artisan(g).unwrap().graph.graph;
        graph.nodes.iter().map(|n| (n.id, n.ty.clone())).collect()
    };
    let blocks: Vec<NodeId> = nodes
        .iter()
        .filter(|(_, ty)| !ty.starts_with("part.output") && !ty.starts_with("input."))
        .map(|n| n.0)
        .collect();
    let cluster = |change| ArtisanEdit::Cluster { change };
    let make = |nodes| {
        cluster(ClusterEdit::Make {
            nodes,
            name: "Disc".into(),
        })
    };
    // The block that writes the part stays beside the others.
    let all = nodes.iter().map(|n| n.0).collect();
    edit(&mut s, g, make(all)).unwrap();
    let left = |s: &Session| s.artisan(g).unwrap().graph.graph.nodes.clone();
    let types: Vec<String> = left(&s).into_iter().map(|n| n.ty).collect();
    assert!(
        types.iter().any(|t| t.starts_with("part.output")),
        "{types:?}"
    );
    assert_eq!(types.iter().filter(|t| *t == CLUSTER).count(), 1);
    assert_eq!(volume(&s), before);
    assert!(s.run("undo"));
    let writes = nodes.iter().filter(|n| n.1.starts_with("part.output"));
    let refused = edit(&mut s, g, make(writes.map(|n| n.0).collect())).unwrap_err();
    assert!(refused.contains("outside a cluster"), "{refused}");

    let made = NodeId(edit(&mut s, g, make(blocks.clone())).unwrap().unwrap());
    let graph = s.artisan(g).unwrap().graph.clone();
    assert_eq!(graph.graph.node(made).unwrap().ty, CLUSTER);
    assert_eq!(graph.graph.nodes.len(), nodes.len() - blocks.len() + 1);
    assert_eq!(volume(&s), before);

    // One cluster in another.
    let outer = NodeId(edit(&mut s, g, make(vec![made])).unwrap().unwrap());
    assert_eq!(volume(&s), before);
    let open = |node| cluster(ClusterEdit::Open { node });
    edit(&mut s, g, open(outer)).unwrap();
    let graph = &s.artisan(g).unwrap().graph.graph;
    let inner = graph.nodes.iter().find(|n| n.ty == CLUSTER).unwrap().id;
    edit(&mut s, g, open(inner)).unwrap();
    let graph = &s.artisan(g).unwrap().graph.graph;
    assert_eq!(graph.nodes.len(), nodes.len());
    assert!(graph.nodes.iter().all(|n| n.ty != CLUSTER));
    assert_eq!(volume(&s), before);
}

#[test]
fn blocks_saved_from_one_part_build_the_same_in_another() {
    let mut a = Session::new();
    let graph = a.open_artisan_example("flange").unwrap();
    let doc = a.artisan(graph).unwrap().graph.clone();
    let ids: Vec<NodeId> = doc.graph.nodes.iter().map(|n| n.id).collect();
    let blocks = crate::artisan::Fragment::of(&doc, &ids);
    a.save_blocks("Flange", blocks).unwrap();
    let Some(FileRequest::Export {
        bytes, extension, ..
    }) = a.cx.file_request.take()
    else {
        panic!("no file asked for");
    };

    let mut b = Session::new();
    assert!(b.run("artisan_insert_file"));
    assert_eq!(b.cx.file_request.take(), Some(FileRequest::Import));
    assert_eq!(b.import_filter().1, [extension]);
    assert!(!b.import_file("Flange.kblocks", b"nothing"));
    assert!(b.import_file("Flange.kblocks", &bytes));
    b.run("update");
    assert!((volume(&a) - volume(&b)).abs() < 1e-6);
    // The next import is an ordinary one again.
    assert!(b.import_filter().1.contains(&"stl"));
}

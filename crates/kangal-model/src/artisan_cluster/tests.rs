// SPDX-License-Identifier: AGPL-3.0-or-later
//! Clusters: their ports and settings, changes inside, old ones.

use super::*;
use crate::artisan::{registry, run_graph, ArtisanEdit};
use crate::doc::{Document, FeatureId};
use kangal_artisan::{ValueType, Wire};

const SLIDER: &str = "input.slider@1";
const ADD: &str = "math.add@1";

fn slider(id: u32, v: f64) -> Node {
    let mut n = Node::new(NodeId(id), SLIDER);
    let v = Value::Number(v);
    n.constants.insert("value".into(), vec![v]);
    n
}

fn port(node: u32, name: &str) -> PortRef {
    PortRef::new(NodeId(node), name)
}

fn wire(from: PortRef, to: PortRef) -> Wire {
    Wire { from, to }
}

/// The name of the only output of a slider.
fn value() -> &'static str {
    registry().get(SLIDER).unwrap().outputs[0].name
}

/// (3 + 4) + 5: sliders 1, 2 and 6, adders 3 and 4.
fn sum() -> GraphDoc {
    let v = value();
    let mut g = GraphDoc::default();
    g.graph.nodes = vec![
        slider(1, 3.0),
        slider(2, 4.0),
        Node::new(NodeId(3), ADD),
        Node::new(NodeId(4), ADD),
        slider(6, 5.0),
    ];
    g.graph.wires = vec![
        wire(port(1, v), port(3, "a")),
        wire(port(2, v), port(3, "b")),
        wire(port(3, "result"), port(4, "a")),
        wire(port(6, v), port(4, "b")),
    ];
    g.layout.names.insert(NodeId(1), "Length".into());
    g
}

fn edit(g: &mut GraphDoc, change: ClusterEdit) -> Result<Option<u32>, String> {
    let doc = Document::new();
    ArtisanEdit::Cluster { change }.apply(&doc, FeatureId(1), g)
}

/// Sliders 2 and 6 and the adders as a cluster.
fn cluster(g: &mut GraphDoc) -> NodeId {
    let nodes = [2, 3, 4, 6].map(NodeId).to_vec();
    let name = "Sum".to_owned();
    NodeId(edit(g, ClusterEdit::Make { nodes, name }).unwrap().unwrap())
}

fn result(g: &GraphDoc, at: &PortRef) -> f64 {
    let ev = run_graph(&expanded(g.graph.clone()), true);
    let t = ev.output(at).expect("it ran");
    let v = t.values().next().expect("one value").as_number();
    v.unwrap()
}

fn own(g: &GraphDoc, id: NodeId) -> Arc<Definition> {
    Definition::of(g.graph.node(id).unwrap()).unwrap()
}

/// Shows the value of slider 2 as the setting "Width".
fn with_setting(g: &mut GraphDoc, id: NodeId) {
    let d = own(g, id);
    let settings = vec![Setting {
        name: "Width".into(),
        node: NodeId(2),
        of: Inner::Input("value".into()),
    }];
    let change = ClusterEdit::Outside {
        node: id,
        inputs: d.inputs.clone(),
        outputs: d.outputs.clone(),
        settings,
    };
    edit(g, change).unwrap();
}

#[test]
fn ports_have_the_names_and_types_of_what_they_stand_for() {
    let mut g = sum();
    let id = cluster(&mut g);
    let def = registry().of(g.graph.node(id).unwrap()).unwrap();
    // The slider wired to it has a name.
    assert_eq!(def.inputs[0].name, "Length");
    assert_eq!(def.outputs[0].name, "result");
    let adder = registry().get(ADD).unwrap();
    assert_eq!(def.inputs[0].ty, adder.inputs[0].ty);
    // An adder takes points too, so it says no type; a slider does.
    assert_eq!(def.outputs[0].ty, adder.outputs[0].ty);
    assert_eq!(result(&g, &PortRef::new(id, "result")), 12.0);
    drop(def);
    let (nodes, name) = (vec![NodeId(1)], "Slider".to_owned());
    let one = edit(&mut g, ClusterEdit::Make { nodes, name }).unwrap();
    let one = NodeId(one.unwrap());
    let def = registry().of(g.graph.node(one).unwrap()).unwrap();
    assert_eq!(def.outputs[0].ty, ValueType::Number);
}

#[test]
fn a_setting_outside_goes_before_the_value_inside() {
    let mut g = sum();
    let id = cluster(&mut g);
    with_setting(&mut g, id);
    let out = PortRef::new(id, "result");
    let node = g.graph.node(id).unwrap();
    let def = registry().of(node).unwrap();
    let width = def.options.iter().find(|o| o.name == "Width").unwrap();
    assert_eq!(width.default, Value::Number(4.0));
    drop(def);
    assert_eq!(result(&g, &out), 12.0);
    let reg = registry();
    g.graph
        .set_option(reg, id, "Width", Value::Number(10.0))
        .unwrap();
    assert_eq!(result(&g, &out), 18.0);
    let (inner, of) = set_from_outside(g.graph.node(id).unwrap(), "Width").unwrap();
    assert_eq!(of, Inner::Input("value".into()));
    assert_eq!(inner.constants["value"], [Value::Number(10.0)]);
    // The blocks come back with it.
    edit(&mut g, ClusterEdit::Open { node: id }).unwrap();
    let values: Vec<_> = g.graph.nodes.iter().filter(|n| n.ty == SLIDER).collect();
    let ten = [Value::Number(10.0)];
    assert!(values.iter().any(|n| n.constants["value"] == ten));
}

#[test]
fn wires_and_values_follow_a_new_name_and_a_port_taken_away_takes_its_wires() {
    let mut g = sum();
    let id = cluster(&mut g);
    with_setting(&mut g, id);
    let reg = registry();
    g.graph
        .set_option(reg, id, "Width", Value::Number(1.0))
        .unwrap();
    let d = own(&g, id);
    let mut change = |name: &str, keep: bool| {
        let mut inputs = d.inputs.clone();
        inputs[0].name = name.into();
        inputs.truncate(usize::from(keep));
        let mut settings = d.settings.clone();
        settings[0].name = "W".into();
        let outside = ClusterEdit::Outside {
            node: id,
            inputs,
            outputs: d.outputs.clone(),
            settings,
        };
        edit(&mut g, outside).map(|_| g.clone())
    };
    assert!(change("", true).is_err());
    let g2 = change("L", true).unwrap();
    assert!(g2.graph.wires.iter().any(|w| w.to == PortRef::new(id, "L")));
    let n = g2.graph.node(id).unwrap();
    assert_eq!(n.options.get("W"), Some(&Value::Number(1.0)));
    assert!(!n.options.contains_key("Width"));
    assert_eq!(result(&g2, &PortRef::new(id, "result")), 9.0);
    let g3 = change("L", false).unwrap();
    assert!(g3.graph.wires.iter().all(|w| w.to.node != id));
}

#[test]
fn blocks_are_changed_where_they_lie() {
    let mut g = sum();
    let id = cluster(&mut g);
    let inside_of = |change: ArtisanEdit| ClusterEdit::Inside {
        node: id,
        change: Box::new(change),
    };
    let set = ArtisanEdit::SetConstant {
        node: NodeId(6),
        port: "value".into(),
        // Within the range of a slider, which ends at 10.
        values: vec![Value::Number(9.0)],
    };
    edit(&mut g, inside_of(set)).unwrap();
    assert_eq!(result(&g, &PortRef::new(id, "result")), 16.0);
    let add = |ty: &str| ArtisanEdit::AddNode {
        ty: ty.to_owned(),
        at: None,
    };
    assert!(edit(&mut g, inside_of(add(ADD))).unwrap().is_some());
    let refused = edit(&mut g, inside_of(add(PARAMETER))).unwrap_err();
    assert!(refused.contains("stays outside"), "{refused}");
    // The block behind the output goes: so does the output, its wires stay.
    let gone = ArtisanEdit::RemoveNode { node: NodeId(4) };
    edit(&mut g, inside_of(gone)).unwrap();
    assert!(own(&g, id).outputs.is_empty());
    // Where the blocks are when the graph runs.
    let ids = places(&g.graph, &[id]).unwrap();
    let ran = expanded(g.graph.clone());
    assert_eq!(ran.node(ids[&NodeId(6)]).unwrap().ty, SLIDER);
    assert_eq!(inside(&g, &[id]).unwrap().graph.nodes.len(), 4);
}

#[test]
fn a_new_content_keeps_wires_and_settings_of_the_same_name() {
    let mut g = sum();
    let id = cluster(&mut g);
    with_setting(&mut g, id);
    let reg = registry();
    g.graph
        .set_option(reg, id, "Width", Value::Number(1.0))
        .unwrap();
    let mut d = (*own(&g, id)).clone();
    d.link = Some(Link {
        id: "x".into(),
        version: 1,
        stamp: d.stamp(),
    });
    assert!(!d.is_changed());
    for n in d.blocks.nodes.iter_mut().filter(|n| n.id == NodeId(6)) {
        n.constants.insert("value".into(), vec![Value::Number(8.0)]);
    }
    assert!(d.is_changed());
    let definition = Box::new(d);
    let change = ClusterEdit::Replace {
        node: id,
        definition,
    };
    edit(&mut g, change).unwrap();
    assert_eq!(result(&g, &PortRef::new(id, "result")), 12.0);
    edit(&mut g, ClusterEdit::Unlink { node: id }).unwrap();
    assert_eq!(own(&g, id).link, None);
}

#[test]
fn what_can_be_shown_outside_is_offered_by_name() {
    let mut g = sum();
    g.layout.names.insert(NodeId(2), "Width".into());
    let id = cluster(&mut g);
    let offered = own(&g, id).offered();
    let of = |list: &[Setting], node: u32| -> Vec<String> {
        let own = list.iter().filter(|s| s.node == NodeId(node));
        own.map(|s| s.name.clone()).collect()
    };
    // The value of a slider somebody named goes by that name.
    assert_eq!(of(&offered.settings, 2)[0], "Width");
    assert!(offered.settings.iter().all(|s| s.name != DEFINITION));
    // What is wired inside is not free, what is shown is not offered twice.
    let is_free = |p: &PortRef| offered.inputs.iter().any(|o| o.port == *p);
    assert!(!is_free(&port(3, "a")) && !is_free(&port(3, "b")) && !is_free(&port(4, "a")));
    assert!(offered.outputs.iter().all(|o| o.port != port(4, "result")));
    assert!(offered.outputs.iter().any(|o| o.port == port(3, "result")));
}

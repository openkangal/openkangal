// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

fn add(drawn: &mut GraphDoc, ty: &str) -> NodeId {
    let edit = ArtisanEdit::AddNode {
        ty: ty.into(),
        at: Some([0.0, 0.0]),
    };
    NodeId(apply(&edit, drawn).unwrap().unwrap())
}

fn wire(drawn: &mut GraphDoc, a: (NodeId, &str), b: (NodeId, &str)) -> Result<(), String> {
    let (from, to) = (PortRef::new(a.0, a.1), PortRef::new(b.0, b.1));
    apply(&ArtisanEdit::Connect { from, to }, drawn).map(|_| ())
}

#[test]
fn wires_go_round_and_a_copy_keeps_them() {
    let mut drawn = GraphDoc::default();
    let rest = add(&mut drawn, "time.difference@1");
    let lag = add(&mut drawn, "time.lag@1");
    wire(&mut drawn, (rest, "value"), (lag, "input")).unwrap();
    wire(&mut drawn, (lag, "value"), (rest, "b")).unwrap();
    let before = drawn.clone();
    let twice = wire(&mut drawn, (rest, "value"), (rest, "b"));
    assert!(twice.unwrap_err().contains("takes one number"));
    assert_eq!(drawn, before, "a refused edit changes nothing");

    let fragment = Fragment {
        nodes: drawn.graph.nodes.clone(),
        wires: drawn.graph.wires.clone(),
        ..Fragment::default()
    };
    let offset = [40.0, 40.0];
    let made = apply(&ArtisanEdit::Paste { fragment, offset }, &mut drawn);
    let first = NodeId(made.unwrap().unwrap());
    let g = &drawn.graph;
    assert_eq!((g.nodes.len(), g.wires.len()), (4, 4));
    assert!(g.wires.iter().any(|w| w.to == PortRef::new(first, "b")));
}

#[test]
fn a_block_says_what_it_lacks() {
    let mut drawn = GraphDoc::default();
    let look = add(&mut drawn, LOOK);
    let of = |g: &GraphDoc| {
        let node = g.graph.node(look).unwrap();
        state(palette::lacks(&g.graph, node), node)
    };
    let NodeState::Warning(why) = of(&drawn) else {
        panic!("it lacks its input");
    };
    assert!(why[0].contains("input"), "{why:?}");
    let one = add(&mut drawn, "time.constant@1");
    wire(&mut drawn, (one, "value"), (look, "input")).unwrap();
    assert_eq!(of(&drawn), NodeState::Ok);
    let publish = ArtisanEdit::Unpublish { name: "x".into() };
    assert!(apply(&publish, &mut drawn).is_err());
}

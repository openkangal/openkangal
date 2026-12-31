// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a graph buys (docs/design/market-items.md, 7): the items chosen, how
//! many, and what they weigh and cost, for the part and in a product.

use crate::artisan::ArtisanEdit;
use crate::command::FileRequest;
use crate::doc::FeatureId;
use crate::item::block::{CATALOGUE, COUNT};
use crate::item::edit::CatalogueEdit;
use crate::item::standard::STANDARD;
use crate::session_catalogue::Block;
use crate::workspace::Workspace;
use kangal_artisan::{NodeId, Value};

const TUBES: &str = "Name,Maker,Order number,Mass (g),Price (EUR)\n\
    T20,Firm,A-20,120,4.5\n\
    T30,Firm,A-30,260,\n";

fn set(ws: &mut Workspace, g: FeatureId, e: ArtisanEdit) {
    ws.artisan_edit(g, &e).unwrap();
}

/// A graph with the catalogue above, its first item chosen `count` times.
fn with_tubes(ws: &mut Workspace, count: f64) -> (FeatureId, NodeId) {
    assert!(ws.run("artisan_create"));
    let g = ws.graphs()[0].0;
    let node = NodeId(ws.place_block(g, CATALOGUE).unwrap());
    let block = Block {
        feature: Some(g),
        inside: Vec::new(),
        node,
    };
    ws.fill_catalogue(&block, TUBES, None).unwrap();
    choose(ws, g, node, "T20");
    let count = ArtisanEdit::SetConstant {
        node,
        port: COUNT.into(),
        values: vec![Value::Number(count)],
    };
    set(ws, g, count);
    (g, node)
}

fn choose(ws: &mut Workspace, g: FeatureId, node: NodeId, name: &str) {
    let e = ArtisanEdit::SetOption {
        node,
        name: "chosen".into(),
        value: Value::Text(name.into()),
    };
    set(ws, g, e);
}

fn listed(ws: &Workspace) -> Vec<String> {
    let rows = ws.list_rows("f_bom_rows");
    rows.iter().map(|r| ws.list_row_text(r)).collect()
}

#[test]
fn the_items_a_graph_uses_are_listed_with_what_they_cost() {
    let mut ws = Workspace::new();
    let (g, node) = with_tubes(&mut ws, 4.0);
    // What kind of thing it is, the name of the catalogue says.
    let name = "Tubes".to_owned();
    let change = CatalogueEdit::Name { name };
    set(&mut ws, g, ArtisanEdit::Catalogue { node, change });
    assert!(ws.run("part_bill"));
    ws.sync_products();
    assert_eq!(listed(&ws), ["4 x A-20, T20, Firm, 18.00 EUR"]);
    ws.press("f_bom_save");
    let Some(FileRequest::Export { bytes, .. }) = ws.cx.file_request.take() else {
        panic!("no file");
    };
    let text = String::from_utf8(bytes).unwrap();
    let row = "1,4,A-20,Bought,T20,Tubes,,Firm,0.120,0.480,4.50,18.00,EUR";
    assert!(text.contains(row), "{text}");
    ws.ok();
    // Another one in the graph is another one on the list; its price is
    // nowhere, so it is not known, not nothing.
    choose(&mut ws, g, node, "T30");
    assert!(ws.run("part_bill"));
    ws.sync_products();
    assert_eq!(listed(&ws), ["4 x A-30, T30, Firm, no price"]);
}

#[test]
fn a_count_of_zero_and_a_deactivated_graph_buy_nothing() {
    let mut ws = Workspace::new();
    let (g, node) = with_tubes(&mut ws, 0.0);
    assert!(ws.cx.doc.bought().is_empty());
    let two = ArtisanEdit::SetConstant {
        node,
        port: COUNT.into(),
        values: vec![Value::Number(2.0)],
    };
    set(&mut ws, g, two);
    assert_eq!(ws.cx.doc.bought().len(), 1);
    ws.cx.doc.set_deactivated(&[g], true);
    assert!(ws.cx.doc.bought().is_empty());
}

#[test]
fn a_standard_part_is_bought_by_its_designation() {
    let mut ws = Workspace::new();
    assert!(ws.run("artisan_create"));
    let g = ws.graphs()[0].0;
    ws.place_block(g, STANDARD).unwrap();
    let bought = ws.cx.doc.bought();
    assert_eq!(bought.len(), 1);
    assert!(!bought[0].name.is_empty() && bought[0].mass.unwrap() > 0.0);
    assert_eq!(bought[0].price.amount, None);
}

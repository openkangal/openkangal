// SPDX-License-Identifier: AGPL-3.0-or-later
//! Catalogues of several fields: read, changed, asked, and as blocks.

use super::block::CATALOGUE;
use super::choose::{choose, Chosen, Order};
use super::need::{Need, Question, Verdict};
use super::read::{changes, from_text, to_text};
use super::standard::{of_family, STANDARD};
use super::*;
use crate::artisan::{registry, ArtisanEdit};
use kangal_artisan::{
    CancelToken, Evaluation, Executor, GraphDoc, NodeId, NodeState, PortRef, Value,
};

/// Gears of one series; of the last one the sheet says no mass.
const GEARS: &str = "Name;Teeth;Bore (mm);Mass (g);Material;Order number;Price (EUR)
G20;20;8;31,5;steel;00120;6,20
G25;25;8;52;steel;00125;7
G30;30;10;78;brass;00130;11,5
G40;40;10;n/a;steel;00140;12
";

fn gears() -> Catalogue {
    from_text(GEARS).unwrap()
}

fn ask(c: &Catalogue, need: &str, given: &[Value], order: Order) -> Result<Chosen, String> {
    let need = Need::parse(need, c)?;
    let question = Question {
        need: &need,
        catalogue: c,
        given,
        angles: Angles::Radians,
    };
    choose(&question, order, None)
}

#[test]
fn a_table_is_read_with_units_roles_and_what_is_not_known() {
    let c = gears();
    let column = |name| &c.columns[c.column(name).unwrap()];
    assert_eq!(column("bore").unit, "mm");
    assert_eq!(column("mass").role, Some(Role::Mass));
    assert_eq!(column("material").kind, Kind::Text);
    assert_eq!(column("teeth").kind, Kind::Number);
    // An order number keeps its zeros.
    let order = c.column("order number").unwrap();
    assert_eq!(c.cell(0, order), Some(&Cell::Text("00120".into())));
    assert_eq!(c.number(0, c.column("mass").unwrap()), Some(31.5));
    assert_eq!(c.cell(3, c.column("mass").unwrap()), None);
    assert_eq!(c.item("g25"), Some(1));
    assert_eq!(c.item("00130"), Some(2));
    assert_eq!(from_text(&to_text(&c, '\t')).unwrap(), c);
}

#[test]
fn a_table_that_is_none_says_why() {
    let why = |t: &str| from_text(t).unwrap_err();
    assert!(why("").contains("no table"));
    assert!(why("Name,A\n").contains("no items"));
    assert!(why("Name,A\nx,1\nX,2\n").contains("called 'X'"));
    assert!(why("Name,A,a\nx,1,2\n").contains("two columns"));
    assert!(why("Name,A\nx,1,2\n").contains("line 2"));
    assert!(why("Name,A\nx,\"1\n").contains("quote"));
}

#[test]
fn a_need_takes_the_best_that_fits_and_its_neighbours() {
    let c = gears();
    let teeth = c.column("teeth").unwrap();
    let found = ask(&c, "teeth >= 22 and bore = 10", &[], Order::Least(teeth)).unwrap();
    assert_eq!((found.item, found.fits), (2, vec![2, 3]));
    assert_eq!((found.smaller, found.larger), (Some(1), Some(3)));
    let found = ask(&c, "material = \"steel\"", &[], Order::Most(teeth)).unwrap();
    assert_eq!(found.item, 3);
    // A unit of its own, and a name of two words.
    assert_eq!(ask(&c, "bore >= 1 cm", &[], Order::First).unwrap().item, 2);
    let named = ask(&c, "Order number = \"00125\"", &[], Order::First);
    assert_eq!(named.unwrap().item, 1);
}

#[test]
fn numbers_are_in_the_unit_of_the_column_and_names_are_inputs() {
    let c = gears();
    let need = "mass <= limit and mass >= 40";
    assert_eq!(Need::parse(need, &c).unwrap().inputs, ["limit"]);
    let found = ask(&c, need, &[Value::Number(60.0)], Order::First).unwrap();
    assert_eq!(found.item, 1);
    // Of G40 the mass is not known.
    assert!(
        found.warnings[0].starts_with("Items left out: 1."),
        "{:?}",
        found.warnings
    );
    let kg = ask(&c, "mass <= 0.06 kg and mass >= 40 g", &[], Order::First);
    assert_eq!(kg.unwrap().item, 1);
}

#[test]
fn what_is_not_known_neither_fits_nor_misses() {
    let c = gears();
    let judge = |need: &str, item| {
        let need = Need::parse(need, &c).unwrap();
        let question = Question {
            need: &need,
            catalogue: &c,
            given: &[],
            angles: Angles::Radians,
        };
        question.judge(item).unwrap()
    };
    assert_eq!(judge("mass <= 60", 3), Verdict::Unknown);
    assert_eq!(judge("not mass <= 60", 3), Verdict::Unknown);
    assert_eq!(judge("mass <= 60 or teeth = 40", 3), Verdict::Fits);
    assert!(matches!(
        judge("mass <= 60 and teeth < 40", 3),
        Verdict::Misses(_)
    ));
}

#[test]
fn without_a_fit_the_nearest_is_named_with_the_reason() {
    let c = gears();
    let why = ask(&c, "teeth >= 45 and bore = 10", &[], Order::First).unwrap_err();
    assert!(why.contains("G40 comes nearest"), "{why}");
    assert!(why.contains("Teeth is 40"), "{why}");
    let why = ask(&c, "teeth >= 40 and mass <= 60", &[], Order::First).unwrap_err();
    assert!(why.contains("not known"), "{why}");
}

/// A graph with one block `ty`; its settings in the order given.
fn graph_with(ty: &str, options: &[(&str, Value)]) -> (GraphDoc, NodeId) {
    let mut g = GraphDoc::default();
    let node = g.graph.add_node(registry(), ty).unwrap();
    for (name, value) in options {
        let set = g.graph.set_option(registry(), node, name, value.clone());
        set.unwrap();
    }
    (g, node)
}

fn change(g: &mut GraphDoc, node: NodeId, change: CatalogueEdit) -> Result<(), String> {
    let edit = change.apply_to(registry(), &mut g.graph, node);
    edit.map(|_| ())
}

fn run(g: &GraphDoc) -> Evaluation {
    Executor::default().run(registry(), &g.graph, &CancelToken::new())
}

fn value(e: &Evaluation, node: NodeId, port: &str) -> Option<Value> {
    e.output(&PortRef::new(node, port))?
        .values()
        .next()
        .cloned()
}

fn text(t: &str) -> Value {
    Value::Text(t.into())
}

fn filled() -> (GraphDoc, NodeId) {
    let (mut g, node) = graph_with(CATALOGUE, &[("chosen", text("G25"))]);
    let fill = CatalogueEdit::Fill {
        text: GEARS.into(),
        file: Some("gears.csv".into()),
    };
    change(&mut g, node, fill).unwrap();
    (g, node)
}

#[test]
fn another_item_keeps_the_wires() {
    let (mut g, node) = filled();
    let double = g.graph.add_node(registry(), "math.add@1").unwrap();
    for port in ["a", "b"] {
        let from = PortRef::new(node, "Bore");
        g.graph
            .connect(registry(), from, PortRef::new(double, port))
            .unwrap();
    }
    let sum = |g: &GraphDoc| value(&run(g), double, "result");
    assert_eq!(sum(&g), Some(Value::Number(16.0)));
    let set = g.graph.set_option(registry(), node, "chosen", text("G30"));
    set.unwrap();
    assert_eq!(sum(&g), Some(Value::Number(20.0)));
    // A renamed column takes its wires with it.
    let rename = CatalogueEdit::SetColumn {
        column: "Bore".into(),
        header: "Hole (mm)".into(),
        kind: Kind::Number,
        role: None,
    };
    change(&mut g, node, rename).unwrap();
    assert_eq!(sum(&g), Some(Value::Number(20.0)));
    // One that is gone is said, not passed over.
    let remove = CatalogueEdit::RemoveColumn {
        column: "Hole".into(),
    };
    change(&mut g, node, remove).unwrap();
    let e = run(&g);
    let Some(NodeState::Error(why)) = e.state(double) else {
        panic!("{:?}", e.state(double))
    };
    assert!(why.contains("no longer gives 'Hole'"), "{why}");
}

#[test]
fn what_a_need_names_is_an_input() {
    let (mut g, node) = filled();
    for (name, v) in [("chosen", text("")), ("need", text("Teeth >= wanted"))] {
        g.graph.set_option(registry(), node, name, v).unwrap();
    }
    let give = |g: &mut GraphDoc, v: f64| {
        let values = vec![Value::Number(v)];
        g.graph.set_constant(registry(), node, "wanted", values)
    };
    give(&mut g, 28.0).unwrap();
    assert_eq!(value(&run(&g), node, "item"), Some(text("G30")));
    give(&mut g, 99.0).unwrap();
    assert!(matches!(run(&g).state(node), Some(NodeState::Error(_))));
}

#[test]
fn a_missing_value_is_nothing_and_never_zero() {
    let (mut g, node) = filled();
    let set = g.graph.set_option(registry(), node, "chosen", text("G40"));
    set.unwrap();
    let e = run(&g);
    assert_eq!(value(&e, node, "Mass"), None);
    assert_eq!(value(&e, node, "Teeth"), Some(Value::Number(40.0)));
}

#[test]
fn a_file_read_again_says_what_changed() {
    let old = gears();
    let new = GEARS.replace("G40;40", "G45;45").replace("52", "53");
    let said = changes(&old, &from_text(&new).unwrap());
    assert_eq!(said, "changed values: 1, new items: 1, items gone: 1");
    assert_eq!(changes(&old, &old), "nothing changed");
}

#[test]
fn cells_are_typed_and_a_wrong_one_is_refused() {
    let (mut g, node) = filled();
    let set = |value: &str| CatalogueEdit::SetCell {
        item: "G40".into(),
        column: "Mass".into(),
        value: value.into(),
    };
    change(&mut g, node, set("131,5")).unwrap();
    let c = of_node(g.graph.node(node).unwrap()).unwrap();
    assert_eq!(c.number(3, c.column("Mass").unwrap()), Some(131.5));
    let before = g.clone();
    assert!(change(&mut g, node, set("much")).is_err());
    let again = CatalogueEdit::AddItem { name: "g40".into() };
    assert!(change(&mut g, node, again).is_err());
    assert_eq!(g, before);
}

/// A search tries what fits and nothing else, and wires carry degrees.
#[test]
fn a_design_graph_may_leave_the_item_to_its_search() {
    let mut r = kangal_artisan::Registry::standard();
    let (def, shape) = super::block::for_design();
    r.add_shaped(def, shape);
    let mut g = GraphDoc::default();
    let node = g.graph.add_node(&r, CATALOGUE).unwrap();
    let table = from_text("Name,Lead (deg)\nA,10\nB,20\nC,30\n").unwrap();
    let options = [
        ("catalogue", written(&table)),
        ("need", text("Lead >= least")),
        ("search", Value::Bool(true)),
    ];
    for (name, v) in options {
        g.graph.set_option(&r, node, name, v).unwrap();
    }
    let least = vec![Value::Number(15.0)];
    g.graph.set_constant(&r, node, "least", least).unwrap();
    let run = |g: &GraphDoc| Executor::default().run(&r, &g.graph, &CancelToken::new());
    let e = run(&g);
    let fits = e.output(&PortRef::new(node, "fits")).unwrap();
    assert_eq!(
        fits.values().cloned().collect::<Vec<_>>(),
        [text("B"), text("C")]
    );
    assert_eq!(value(&e, node, "Lead"), Some(Value::Number(20.0)));
    g.graph
        .set_constant(&r, node, "item", vec![text("A")])
        .unwrap();
    let e = run(&g);
    let Some(NodeState::Error(why)) = e.state(node) else {
        panic!("{:?}", e.state(node))
    };
    assert!(why.starts_with("A does not fit"), "{why}");
}

/// Some thousand items are read and asked at once.
#[test]
fn a_large_catalogue_is_no_trouble() {
    let mut table = String::from("Name,Size (mm),Load (N)\n");
    for i in 0..9_000 {
        table += &format!("P{i},{},{}\n", i % 97, 3 * i);
    }
    let c = from_text(&table).unwrap();
    let load = c.column("Load").unwrap();
    let found = ask(&c, "size = 40 and load >= 20000", &[], Order::Least(load)).unwrap();
    assert_eq!(c.number(found.item, load), Some(20_199.0));
}

#[test]
fn every_family_of_the_library_is_a_catalogue() {
    for (id, _) in standard::families() {
        let c = of_family(id).unwrap();
        c.check().unwrap();
        assert!(
            !c.items.is_empty()
                || kangal_standard::catalogue::family(id)
                    .unwrap()
                    .sizes()
                    .is_empty()
        );
        let mut names: Vec<_> = c.columns.iter().map(|c| c.name.to_lowercase()).collect();
        names.sort();
        let count = names.len();
        names.dedup();
        assert_eq!(names.len(), count, "{id}: two columns of one name");
    }
}

#[test]
fn a_standard_part_is_found_by_need_and_gives_its_solid() {
    let bearing = standard::families().find(|f| f.1.starts_with("Bearings"));
    let family = bearing.unwrap().0;
    let options = [
        ("family", text(family)),
        ("need", text("Seat diameter >= shaft")),
    ];
    let (mut g, node) = graph_with(STANDARD, &options);
    let shaft = vec![Value::Number(20.0)];
    let set = g.graph.set_constant(registry(), node, "shaft", shaft);
    set.unwrap();
    let e = run(&g);
    assert!(
        matches!(e.state(node), Some(NodeState::Ok)),
        "{:?}",
        e.state(node)
    );
    let seat = value(&e, node, "Seat diameter").and_then(|v| v.as_number());
    assert!(seat.unwrap() >= 20.0);
    assert!(value(&e, node, "body").unwrap().geometry().is_some());
    assert!(value(&e, node, "mass").unwrap().as_number().unwrap() > 0.0);
}

#[test]
fn an_edit_is_kept_as_it_is_written() {
    let edit = ArtisanEdit::Catalogue {
        node: NodeId(3),
        change: CatalogueEdit::AddItem { name: "G50".into() },
    };
    let text = serde_json::to_string(&edit).unwrap();
    assert_eq!(serde_json::from_str::<ArtisanEdit>(&text).unwrap(), edit);
}

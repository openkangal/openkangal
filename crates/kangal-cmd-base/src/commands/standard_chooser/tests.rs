// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows about a standard part by themselves; with a document they are
//! tested in kangal-commands.

use super::*;

fn chooser() -> StandardChooser {
    let start = Choice::new("hexagon_screw", "M10").long(40.0).class("10.9");
    StandardChooser::new(&start, NumberFormat::metric(3))
}

/// Chooses the option of row `key` that reads `name`.
fn choose(c: &mut StandardChooser, key: &str, name: &str) {
    let row = c.rows().into_iter().find(|f| f.key == key).unwrap();
    let FieldValue::Choice { options, .. } = row.value else {
        panic!("{key}: {:?}", row.value);
    };
    let at = options.iter().position(|o| *o == name).unwrap();
    assert!(c.set(key, &choice_of(options, at)), "{key}");
}

fn take(c: &mut StandardChooser, family: &str) {
    let at = c
        .listed
        .iter()
        .position(|l| matches!(l, Row::Standard(c) if c.family == family));
    let at = at.unwrap();
    let value = FieldValue::List {
        rows: 0,
        selected: Some(at),
    };
    assert!(c.set(LIST, &value));
}

#[test]
fn another_part_keeps_size_length_and_class() {
    let mut c = chooser();
    take(&mut c, "socket_head_screw");
    let socket = Choice::new("socket_head_screw", "M10")
        .long(40.0)
        .class("10.9");
    assert_eq!(c.choice(), &socket);
    // A nut has no length; the size stays, and the screw comes back whole
    // but for what the nut could not keep.
    choose(&mut c, GROUP, "std_nuts");
    take(&mut c, "hexagon_nut");
    assert_eq!(c.choice().size, "M10");
    assert_eq!(c.choice().length, None);
}

#[test]
fn a_search_sets_what_it_names() {
    let mut c = chooser();
    c.search("6204");
    assert_eq!(c.choice().family, "deep_groove_bearing");
    assert_eq!(c.choice().size, "6204");
    c.search("m8x30 socket");
    let choice = c.choice();
    assert_eq!((choice.size.as_str(), choice.length), ("M8", Some(30.0)));
    // Nothing found: the part stays, the list says so by being empty.
    c.search("no such part");
    assert!(c.list(LIST).unwrap().is_empty());
    assert_eq!(c.choice().size, "M8");
    c.search("");
    assert_eq!(c.list(LIST).unwrap().len(), library::catalogue::all().len());
}

#[test]
fn a_hole_gives_the_size_and_the_length_stays_if_it_can() {
    let mut c = chooser();
    assert!(c.fit(9.0));
    assert_eq!(c.choice().size, "M8");
    assert_eq!(c.choice().length, Some(40.0));
    assert!(!c.fit(500.0));
    assert_eq!(c.choice().size, "M8");
    // A bearing for another shaft stays in its series.
    c.search("6202");
    assert!(c.fit(10.0));
    assert_eq!(c.choice().size, "6200");
}

#[test]
fn a_length_out_of_range_is_kept_and_refused() {
    let mut c = chooser();
    assert!(c.set(LENGTH, &FieldValue::Length(5000.0)));
    assert!(matches!(c.refusal(), Some(Refusal::Length { .. })));
    choose(&mut c, STOCK, "45 mm");
    assert_eq!(c.refusal(), None);
    assert_eq!(c.choice().length, Some(45.0));
}

/// A spring is given by its wire and coils, all written out.
#[test]
fn free_values_have_rows() {
    let mut c = chooser();
    c.search("compression spring");
    assert_eq!(c.choice().values.len(), 3);
    assert!(c.set("f_std_wire", &FieldValue::Length(3.0)));
    assert_eq!(c.choice().values["wire"], 3.0);
    assert!(c.rows().iter().any(|f| f.key == "f_std_coils"));
}

/// The usual values follow the size, one the user gave stays; the table says
/// that there is no standard.
#[test]
fn a_part_without_a_standard_has_its_values_to_change() {
    let mut c = chooser();
    c.search("heat-set M3");
    assert_eq!(c.choice().values["hole"], 4.0);
    assert!(c
        .listed
        .iter()
        .any(|r| r.entry() == ListRow::plain("Heat-set threaded insert, usual sizes - M3")));
    assert!(c.set("f_std_outer", &FieldValue::Length(4.4)));
    choose(&mut c, SIZE, "M2.5");
    assert_eq!(c.choice().values["hole"], 3.7);
    assert_eq!(c.choice().values["outer"], 4.4);
    let data = c.list(DATA).unwrap();
    println!("{data:?}");
    assert!(format!("{data:?}").contains("usual sizes: set those of your part"));
}

/// An own part file: the rows need no solid.
fn own(name: &str, description: &str) -> Arc<OwnPart> {
    let mut doc = crate::doc::Document::new();
    doc.state.name = name.into();
    doc.state.properties.description = Some(description.into());
    let at = format!("/lib/{name}.kpart");
    Arc::new(OwnPart::read("/lib", &at, &doc.to_json()).unwrap())
}

#[test]
fn own_parts_are_rows_beside_the_library() {
    let mut c = chooser();
    let groups = |c: &StandardChooser| match c.group_row() {
        FieldValue::Choice { options, .. } => options.len(),
        other => panic!("{other:?}"),
    };
    assert_eq!(groups(&c), Group::ALL.len() + 1);
    let parts = OwnParts::new(vec![own("SP-12", "Spacer M10"), own("PL-3", "Name plate")]);
    c.offer(&parts);
    assert_eq!(groups(&c), Group::ALL.len() + 2);

    // A search finds both kinds; the screw shown stays chosen.
    c.search("m10");
    assert!(c.listed.len() > 1);
    assert!(c.own().is_none());
    c.search("spacer m10");
    assert_eq!(c.listed.len(), 1);
    assert_eq!(c.own().unwrap().name, "SP-12");
    let text = c.text(DESIGNATION, Lang::En).unwrap();
    assert_eq!(text, "SP-12");
    let keys: Vec<&str> = c.rows().iter().map(|f| f.key).collect();
    assert_eq!(keys, [SEARCH, GROUP, LIST, DESIGNATION]);

    // Its group lists them all and asks for the folder.
    choose(&mut c, GROUP, "std_own");
    assert_eq!(c.list(LIST).unwrap().len(), 2);
    assert!(c.rows().iter().any(|f| f.key == FOLDER));
    // A screw again: what was set before is there.
    choose(&mut c, GROUP, "std_screws");
    take(&mut c, "hexagon_screw");
    assert!(c.own().is_none());
    assert_eq!(c.choice().length, Some(40.0));
}

#[test]
fn a_file_that_is_gone_is_chosen_no_more() {
    let mut c = chooser();
    c.offer(&OwnParts::new(vec![own("A", "")]));
    c.search("a.kpart");
    assert!(c.own().is_some());
    c.offer(&OwnParts::default());
    assert!(c.own().is_none());
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a layup, without a surface.

use super::Layup;

fn angles(l: &Layup) -> Vec<f64> {
    l.plies.iter().map(|p| p.angle).collect()
}

#[test]
fn a_written_laminate_replaces_the_plies() {
    let mut l = Layup::default();
    l.add(1, 10.0);
    l.write("[45/0]s", 0).unwrap();
    assert_eq!(angles(&l), [45.0, 0.0, 0.0, 45.0]);
    assert!(l.write("[45/", 0).is_err());
    assert_eq!(l.plies.len(), 4, "a refused text changes nothing");
}

#[test]
fn names_stay_different() {
    let mut l = Layup::default();
    l.write("[0/90]", 0).unwrap();
    l.plies.remove(0);
    l.add(0, 45.0);
    l.mirror();
    assert_eq!(angles(&l), [90.0, 45.0, 45.0, 90.0]);
    let mut names: Vec<&str> = l.plies.iter().map(|p| p.name.as_str()).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), 4);
}

fn zoned() -> Layup {
    let mut l = Layup::default();
    for (n, laminate) in ["[45/0/90]s", "[45/0]s"].iter().enumerate() {
        l.zones.push(super::ZoneRow {
            name: format!("Zone.{}", n + 1),
            laminate: (*laminate).into(),
            ..Default::default()
        });
    }
    l.fill_table().unwrap();
    l
}

#[test]
fn a_table_and_the_laminates_of_its_zones_are_one() {
    let mut l = zoned();
    assert_eq!(l.table.len(), 6);
    assert_eq!(l.laminate_of(1).written(0), "[45/0]s");
    let text = l.table_text();
    let before = l.table.clone();
    l.table.clear();
    l.read_table(&text).unwrap();
    assert_eq!(l.table, before);
    assert!(l
        .read_table("ply;material;angle;Zone.1\nA;nothing;0;1")
        .is_err());
    assert_eq!(l.table, before, "a refused table changes nothing");
    l.table[2].angle = 60.0;
    l.table_into_zones();
    assert_eq!(l.zones[0].laminate, "[45/0/60/90/0/45]");
    assert!(l.table.is_empty());
}

#[test]
fn table_and_borders_follow_their_zones() {
    let mut l = zoned();
    let own = super::BorderRow {
        single: true,
        ..l.border(1, 0)
    };
    l.set_border(own.clone());
    assert_eq!(l.border(0, 1), own);
    l.swap_zones(0, 1);
    assert_eq!(l.laminate_of(0).written(0), "[45/0]s");
    assert_eq!(l.border(0, 1), own);
    l.remove_zone(0);
    assert_eq!(l.laminate_of(0).written(0), "[45/0/90]s");
    assert!(l.borders.is_empty());
    // The common rule needs no row.
    l.set_border(super::BorderRow::of([0, 1], l.slope));
    assert!(l.borders.is_empty());
}

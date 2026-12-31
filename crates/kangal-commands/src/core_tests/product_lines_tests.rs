// SPDX-License-Identifier: AGPL-3.0-or-later
//! The lines of a product's tree (docs/design/product-tree.md), on rows
//! made by hand: names, folds, groups, what a closed line keeps, the filter.

use crate::i18n::Lang;
use crate::interface::Interface;
use crate::product_lines::{arrange, keys, Ask, Line, Look, NameStyle, Names, What};
use crate::workspace::assembly::{ProductRow, RowKind};
use std::collections::BTreeSet;

const LONG: &str = "Socket head cap screw ISO 4762 - M3 x 10 - 8.8";

fn row(depth: usize, kind: RowKind, text: &str) -> ProductRow {
    ProductRow {
        depth,
        kind,
        text: text.to_owned(),
        component: None,
        document: None,
        problem: None,
        fixed: false,
        active: false,
        hidden: false,
        flexible: false,
        path: Vec::new(),
        datum: None,
        names: None,
    }
}

fn part(c: u64, part_number: &str, instance: &str) -> ProductRow {
    ProductRow {
        component: Some(c),
        names: Some(Names {
            part_number: part_number.to_owned(),
            instance: instance.to_owned(),
            ..Names::default()
        }),
        ..row(1, RowKind::Part, &format!("{part_number} ({instance})"))
    }
}

fn screw(c: u64, instance: &str) -> ProductRow {
    let mut r = part(c, LONG, instance);
    let names = r.names.as_mut().unwrap();
    (names.standard, names.short) = (true, Some("M3x10 ISO 4762".to_owned()));
    r
}

fn look() -> Look {
    Interface::default().product_look()
}

/// The lines with these keys remembered and these components selected.
fn drawn(
    rows: &[ProductRow],
    look: Look,
    keys: &BTreeSet<u64>,
    picked: &[u64],
    typed: &str,
) -> Vec<Line> {
    let ask = Ask {
        look,
        lang: Lang::En,
        remembered: &|k| keys.contains(&k),
        chosen: &|r| r.component.is_some_and(|c| picked.contains(&c)),
        typed,
    };
    arrange(rows, &ask)
}

fn plain(rows: &[ProductRow], picked: &[u64], typed: &str) -> Vec<Line> {
    drawn(rows, look(), &BTreeSet::new(), picked, typed)
}

fn texts(lines: &[Line]) -> Vec<(usize, &str)> {
    lines.iter().map(|l| (l.depth, l.text.as_str())).collect()
}

/// A plate, `n` screws, a lid.
fn bolted(n: u64) -> Vec<ProductRow> {
    let mut rows = vec![
        row(0, RowKind::Product, "Gearbox"),
        part(1, "Plate", "Plate.1"),
    ];
    rows.extend((0..n).map(|i| screw(10 + i, &format!("M3x10 ISO 4762.{}", i + 1))));
    rows.push(part(90, "Lid", "Lid.1"));
    rows
}

#[test]
fn a_name_is_said_once() {
    let shown = |r: ProductRow, style| r.names.unwrap().shown(style);
    use NameStyle::{Both, Instance, PartNumber};
    let bolt = || part(1, "Bolt", "Bolt.2");
    assert_eq!(shown(bolt(), Both), "Bolt .2");
    assert_eq!(shown(bolt(), PartNumber), "Bolt");
    assert_eq!(shown(bolt(), Instance), "Bolt .2");
    let named = || part(1, "Bolt", "Left hinge");
    assert_eq!(shown(named(), Both), "Bolt (Left hinge)");
    assert_eq!(shown(named(), PartNumber), "Bolt");
    assert_eq!(shown(named(), Instance), "Left hinge");
    // Not a number of Bolt.
    assert_eq!(shown(part(1, "Bolt", "Bolt2.1"), Both), "Bolt (Bolt2.1)");
    assert_eq!(shown(part(1, "Bolt", "Bolt"), Both), "Bolt");
    // A standard part, named as new files do and as old ones do.
    for instance in ["M3x10 ISO 4762.7", &format!("{LONG}.7")] {
        assert_eq!(shown(screw(1, instance), Both), "M3x10 ISO 4762 .7");
        assert_eq!(shown(screw(1, instance), PartNumber), "M3x10 ISO 4762");
    }
}

#[test]
fn equal_neighbours_are_one_line_until_it_is_opened() {
    let mut rows = bolted(0);
    rows.extend((0..5).map(|i| part(20 + i, "Rib", &format!("Rib.{}", i + 1))));
    let lines = plain(&rows, &[], "");
    let folded = [
        (0, "Gearbox"),
        (1, "Plate .1"),
        (1, "Lid .1"),
        (1, "5 x Rib"),
    ];
    assert_eq!(texts(&lines), folded);
    let fold = &lines[3];
    assert_eq!(
        (fold.what, fold.rows.as_slice()),
        (What::Fold, &[3, 4, 5, 6, 7][..])
    );

    let keys = BTreeSet::from([fold.branch.unwrap().key]);
    let open = drawn(&rows, look(), &keys, &[], "");
    assert_eq!(open.len(), 4 + 5);
    assert_eq!(texts(&open)[4], (2, "Rib .1"));

    // One less than asked for, and switched off.
    let more = Look {
        fold_from: Some(6),
        ..look()
    };
    let off = Look {
        fold_from: None,
        ..look()
    };
    for look in [more, off] {
        assert_eq!(drawn(&rows, look, &BTreeSet::new(), &[], "").len(), 3 + 5);
    }
}

#[test]
fn a_closed_line_loses_nothing() {
    let mut rows = bolted(0);
    rows.extend((0..5).map(|i| part(20 + i, "Rib", &format!("Rib.{}", i + 1))));
    rows[4].hidden = true;
    rows[5].problem = Some("not found".into());
    // The one selected in the view is shown below the line.
    let lines = plain(&rows, &[23], "");
    assert_eq!(texts(&lines)[3..], [(1, "5 x Rib"), (2, "Rib .4")]);
    let inside = lines[3].inside;
    assert_eq!((inside.hidden, inside.failed, inside.chosen), (1, 1, 1));
    // All of them selected: the line says it.
    let lines = plain(&rows, &[20, 21, 22, 23, 24], "");
    assert_eq!(lines.len(), 4);
    assert_eq!(lines[3].inside.chosen, 5);
    // The product being edited.
    rows[7].active = true;
    let lines = plain(&rows, &[], "");
    assert_eq!(texts(&lines)[4], (2, "Rib .5"));
    assert!(lines[3].inside.active);
}

#[test]
fn standard_parts_stand_together() {
    let mut rows = bolted(3);
    // A set with each screw: the washers between them are no neighbours.
    for i in 0..3 {
        let mut washer = part(40 + i, "Washer", &format!("Washer.{}", i + 1));
        washer.names.as_mut().unwrap().standard = true;
        rows.insert(3 + 2 * i as usize, washer);
    }
    let group = (1, "Standard parts (6)");
    let lines = plain(&rows, &[], "");
    let expected = [(0, "Gearbox"), (1, "Plate .1"), (1, "Lid .1"), group];
    assert_eq!(texts(&lines), expected);
    let keys = BTreeSet::from([lines[3].branch.unwrap().key]);
    let three = Look {
        fold_from: Some(3),
        ..look()
    };
    let lines = drawn(&rows, three, &keys, &[], "");
    assert_eq!(
        texts(&lines)[4..],
        [(2, "3 x M3x10 ISO 4762"), (2, "3 x Washer")]
    );
    // Off: as they are in the product.
    let off = Look {
        group_from: None,
        ..look()
    };
    assert_eq!(
        drawn(&rows, off, &BTreeSet::new(), &[], "").len(),
        rows.len()
    );
    // Nothing but standard parts needs no group.
    let only: Vec<_> = rows
        .into_iter()
        .filter(|r| r.component != Some(1))
        .collect();
    let only: Vec<_> = only
        .into_iter()
        .filter(|r| r.component != Some(90))
        .collect();
    assert!(plain(&only, &[], "")
        .iter()
        .all(|l| l.what != What::Standard));
}

fn constraint(id: u64, state: &'static str) -> ProductRow {
    let kind = RowKind::Constraint {
        id,
        command: "asm_contact",
        state,
    };
    row(2, kind, &format!("Contact.{id} (Plate.1, Lid.1)"))
}

#[test]
fn constraints_are_a_branch_that_can_be_left_out() {
    let mut rows = bolted(0);
    rows.push(row(1, RowKind::Constraints, "Constraints"));
    rows.extend((1..=3).map(|id| constraint(id, "satisfied")));
    assert_eq!(
        plain(&rows, &[], "").len(),
        rows.len(),
        "a short list is open"
    );
    let left_out = Look {
        constraints: false,
        ..look()
    };
    let without = |rows: &[ProductRow]| drawn(rows, left_out, &BTreeSet::new(), &[], "").len();
    assert_eq!(without(&rows), 3);
    // One that does not hold is always told.
    rows.push(constraint(4, "not_satisfied"));
    assert_eq!(without(&rows), rows.len());
    // A long list starts closed, with a mark.
    rows.extend((5..=30).map(|id| constraint(id, "satisfied")));
    let lines = plain(&rows, &[], "");
    let last = lines.last().unwrap();
    assert_eq!(
        (last.text.as_str(), last.inside.waiting),
        ("Constraints (30)", 1)
    );
    let key = last.branch.unwrap().key;
    let open = drawn(&rows, look(), &BTreeSet::from([key]), &[], "");
    assert_eq!(open.len(), rows.len());
}

#[test]
fn typing_leaves_what_has_the_words_and_its_branch() {
    let mut rows = bolted(3);
    rows.insert(2, row(2, RowKind::Component, "Hinge (Hinge.1)"));
    rows[2].component = Some(5);
    rows[2].names = part(5, "Hinge", "Hinge.1").names;
    assert_eq!(
        texts(&plain(&rows, &[], "hinge")).last(),
        Some(&(2, "Hinge .1"))
    );
    // Written together or apart, the short name or the designation.
    for typed in ["m3x10", "M3 x 10", "4762 screw"] {
        assert_eq!(plain(&rows, &[], typed).len(), 1 + 3, "{typed}");
    }
    assert!(plain(&rows, &[], "teapot").is_empty());
    let all = plain(&rows, &[], "  ");
    assert_eq!(all, plain(&rows, &[], ""));
}

#[test]
fn branches_are_told_apart_and_remembered() {
    let mut inner = part(1, "Rib", "Rib.1");
    inner.path = vec![7];
    let mut other = inner.clone();
    other.path = vec![8];
    let key = |r: &ProductRow| keys::of_row(r).unwrap();
    // The key the settings keep.
    assert_eq!(key(&part(1, "Rib", "Rib.1")), 1 | 1 << 62);
    assert_ne!(key(&inner), key(&other));
    assert_ne!(key(&inner), key(&part(1, "Rib", "Rib.1")));
    assert_ne!(keys::closed(key(&inner)), key(&inner));

    // Closed by hand: a list that starts open.
    let mut rows = bolted(0);
    rows.push(row(1, RowKind::Constraints, "Constraints"));
    rows.push(constraint(1, "satisfied"));
    let branch = plain(&rows, &[], "")[3].branch.unwrap();
    assert!(branch.open && branch.starts_open);
    let shut = BTreeSet::from([keys::closed(branch.key)]);
    assert_eq!(drawn(&rows, look(), &shut, &[], "").len(), 4);
}

/// A thousand components with a tree each: what is asked every frame.
#[test]
fn a_thousand_components_are_arranged_quickly() {
    let mut rows = vec![row(0, RowKind::Product, "Hall")];
    for i in 0..1000 {
        rows.push(match i % 3 {
            0 => part(i + 1, "Rib", &format!("Rib.{i}")),
            _ => screw(i + 1, &format!("M3x10 ISO 4762.{i}")),
        });
        rows.extend((0..5).map(|_| row(2, RowKind::Component, "x")));
    }
    let start = std::time::Instant::now();
    for _ in 0..10 {
        // The hall, its ribs, the standard parts and the one selected.
        assert_eq!(plain(&rows, &[500], "").len(), 4);
    }
    let one = start.elapsed() / 10;
    println!("{one:?} for {} rows", rows.len());
    // Far above what it takes, unoptimized too.
    assert!(one.as_millis() < 100, "{one:?}");
}

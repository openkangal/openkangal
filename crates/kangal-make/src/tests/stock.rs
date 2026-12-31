// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bars out of stock lengths (docs/design/frame.md): plans that can be counted by
//! hand, and one from the literature.

use crate::stock::{plan, Ask, Plan, Want};

fn ask(stocks: &[f64], saw: f64) -> Ask {
    Ask {
        stocks: stocks.to_vec(),
        saw,
        trim: 0.0,
    }
}

fn one_each(lengths: &[f64]) -> Vec<Want> {
    let one = |l: &f64| Want {
        length: *l,
        count: 1,
    };
    lengths.iter().map(one).collect()
}

/// Every piece comes out as often as it is wanted, and no stock is too full.
fn check(ask: &Ask, wanted: &[Want], p: &Plan) {
    for (i, w) in wanted.iter().enumerate() {
        let got: usize = p.fillings.iter().map(|f| f.times * f.pieces[i]).sum();
        assert_eq!(got, w.count, "piece {i}");
    }
    for f in &p.fillings {
        let each = f.pieces.iter().zip(wanted);
        let used: f64 = each.map(|(n, w)| *n as f64 * (w.length + ask.saw)).sum();
        assert!(used - ask.saw + ask.trim <= f.stock + 1e-6, "{f:?}");
    }
    assert!(p.bought >= p.bound - 1e-6);
}

#[test]
fn a_saw_cut_goes_between_two_pieces_and_not_after_the_last() {
    let a = ask(&[6000.0], 3.0);
    let wanted = one_each(&[2990.0, 2990.0, 2000.0, 1990.0, 1990.0]);
    let p = plan(&a, &wanted).unwrap();
    check(&a, &wanted, &p);
    assert_eq!(p.stocks(), 2);
    assert!(p.is_best());
    let mut rests: Vec<f64> = p.fillings.iter().map(|f| f.rest).collect();
    rests.sort_by(f64::total_cmp);
    // 5986 and 5983 of 6000 are used.
    assert!((rests[0] - 14.0).abs() < 1e-6, "{rests:?}");
    assert!((rests[1] - 17.0).abs() < 1e-6, "{rests:?}");
    let halves = one_each(&[3000.0, 3000.0]);
    assert_eq!(plan(&a, &halves).unwrap().stocks(), 2);
    assert_eq!(plan(&ask(&[6000.0], 0.0), &halves).unwrap().stocks(), 1);
}

#[test]
fn the_search_beats_the_longest_first() {
    let a = ask(&[6000.0], 0.0);
    let wanted = one_each(&[3000.0, 2200.0, 1900.0, 1900.0, 1600.0, 1400.0]);
    let p = plan(&a, &wanted).unwrap();
    check(&a, &wanted, &p);
    assert_eq!((p.stocks(), p.is_best()), (2, true));
}

#[test]
fn the_shorter_stock_is_taken_where_it_will_do() {
    let a = ask(&[6000.0, 3000.0], 0.0);
    let wanted = one_each(&[2900.0]);
    let p = plan(&a, &wanted).unwrap();
    assert!((p.bought - 3000.0).abs() < 1e-9);
    // Longer than all of them.
    let p = plan(&a, &one_each(&[7000.0, 1000.0])).unwrap();
    assert_eq!(p.too_long, [0]);
    assert_eq!(p.stocks(), 1);
    assert!(plan(&ask(&[], 0.0), &wanted).is_none());
    assert!(plan(&a, &one_each(&[f64::NAN])).is_none());
}

/// Rolls of 5600 mm, thirteen widths: 73 rolls are the least (a published example
/// of a paper mill).
#[test]
fn thirteen_widths_of_paper_need_73_rolls() {
    let widths = [
        (1380.0, 22),
        (1520.0, 25),
        (1560.0, 12),
        (1710.0, 14),
        (1820.0, 18),
        (1880.0, 18),
        (1930.0, 20),
        (2000.0, 10),
        (2050.0, 12),
        (2100.0, 14),
        (2140.0, 16),
        (2150.0, 18),
        (2200.0, 20),
    ];
    let wanted = widths.map(|(length, count)| Want { length, count });
    let all: f64 = wanted.iter().map(|w| w.length * w.count as f64).sum();
    assert_eq!(all, 407_160.0);
    let a = ask(&[5600.0], 0.0);
    let p = plan(&a, &wanted).unwrap();
    check(&a, &wanted, &p);
    println!("{} rolls, bound {}", p.stocks(), p.bound / 5600.0);
    assert!((p.bound / 5600.0 - 73.0).abs() < 1e-6);
    assert!(p.stocks() <= 74);
}

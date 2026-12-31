// SPDX-License-Identifier: AGPL-3.0-or-later
//! Filters against tables of books, and circuits against their formulas.

use super::*;
use crate::scatter::decibel;

fn near(found: &[f64], wanted: &[f64], off: f64) {
    assert_eq!(found.len(), wanted.len());
    for (f, w) in found.iter().zip(wanted) {
        assert!((f - w).abs() < off, "{found:?} {wanted:?}");
    }
}

/// Pozar, tables 8.3 and 8.4.
#[test]
fn prototypes_are_those_of_the_tables() {
    let flat = prototype(Response::Flat, 4).unwrap();
    near(&flat, &[0.7654, 1.8478, 1.8478, 0.7654, 1.0], 1e-4);
    let half = prototype(Response::Ripple(0.5), 3).unwrap();
    near(&half, &[1.5963, 1.0967, 1.5963, 1.0], 1e-4);
    let half = prototype(Response::Ripple(0.5), 4).unwrap();
    near(&half, &[1.6703, 1.1926, 2.3661, 0.8419, 1.9841], 1e-4);
    let three = prototype(Response::Ripple(3.0), 2).unwrap();
    near(&three, &[3.1013, 0.5339, 5.8095], 1e-3);
    assert_eq!(prototype(Response::Ripple(0.0), 3), None);
}

/// The circuit does what the formula says: for all kinds, orders and both
/// ways to start.
#[test]
fn a_circuit_does_what_its_response_says() {
    let passes = [
        Pass::Below(1e9),
        Pass::Above(1e9),
        Pass::Between(0.9e9, 1.2e9),
        Pass::Outside(0.9e9, 1.2e9),
    ];
    for response in [Response::Flat, Response::Ripple(0.5)] {
        for (pass, order) in passes.iter().flat_map(|p| [(p, 3), (p, 4)]) {
            for starts_across in [true, false] {
                let filter = Filter {
                    response,
                    order,
                    pass: *pass,
                    resistance: 50.0,
                    starts_across,
                };
                let c = filter.circuit().unwrap();
                assert_eq!(c.branches.len(), order);
                for f in [0.5e9, 0.93e9, 1.02e9, 1.31e9, 2.4e9] {
                    let s = c.at(f, &Quality::default());
                    let found = -decibel(s.at(1, 0));
                    let wanted = filter.held_back(f);
                    assert!(
                        (found - wanted).abs() < 1e-6 * (1.0 + wanted),
                        "{filter:?} {f}: {found} {wanted}"
                    );
                    // Nothing is lost: what does not go through comes back.
                    let sum = s.at(0, 0).norm_sqr() + s.at(1, 0).norm_sqr();
                    assert!((sum - 1.0).abs() < 1e-10);
                }
            }
        }
    }
}

/// Pozar, example 8.4: a third-order band-pass filter with 0.5 dB, 1 GHz,
/// 10 %, 50 ohm: 127 nH and 0.199 pF, 0.726 nH and 34.91 pF.
#[test]
fn the_band_pass_of_the_book() {
    let (width, middle): (f64, f64) = (0.1, 1e9);
    // Edges with this middle and this width.
    let low = middle * ((1.0 + 0.25 * width * width).sqrt() - 0.5 * width);
    let filter = Filter {
        response: Response::Ripple(0.5),
        order: 3,
        pass: Pass::Between(low, low + width * middle),
        resistance: 50.0,
        starts_across: false,
    };
    let c = filter.circuit().unwrap();
    let Element::InSeries(l, first) = c.branches[0].element else {
        panic!("{c:?}");
    };
    near(&[1e9 * l, 1e12 * first], &[127.0, 0.199], 0.1);
    let Element::SideBySide(l, second) = c.branches[1].element else {
        panic!("{c:?}");
    };
    near(&[1e9 * l, 1e12 * second], &[0.726, 34.91], 0.01);
    assert!((c.load - 50.0).abs() < 1e-9);
}

/// In the very middle a trap lets nothing through and has no wrong number.
#[test]
fn a_trap_in_tune_is_a_number() {
    let filter = Filter {
        response: Response::Flat,
        order: 3,
        pass: Pass::Outside(1e9, 4e9),
        resistance: 50.0,
        starts_across: false,
    };
    let s = filter.circuit().unwrap().at(2e9, &Quality::default());
    assert!(s.at(1, 0).norm() < 1e-6 && (s.at(0, 0).norm() - 1.0).abs() < 1e-9);
}

#[test]
fn the_order_follows_from_what_is_to_be_held_back() {
    // Pozar, example 8.3: 15 dB at 1.5 times the edge takes five elements.
    assert_eq!(order_for(Response::Flat, 1.5, 15.0), Some(5));
    assert_eq!(order_for(Response::Ripple(3.0), 1.5, 15.0), Some(3));
    assert_eq!(order_for(Response::Flat, 1.001, 60.0), None);
}

#[test]
fn poor_parts_let_less_through() {
    let filter = Filter {
        response: Response::Flat,
        order: 3,
        pass: Pass::Between(0.95e9, 1.05e9),
        resistance: 50.0,
        starts_across: true,
    };
    let c = filter.circuit().unwrap();
    let q = Quality {
        coils: Some(200.0),
        capacitors: Some(1000.0),
    };
    let lost = -decibel(c.at((0.95e9f64 * 1.05e9).sqrt(), &q).at(1, 0));
    // 4.34 / (width · Q) times the sum of the elements, 4: with Q = 167.
    let wanted = 4.343 * 4.0 / (0.1 * 1000.0 / 6.0);
    assert!((lost / wanted - 1.0).abs() < 0.1, "{lost} {wanted}");
}

/// Also of those with traps, for which the ladder is found from its answer,
/// and with a band, where each trap becomes two.
#[test]
fn circuits_with_traps_do_what_their_response_says() {
    let passes = [
        Pass::Below(1e9),
        Pass::Above(1e9),
        Pass::Between(0.9e9, 1.2e9),
        Pass::Outside(0.9e9, 1.2e9),
    ];
    let steep = Response::Steep {
        ripple: 0.1,
        held: 40.0,
    };
    for (response, order) in [
        (steep, 5),
        (steep, 7),
        (Response::FlatStop(40.0), 5),
        (Response::FlatDelay, 4),
        (Response::FlatDelay, 7),
    ] {
        for (pass, starts_across) in passes.iter().flat_map(|p| [(p, true), (p, false)]) {
            let filter = Filter {
                response,
                order,
                pass: *pass,
                resistance: 50.0,
                starts_across,
            };
            let c = filter.circuit().unwrap();
            assert!((c.load - 50.0).abs() < 1e-3, "{c:?}");
            for f in [0.5e9, 0.93e9, 1.02e9, 1.31e9, 2.4e9] {
                let s = c.at(f, &Quality::default());
                let (found, wanted) = (-decibel(s.at(1, 0)), filter.held_back(f));
                let off = (found - wanted).abs();
                assert!(
                    off < 1e-4 * (1.0 + wanted),
                    "{filter:?} {f}: {found} {wanted}"
                );
            }
        }
    }
    let even = Filter {
        response: steep,
        order: 4,
        pass: passes[0],
        resistance: 50.0,
        starts_across: true,
    };
    assert_eq!(even.circuit(), None);
    // The flattest delay of three parts (tables of A. I. Zverev).
    let g = prototype(Response::FlatDelay, 3).unwrap();
    near(&g, &[2.2034, 0.9705, 0.3374, 1.0], 1e-3);
}

/// Fifth order: 40 dB from 1.42 times the edge on, where a ripple alone takes
/// eight.
#[test]
fn traps_save_parts() {
    let steep = Response::Steep {
        ripple: 0.1,
        held: 40.0,
    };
    assert_eq!(order_for(steep, 1.45, 40.0), Some(5));
    assert!(order_for(Response::Ripple(0.1), 1.45, 40.0).unwrap() > 6);
}

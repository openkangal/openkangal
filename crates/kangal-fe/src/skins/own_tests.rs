// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which parts of a strip find each other.

use super::*;

const LONG: usize = 60;
const THICK: f64 = 0.2;

/// Both sides of a strip of [`LONG`] squares of 1 mm, 2 mm wide, whose middle
/// line is `line` with the direction across it.
struct Strip {
    facets: Vec<Facet>,
}

impl Strip {
    fn new() -> Strip {
        let mut facets = Vec::new();
        let at = |side: usize, i: usize, j: usize| (2 * (2 * i + j) + side) as u32;
        for i in 0..LONG {
            let c = |side| {
                [
                    at(side, i, 0),
                    at(side, i + 1, 0),
                    at(side, i + 1, 1),
                    at(side, i, 1),
                ]
            };
            let [a, b, c_, d] = c(1);
            facets.extend([[a, b, c_], [a, c_, d]]);
            let [a, b, c_, d] = c(0);
            facets.extend([[a, c_, b], [a, d, c_]]);
        }
        Strip { facets }
    }

    fn places(line: impl Fn(f64) -> ([f64; 2], [f64; 2])) -> Vec<V3> {
        let mut out = Vec::new();
        for i in 0..=LONG {
            let ([x, z], [nx, nz]) = line(i as f64);
            for y in [0.0, 2.0] {
                for side in [-0.5, 0.5] {
                    out.push([x + side * THICK * nx, y, z + side * THICK * nz]);
                }
            }
        }
        out
    }
}

/// Bent round to a circle of radius `r` from its start on, then straight.
fn bent(r: f64) -> impl Fn(f64) -> ([f64; 2], [f64; 2]) {
    move |s| {
        let end = std::f64::consts::PI * r;
        let a = s.min(end) / r;
        let more = (s - end).max(0.0);
        let ([sin, cos], along) = ([a.sin(), a.cos()], [a.cos(), a.sin()]);
        let place = [r * sin + more * along[0], r * (1.0 - cos) + more * along[1]];
        (place, [-sin, cos])
    }
}

fn of(line: impl Fn(f64) -> ([f64; 2], [f64; 2]), reach: f64) -> Vec<[u32; 2]> {
    let flat = Strip::places(|s| ([s, 0.0], [0.0, 1.0]));
    let own = OwnSkin::new(Strip::new().facets, &|n| flat[n as usize]);
    let now = Strip::places(line);
    own.pairs(&|n| now[n as usize], reach)
}

/// The two sides of the wall lie near each other and look apart, and are no pair.
#[test]
fn a_wall_does_not_touch_its_own_back() {
    assert!(of(|s| ([s, 0.0], [0.0, 1.0]), 1.0).is_empty());
}

/// A wide bend is no pair either; its facets see each other across the hollow
/// only when the reach goes that far.
#[test]
#[ignore = "known fault: docs/KNOWN-FAULTS.md, a body that touches itself at a sharp bend"]
fn a_bend_finds_itself_only_across_the_hollow() {
    assert!(of(bent(12.0), 1.0).is_empty());
    // Two legs 1 mm apart, joined by a half circle.
    let start = 25.0;
    let r = 0.6;
    let hairpin = |s: f64| match s < start {
        true => ([s, 0.0], [0.0, 1.0]),
        false => {
            let ([x, z], n) = bent(r)(s - start);
            ([start + x, z], n)
        }
    };
    let pairs = of(hairpin, 1.2);
    assert!(!pairs.is_empty());
    // Upper sides only: the first two of each four facets.
    assert!(pairs.iter().flatten().all(|f| f % 4 < 2), "{pairs:?}");
    // Both legs, never one with itself.
    let square = |f: u32| (f / 4) as f64;
    let legs = pairs
        .iter()
        .all(|[f, g]| square(*f) < start + 1.0 && square(*g) > start);
    assert!(legs, "{pairs:?}");
}

/// Rolled up, the upper side of one turn meets the lower side of the next, also
/// where they have come a little into each other.
#[test]
fn a_coil_meets_the_next_turn() {
    for step in [0.5, 0.15] {
        // The radius shrinks by `step` with each turn.
        let coil = move |s: f64| {
            let r = 4.0;
            let a = s / r;
            let own = r - step * a / std::f64::consts::TAU;
            let (sin, cos) = a.sin_cos();
            ([own * sin, own * (1.0 - cos) + (r - own)], [-sin, cos])
        };
        let pairs = of(coil, 0.5);
        assert!(!pairs.is_empty(), "{step}");
        let sides = pairs.iter().all(|[f, g]| (f % 4 < 2) != (g % 4 < 2));
        assert!(sides, "{step}: {pairs:?}");
    }
}

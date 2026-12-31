// SPDX-License-Identifier: AGPL-3.0-or-later
//! Swinging boards against closed forms.

use kangal_boards::plate::{Hold, Plate};
use kangal_boards::shaking::{cycles, limit, shaken, Shake, Style};
use kangal_boards::*;
use std::f64::consts::PI;

fn never() -> bool {
    false
}

const SIZE: [f64; 2] = [160.0, 100.0];

fn plate(cells: usize) -> Plate {
    Plate {
        grid: Grid::over(&Outline::rectangle(SIZE[0], SIZE[1]), cells).unwrap(),
        thickness: 1.6,
        young: 22_000.0,
        poisson: 0.15,
        mass: 1.6 * 1.85e-6,
        loads: Vec::new(),
    }
}

/// All four edges, or only the first one.
fn edges(all: bool, clamped: bool) -> Hold {
    let steps = 200;
    let mut places = Vec::new();
    for i in 0..=steps {
        let s = f64::from(i) / f64::from(steps);
        places.push([0.0, s * SIZE[1]]);
        if all {
            places.push([SIZE[0], s * SIZE[1]]);
            places.extend([[s * SIZE[0], 0.0], [s * SIZE[0], SIZE[1]]]);
        }
    }
    Hold {
        places,
        clamped,
        turning: 0.0,
    }
}

/// `D` over the mass, mm⁴/s².
fn stiff(p: &Plate) -> f64 {
    let d = p.young * p.thickness.powi(3) / (12.0 * (1.0 - p.poisson * p.poisson));
    d / (1e-3 * p.mass)
}

/// On four edges: π² ((m/a)² + (n/b)²) √(D / m).
#[test]
fn a_board_on_its_edges() {
    let p = plate(16);
    let s = p.swings(&[edges(true, false)], 4, &never).unwrap();
    let mut want: Vec<f64> = (1..4)
        .flat_map(|m| (1..4).map(move |n| [f64::from(m), f64::from(n)]))
        .map(|[m, n]| {
            let wave = (m / SIZE[0]).powi(2) + (n / SIZE[1]).powi(2);
            0.5 * PI * wave * stiff(&p).sqrt()
        })
        .collect();
    want.sort_by(f64::total_cmp);
    for (got, want) in s.frequencies.iter().zip(&want) {
        assert!((got / want - 1.0).abs() < 1e-3, "{got} for {want}");
    }
    // The first motion moves (8/π²)² of the mass.
    let first = 1e3 * s.forces[0].powi(2) / s.mass;
    assert!((first - (8.0 / (PI * PI)).powi(2)).abs() < 2e-3, "{first}");
    // It is a half wave each way; its bend is the height times (π/a)².
    let middle = Rect {
        middle: [80.0, 50.0],
        size: [1.0, 1.0],
        turned: 0.0,
    };
    let height = (2.0 / (1e-3 * p.mass * SIZE[0] * SIZE[1]).sqrt()).abs();
    let bend = s.bend(0, &middle).abs();
    assert!((bend / (height * (PI / SIZE[0]).powi(2)) - 1.0).abs() < 0.03);
    let turned = Rect {
        turned: PI / 2.0,
        ..middle
    };
    let bend = s.bend(0, &turned).abs();
    assert!((bend / (height * (PI / SIZE[1]).powi(2)) - 1.0).abs() < 0.03);
}

/// Clamped at one short edge: a cantilever, between the beam and the plate
/// that cannot curve across: 3.516 / (2π a²) √(E h³ / 12 m) times 1 to 1.012.
#[test]
fn a_board_held_at_one_edge() {
    let p = plate(16);
    let s = p.swings(&[edges(false, true)], 1, &never).unwrap();
    let beam =
        3.516 / (2.0 * PI * SIZE[0].powi(2)) * (stiff(&p) * (1.0 - p.poisson * p.poisson)).sqrt();
    let ratio = s.frequencies[0] / beam;
    assert!((0.999..1.013).contains(&ratio), "{ratio}");
    // A heavy part at the far end lowers it.
    let mut loaded = p.clone();
    let place = Rect {
        middle: [150.0, 50.0],
        size: [10.0, 10.0],
        turned: 0.0,
    };
    loaded.loads.push((place, 0.02));
    let slow = loaded.swings(&[edges(false, true)], 1, &never).unwrap();
    assert!(slow.frequencies[0] < 0.8 * s.frequencies[0]);
    assert!((slow.mass - s.mass - 0.02).abs() < 1e-9);
}

#[test]
fn a_loose_board_is_refused() {
    let p = plate(12);
    let held = |places: Vec<[f64; 2]>| {
        let hold = Hold {
            places,
            clamped: false,
            turning: 0.0,
        };
        p.swings(&[hold], 1, &never)
    };
    assert!(matches!(held(vec![]), Err(BoardError::Free)));
    let two = vec![[0.0, 0.0], [160.0, 0.0]];
    assert!(matches!(held(two), Err(BoardError::Free)));
    let screws = vec![[0.0, 0.0], [160.0, 0.0], [0.0, 100.0], [160.0, 100.0]];
    let on_screws = held(screws).unwrap().frequencies[0];
    let on_edges = p.swings(&[edges(true, false)], 1, &never).unwrap();
    assert!(on_screws < on_edges.frequencies[0]);
}

/// One motion against Miles: the root mean square of the height in the middle
/// is Γ φ √(π f Q S / 2) / ω².
#[test]
fn a_shaken_board_by_the_formula_of_miles() {
    let p = plate(16);
    let s = p.swings(&[edges(true, false)], 1, &never).unwrap();
    let (f, damping, density) = (s.frequencies[0], 0.02, 0.05);
    let middle = Rect {
        middle: [80.0, 50.0],
        size: [30.0, 20.0],
        turned: 0.0,
    };
    let outline = Outline::rectangle(SIZE[0], SIZE[1]);
    let run = |shake: &Shake, style| {
        let parts = [(middle, style)];
        shaken(&s, &outline, 1.6, &parts, shake, damping, &never).unwrap()
    };
    let flat = Shake::Random(vec![[1.0, density], [50.0 * f, density]]);
    let r = run(&flat, Style::Pins);
    let g = (0.5 * PI * f * density / (2.0 * damping)).sqrt() * 9806.65;
    // (4/π)² of the frame in the middle.
    let want = 3.0 * (16.0 / (PI * PI)) * g / (2.0 * PI * f).powi(2);
    let top = r.heights.iter().copied().fold(0.0, f64::max);
    assert!((top / want - 1.0).abs() < 0.03, "{top} for {want}");
    // The part in the middle of a half wave: its bow is the height.
    let own = r.parts[0];
    assert!(
        (own.bow / want - 1.0).abs() < 0.06,
        "{} for {want}",
        own.bow
    );
    assert!((own.frequency / f - 1.0).abs() < 0.05);
    assert!((own.limit - limit(Style::Pins, SIZE[0], 1.6, 30.0)).abs() < 1e-12);
    assert!(run(&flat, Style::Leadless).parts[0].life < own.life);

    // A sine at resonance: 1/(2 ζ) times what a slow one does.
    let sine = Shake::Sine {
        size: 1.0,
        range: [5.0, 2000.0],
    };
    let r = run(&sine, Style::Pins).parts[0];
    let want = (16.0 / (PI * PI)) * 9806.65 / (2.0 * PI * f).powi(2) / (2.0 * damping);
    // The mean under the part is a little less than its middle.
    assert!((r.bow / want - 0.97).abs() < 0.03, "{} for {want}", r.bow);
    assert!((r.frequency - f).abs() < 1e-9);
    assert!((r.life * f / cycles(r.bow / r.limit) - 1.0).abs() < 1e-12);
}

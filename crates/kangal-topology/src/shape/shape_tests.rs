// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::problem::{Direction, Tools};
use glam::DVec3;

fn frame(dims: [usize; 3]) -> Frame {
    Frame {
        origin: DVec3::ZERO,
        cell: 1.0,
        dims,
    }
}

/// Numbers from 0.1 to 0.9 without a pattern.
fn mixed(n: usize, seed: usize) -> Vec<f32> {
    (0..n)
        .map(|i| 0.1 + 0.8 * (((i + seed) * 7919 % 997) as f32) / 997.0)
        .collect()
}

fn cells_with_a_hole(f: &Frame) -> Vec<Cell> {
    (0..f.len())
        .map(|e| match f.cube(e) {
            [3, 2, _] => Cell::Kept,
            [5, 3, 1] => Cell::Empty,
            _ => Cell::Free,
        })
        .collect()
}

/// The derivatives against differences, for every way a part is made.
#[test]
fn the_derivatives_are_those_of_the_densities() {
    let up = |axis, up| Direction { axis, up };
    for process in [
        Process::Any,
        Process::Printed(up(2, true)),
        Process::Printed(up(0, false)),
        Process::Drawn {
            pull: up(2, true),
            parting: None,
        },
        Process::Drawn {
            pull: up(1, false),
            parting: Some(2.0),
        },
        Process::Extruded { axis: 1 },
        Process::Cut(Tools::Ends { axis: 2 }),
        Process::Cut(Tools::About { axis: 1, count: 8 }),
        Process::Cut(Tools::Sides),
    ] {
        check_slopes(Shape {
            mirrors: vec![(0, 4.0)],
            process,
            ..Shape::new(1.6)
        });
    }
    for repeat in [
        Repeat::Along { axis: 1, count: 2 },
        about([4.0, 3.0, 0.0], 5, false),
        about([4.0, 3.0, 0.0], 3, true),
    ] {
        check_slopes(Shape {
            repeats: vec![repeat],
            ..Shape::new(1.6)
        });
    }
}

fn about(through: [f64; 3], count: usize, folded: bool) -> Repeat {
    Repeat::About {
        axis: 2,
        through,
        count,
        folded,
    }
}

fn check_slopes(shape: Shape) {
    let f = frame([8, 6, 7]);
    let cells = cells_with_a_hole(&f);
    let way = Way::new(&f, &cells, &shape);
    let edge = Some(Edge {
        level: 0.4,
        steepness: 3.0,
    });
    let x = mixed(f.len(), 0);
    let weights = mixed(f.len(), 13);
    let value = |x: &[f32]| -> f64 {
        let d = way.densities(&way.averages(x), edge).density;
        d.iter()
            .zip(&weights)
            .map(|(d, w)| f64::from(*d) * f64::from(*w))
            .sum()
    };
    let averages = way.averages(&x);
    let slope = way.back(&averages, &way.densities(&averages, edge), weights.clone());
    // Along a direction that moves every free number.
    let along: Vec<f32> = mixed(f.len(), 5).iter().map(|v| v - 0.5).collect();
    let step = 2e-3f32;
    let moved = |s: f32| -> Vec<f32> { x.iter().zip(&along).map(|(x, a)| x + s * a).collect() };
    let want = (value(&moved(step)) - value(&moved(-step))) / (2.0 * f64::from(step));
    let got: f64 = slope
        .iter()
        .zip(&along)
        .map(|(s, a)| f64::from(*s) * f64::from(*a))
        .sum();
    assert!(
        (got / want - 1.0).abs() < 2e-3,
        "{shape:?}: {got} for {want}"
    );
}

#[test]
fn nothing_is_printed_in_the_air() {
    let f = frame([9, 9, 8]);
    let cells = vec![Cell::Free; f.len()];
    let shape = Shape {
        crisp: false,
        process: Process::Printed(Direction { axis: 2, up: true }),
        ..Shape::new(0.5)
    };
    let way = Way::new(&f, &cells, &shape);
    // A table: a leg and a wide top.
    let wanted: Vec<f32> = (0..f.len())
        .map(|e| {
            let [x, y, z] = f.cube(e);
            f32::from(u8::from(x == 4 && y == 4 || z >= 5))
        })
        .collect();
    let d = way.densities(&way.averages(&wanted), None).density;
    let at = |c: [usize; 3]| d[f.index(c)];
    assert!(at([4, 4, 3]) > 0.95 && at([3, 4, 5]) > 0.9 && at([2, 4, 6]) > 0.85);
    assert!(
        at([2, 4, 5]) < 0.05 && at([0, 4, 7]) < 0.05,
        "it hangs in the air"
    );
}

#[test]
fn a_drawn_part_has_no_undercut() {
    let f = frame([5, 5, 12]);
    let cells = vec![Cell::Free; f.len()];
    for parting in [None, Some(5.0)] {
        let pull = Direction { axis: 2, up: true };
        let shape = Shape {
            process: Process::Drawn { pull, parting },
            ..Shape::new(0.5)
        };
        let way = Way::new(&f, &cells, &shape);
        let edge = Some(Edge {
            level: 0.7,
            steepness: 9.0,
        });
        let d = way
            .densities(&way.averages(&mixed(f.len(), 3)), edge)
            .density;
        let part = parting.unwrap_or(0.0) as usize;
        for e in 0..f.len() - 25 {
            let k = f.cube(e)[2];
            let (own, above) = (d[e], d[e + 25]);
            if k >= part {
                assert!(own >= above, "{k}");
            } else if k + 1 < part {
                assert!(own <= above, "{k}");
            }
        }
    }
}

/// The least slab that is still there when eroded is about a member thick
/// in the part between.
#[test]
fn the_cone_keeps_members_of_the_thickness_asked_for() {
    let f = frame([80, 24, 24]);
    let cells = vec![Cell::Free; f.len()];
    for member in [4.0, 6.0] {
        let way = Way::new(&f, &cells, &Shape::new(member));
        let width = |slab: usize, level: f64| {
            let from = 40 - slab / 2;
            let x: Vec<f32> = (0..f.len())
                .map(|e| f32::from(u8::from((from..from + slab).contains(&f.cube(e)[0]))))
                .collect();
            let edge = Some(Edge {
                level,
                steepness: 64.0,
            });
            let d = way.densities(&way.averages(&x), edge).density;
            (0..80).filter(|i| d[f.index([*i, 12, 12])] > 0.5).count()
        };
        let least = (1..20).find(|s| width(*s, ERODED) > 0).unwrap();
        let between = width(least, MIDDLE) as f64;
        assert!((between - member).abs() <= 1.0, "{between} for {member}");
    }
}

/// Five copies about a line: turned by a fifth the field is the same but for what
/// the voxels round off, and a quarter turn about their middle is exact.
/// Three teeth in 12 layers: the first layer is empty, for the body runs to a
/// point there. They still begin 4 layers apart, not 3.
#[test]
fn copies_keep_their_pitch_where_the_body_ends_in_a_point() {
    let f = frame([12, 1, 1]);
    let mut cells = vec![Cell::Free; f.len()];
    cells[0] = Cell::Empty;
    let mut x: Vec<f32> = (0..12).map(|n| n as f32).collect();
    Same::repeated(&f, &cells, 0, 3).level(&mut x);
    assert_eq!(x[0], 0.0);
    assert_eq!((x[4], x[8]), (6.0, 6.0));
    for n in 1..4 {
        let mean = n as f32 + 4.0;
        assert_eq!([x[n], x[n + 4], x[n + 8]], [mean; 3]);
    }
}

#[test]
fn copies_about_an_axis_are_alike() {
    let f = frame([60, 60, 1]);
    let cells = vec![Cell::Free; f.len()];
    let spot = |p: DVec3| {
        let away = (p.x - 44.0).powi(2) + (p.y - 39.0).powi(2);
        (-away / 30.0).exp() as f32
    };
    let x: Vec<f32> = (0..f.len()).map(|e| spot(f.centre(f.cube(e)))).collect();
    let copied = |count, folded| {
        let Repeat::About { axis, through, .. } = about([30.0, 30.0, 0.0], count, folded) else {
            unreachable!()
        };
        turned::Turned::new(&f, &cells, (axis, through), count, folded).copied(&x)
    };
    let five = copied(5, false);
    let turn = glam::DMat3::from_rotation_z(std::f64::consts::TAU / 5.0);
    let middle = DVec3::new(30.0, 30.0, 0.5);
    for e in 0..f.len() {
        let arm = f.centre(f.cube(e)) - middle;
        if arm.length() < 27.0 {
            let there = f.local(middle + turn * arm);
            let other = samples::read(f.dims, &five, there);
            assert!((other - five[e]).abs() < 0.05, "{other} for {}", five[e]);
        }
    }
    let four = copied(4, true);
    for e in 0..f.len() {
        let [i, j, _] = f.cube(e);
        for image in [[59 - j, i, 0], [j, i, 0]] {
            assert!((four[e] - four[f.index(image)]).abs() < 1e-5);
        }
    }
}

/// Tools from both ends of 0 0 1 0 0 1 0 leave 0 0 1 1 1 1 0; one askew reaches
/// a hollow that is open along it only.
#[test]
fn what_no_tool_reaches_stays_full() {
    let f = frame([7, 1, 1]);
    let wanted = [0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0];
    let ends = cut::Cut::new(&f, Tools::Ends { axis: 0 }).left(&wanted);
    assert_eq!(ends, [0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 0.0]);

    let f = frame([24, 24, 6]);
    let slot = |e: usize| {
        let [i, j, _] = f.cube(e);
        i.abs_diff(j) < 4 && i > 7
    };
    let wanted: Vec<f32> = (0..f.len())
        .map(|e| f32::from(u8::from(!slot(e))))
        .collect();
    let deep = f.index([13, 13, 3]);
    let of = |count| cut::Cut::new(&f, Tools::About { axis: 2, count }).left(&wanted)[deep];
    assert!(of(4) > 0.99, "{}", of(4));
    assert!(of(8) < 0.05, "{}", of(8));
}

/// The derivatives of the greatest thickness, and what it says of slabs.
#[test]
fn a_slab_is_as_thick_as_its_limit() {
    let f = frame([64, 40, 40]);
    let cells = vec![Cell::Free; f.len()];
    let shape = Shape {
        widest: Some(12.0),
        ..Shape::new(3.0)
    };
    let widest = Widest::new(&f, &cells, &shape).unwrap();
    let slab = |thick: usize| -> Vec<f32> {
        let from = 32 - thick / 2;
        let in_it = |e: usize| (from..from + thick).contains(&f.cube(e)[0]);
        (0..f.len())
            .map(|e| f32::from(u8::from(in_it(e))))
            .collect()
    };
    let (thin, thick) = (slab(10), slab(15));
    assert!(
        widest.read(&thin).value < 0.0,
        "{}",
        widest.read(&thin).value
    );
    assert!(widest.read(&thick).value > 0.0);
    assert_eq!(widest.too_thick(&thin), 0.0);
    assert!(widest.too_thick(&thick) > 0.3);

    let f = frame([14, 12, 11]);
    let cells = cells_with_a_hole(&f);
    let shape = Shape {
        widest: Some(6.0),
        ..Shape::new(1.0)
    };
    let widest = Widest::new(&f, &cells, &shape).unwrap();
    let x: Vec<f32> = mixed(f.len(), 0).iter().map(|v| v * v).collect();
    let own = widest.read(&x);
    // The mean without its scale.
    let mean = |x: &[f32]| widest.joined(x);
    let e = (0..f.len())
        .max_by(|a, b| own.by_density[*a].total_cmp(&own.by_density[*b]))
        .unwrap();
    let step = 1e-3f32;
    let at = |s: f32| {
        let mut x = x.clone();
        x[e] += s;
        mean(&x)
    };
    let want = (at(step) - at(-step)) / (2.0 * f64::from(step)) / mean(&x) * (own.value + 1.0);
    let got = f64::from(own.by_density[e]);
    assert!((got / want - 1.0).abs() < 0.01, "{got} for {want}");
}

/// A voxel over five equally dense ones grows with the root of the sum of their
/// powers, `5^(1/40)` times their density, however faint they are: the 40th
/// power of 1e-8 is hardly a number any more.
#[test]
fn slopes_over_faint_voxels_are_finite() {
    let dims = [5, 5, 2];
    let print = Print::new(dims, &[Cell::Free; 50], Direction { axis: 2, up: true });
    let slopes = |faint: f32| -> f64 {
        let mut wanted = vec![faint; 50];
        wanted[25..].fill(0.9);
        let mut slope = vec![0.0; 50];
        slope[37] = 1.0;
        let back = print.back(&wanted, &print.printed(&wanted), slope);
        assert!(back.iter().all(|s| s.is_finite()), "{faint}: {back:?}");
        back[..25].iter().map(|s| f64::from(*s)).sum()
    };
    for faint in [1e-5, 1e-7, 1e-8] {
        let whole = slopes(faint);
        assert!(
            (whole - 5f64.powf(1.0 / 40.0)).abs() < 1e-3,
            "{faint}: {whole}"
        );
    }
    // Fainter still they count as nothing.
    assert_eq!(slopes(1e-12), 0.0);
}

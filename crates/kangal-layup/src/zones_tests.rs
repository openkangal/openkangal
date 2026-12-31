// SPDX-License-Identifier: AGPL-3.0-or-later

use crate::area::Area;
use crate::cloth::Cloth;
use crate::field::ends_in;
use crate::map::patches;
use crate::moved::cut_back;
use crate::net::Drape;
use crate::rosette::Rosette;
use crate::sample::Laid;
use crate::skin::Skin;
use crate::test_skins::{area, carbon, close, plate, rectangle, skin, sphere, v};
use crate::zones::{plies, LaidPly, Over, RunOut, Zone};
use glam::DVec3;
use kangal_composite::zones::{plies_from_zones, Ending};
use kangal_composite::{Layer, Stack};

const X: Rosette = Rosette::Direction(DVec3::X);

fn zone(area: Area, written: &str) -> Zone {
    Zone {
        area,
        stack: Stack::read(written, 0).unwrap(),
    }
}

/// Area of a flat ply by its corners.
fn size(ply: &LaidPly) -> f64 {
    let own = |l: &crate::Loop| {
        let p: Vec<DVec3> = l.points().collect();
        let around = p.iter().zip(p.iter().cycle().skip(1));
        0.5 * around.map(|(a, b)| a.cross(*b).z).sum::<f64>()
    };
    ply.area.loops.iter().map(own).sum()
}

fn made(s: &Skin, zones: &[Zone]) -> Vec<LaidPly> {
    plies(s, zones, &[carbon()], &RunOut::default()).unwrap()
}

#[test]
fn a_strip_with_three_zones() {
    let s = skin(&plate(300.0, 100.0));
    let part = |from: f64, to: f64| rectangle(&s, [from, to], [0.0, 100.0]);
    let zones = [
        zone(part(0.0, 100.0), "[45/-45/0_2/90]s"),
        zone(part(100.0, 200.0), "[45/-45/90]s"),
        zone(part(200.0, 300.0), "[45/-45]s"),
    ];
    let own = made(&s, &zones);
    assert_eq!(own.len(), 10);
    // Pairs of 0.5 mm end 1:20 apart: the inner two at the border.
    let sizes: Vec<f64> = own.iter().map(|p| size(p) / 100.0).collect();
    let wanted = [300.0, 300.0, 110.0, 100.0, 200.0];
    for (n, w) in wanted.into_iter().enumerate() {
        close(sizes[n], w, 1e-6);
        close(sizes[9 - n], w, 1e-6);
    }
    let materials = [carbon()];
    let laid = Laid {
        skin: &s,
        plies: &own,
        materials: &materials,
        rosette: &X,
        cloths: &[],
        thicker_by_shear: false,
        slant: 0.0,
    };
    let at = |x: f64| laid.sample(v(x, 40.0, 0.0)).unwrap();
    for (x, t) in [(50.0, 2.5), (105.0, 2.0), (111.0, 1.5), (250.0, 1.0)] {
        close(at(x).thickness(), t, 1e-9);
    }
    assert_eq!(at(150.0).stack(&own).written(0), "[45/-45/90]s");
    assert_eq!(laid.top(v(250.0, 1.0, 0.0)).unwrap(), v(250.0, 1.0, 1.0));
    let section = laid
        .section(&[v(1.0, 5.0, 0.0), v(299.0, 5.0, 0.0)])
        .unwrap();
    assert_eq!((section[0].layers.len(), section[1].layers.len()), (10, 4));
    assert!(laid.sample(v(50.0, 40.0, 3.0)).is_err());
}

#[test]
fn a_pad_in_the_middle_runs_out_all_around() {
    let s = skin(&plate(200.0, 200.0));
    let outer = rectangle(&s, [0.0, 200.0], [0.0, 200.0]);
    let pad = rectangle(&s, [60.0, 140.0], [80.0, 120.0]);
    let rest = Area::new(&s, vec![outer.loops[0].clone(), pad.loops[0].clone()]).unwrap();
    let own = made(&s, &[zone(pad, "[45/-45/0/90]s"), zone(rest, "[45/-45]s")]);
    assert_eq!(own.len(), 8);
    close(size(&own[0]), 40_000.0, 1e-6);
    close(size(&own[3]), 80.0 * 40.0, 1e-6);
    // Half a millimetre lost before it ends: 10 mm farther out on every side.
    close(size(&own[2]), 100.0 * 60.0, 1e-6);
}

#[test]
fn plies_go_round_a_corner_between_zones() {
    let s = skin(&plate(200.0, 200.0));
    let thick = rectangle(&s, [0.0, 100.0], [0.0, 80.0]);
    let rest = area(
        &s,
        &[
            v(100.0, 0.0, 0.0),
            v(200.0, 0.0, 0.0),
            v(200.0, 200.0, 0.0),
            v(0.0, 200.0, 0.0),
            v(0.0, 80.0, 0.0),
            v(100.0, 80.0, 0.0),
        ],
    );
    let own = made(
        &s,
        &[zone(thick, "[45/-45/0/90]s"), zone(rest, "[45/-45]s")],
    );
    close(size(&own[2]), 110.0 * 90.0, 1e-6);
    close(size(&own[0]), 40_000.0, 1e-6);
}

/// The edge of the part leaves the border at a slant: the ply follows the edge.
#[test]
fn plies_stay_on_the_part() {
    let s = skin(&plate(300.0, 100.0));
    let thick = area(
        &s,
        &[
            v(0.0, 0.0, 0.0),
            v(100.0, 0.0, 0.0),
            v(100.0, 100.0, 0.0),
            v(0.0, 100.0, 0.0),
        ],
    );
    let thin = area(
        &s,
        &[
            v(100.0, 0.0, 0.0),
            v(200.0, 50.0, 0.0),
            v(200.0, 100.0, 0.0),
            v(100.0, 100.0, 0.0),
        ],
    );
    let own = made(
        &s,
        &[zone(thick, "[45/-45/0/90]s"), zone(thin, "[45/-45]s")],
    );
    // A strip of 10 mm with its lower edge rising 1:2.
    close(
        size(&own[2]),
        100.0 * 100.0 + 10.0 * 100.0 - 0.5 * 10.0 * 5.0,
        1e-3,
    );
}

/// Three zones of which two thin ones lie beside the thick one and take a
/// different number of plies: the outline steps where they meet.
#[test]
fn different_neighbours_on_one_side() {
    let s = skin(&plate(200.0, 100.0));
    let thick = rectangle(&s, [0.0, 100.0], [0.0, 100.0]);
    let low = rectangle(&s, [100.0, 200.0], [0.0, 40.0]);
    let high = rectangle(&s, [100.0, 200.0], [40.0, 100.0]);
    let own = made(
        &s,
        &[
            zone(thick, "[45/-45/0/90]s"),
            zone(low, "[45/-45]s"),
            zone(high, "[45/-45/0]s"),
        ],
    );
    // The 0 goes through above and runs out by 10 below.
    close(
        size(&own[2]),
        100.0 * 100.0 + 60.0 * 100.0 + 40.0 * 10.0,
        1e-6,
    );
    close(size(&own[3]), 100.0 * 100.0, 1e-6);
}

#[test]
fn samples_know_the_real_direction() {
    let r = 100.0;
    let s = skin(&sphere(r));
    let corner = |y: f64, z: f64| v((r * r - y * y - z * z).sqrt(), y, z);
    let a = area(
        &s,
        &[
            corner(-55.0, -55.0),
            corner(55.0, -55.0),
            corner(55.0, 55.0),
            corner(-55.0, 55.0),
        ],
    );
    let own = [LaidPly {
        layer: Layer::new(0, 0.0),
        area: a.clone(),
    }];
    let how = Drape {
        seed: v(r, 0.0, 0.0),
        along: DVec3::Y,
        mesh: 4.0,
    };
    let cloths = [Cloth::lay(&s, vec![a.clone()], |_| Ok(how)).unwrap()];
    let materials = [carbon()];
    let y = Rosette::Direction(DVec3::Y);
    let laid = Laid {
        skin: &s,
        plies: &own,
        materials: &materials,
        rosette: &y,
        cloths: &cloths,
        thicker_by_shear: true,
        slant: 0.0,
    };
    let seed = laid.sample(how.seed).unwrap().layers[0];
    close(seed.angle, 0.0, 1e-3);
    let far = laid.sample(corner(50.0, 50.0)).unwrap().layers[0];
    assert!(far.angle.abs() > 5.0 && far.shear.abs() > 10.0, "{far:?}");
    close(far.z[1], 0.25 / far.shear.to_radians().cos(), 1e-12);
}

/// The laminate of 45, -45, 0, 90 and its mirror, 0.2 mm a ply; the thin zone
/// lacks 0 and 90.
fn ends_at(rule: RunOut) -> Vec<f64> {
    let s = skin(&plate(200.0, 100.0));
    let part = |x: [f64; 2]| rectangle(&s, x, [0.0, 100.0]);
    let areas = [part([0.0, 100.0]), part([100.0, 200.0])];
    let own = plies_from_zones(&["[45/-45/0/90]s", "[45/-45]s"].map(|t| {
        let read = Stack::read(t, 0).unwrap();
        Stack::new(read.layers.into_iter().map(|l| l.thick(0.2)).collect())
    }));

    let over = Over {
        areas: &[&areas[0], &areas[1]],
        plies: &own,
        materials: &[carbon()],
        rule: &|_, _| rule.clone(),
        strips: &[],
    };
    let (laid, told) = over.lay(&s).unwrap();
    assert_eq!(told.len(), 1);
    assert_eq!((told[0].thick, told[0].thin), (0, 1));
    assert!(!told[0].outermost && !told[0].too_narrow);
    // The four in the middle end.
    let at: Vec<f64> = laid.iter().map(|p| size(p) / 100.0 - 100.0).collect();
    at[2..6].to_vec()
}

#[test]
fn plies_end_in_the_order_that_is_asked() {
    let same = |own: Vec<f64>, wanted: [f64; 4]| {
        own.iter().zip(wanted).for_each(|(a, b)| close(*a, b, 1e-6));
    };
    let rule = RunOut::default();
    same(ends_at(rule.clone()), [8.0, 0.0, 0.0, 8.0]);
    let outer = RunOut {
        order: Ending::Outer,
        ..rule.clone()
    };
    same(ends_at(outer), [0.0, 8.0, 8.0, 0.0]);
    let mut single = ends_at(RunOut {
        paired: false,
        ..rule.clone()
    });
    single.sort_by(f64::total_cmp);
    same(single, [0.0, 4.0, 8.0, 12.0]);
    let own = RunOut {
        lengths: vec![5.0],
        ..rule
    };
    same(ends_at(own), [5.0, 0.0, 0.0, 5.0]);
}

#[test]
fn stairs_of_ten_plies_from_one_contour() {
    let s = skin(&plate(200.0, 100.0));
    let whole = Area::whole(&s, 0.01).unwrap();
    let mut sum = 0.0;
    for n in 0..10 {
        let back = 5.0 * f64::from(n);
        let area = cut_back(&s, &whole, back, 0.01).unwrap();
        let ply = LaidPly {
            layer: Layer::new(0, 0.0),
            area,
        };
        let own = size(&ply);
        close(own, (200.0 - 2.0 * back) * (100.0 - 2.0 * back), 1e-6);
        sum += own;
    }
    close(sum, 93_500.0, 1e-3);
    // Nothing is left at 50, and nothing lies beyond the edge.
    assert!(cut_back(&s, &whole, 55.0, 0.01).is_err());
    assert!(cut_back(&s, &whole, -1.0, 0.01).is_err());
}

#[test]
fn patches_add_up_to_the_volume_of_the_plies() {
    let s = skin(&plate(200.0, 200.0));
    let outer = rectangle(&s, [0.0, 200.0], [0.0, 200.0]);
    let pad = rectangle(&s, [60.0, 140.0], [80.0, 120.0]);
    let rest = Area::new(&s, vec![outer.loops[0].clone(), pad.loops[0].clone()]).unwrap();
    let own = made(&s, &[zone(pad, "[45/-45/0/90]s"), zone(rest, "[45/-45]s")]);
    let materials = [carbon()];
    let laid = Laid {
        skin: &s,
        plies: &own,
        materials: &materials,
        rosette: &X,
        cloths: &[],
        thicker_by_shear: false,
        slant: 0.0,
    };
    let found = patches(&laid).unwrap();
    assert_eq!(found.len(), 3);
    // The pad, the ring in which the 90 is gone, and the rest.
    close(found[0].area, 3200.0, 1e-3);
    close(found[1].area, 6000.0 - 3200.0, 1e-3);
    close(found[2].area, 40_000.0 - 6000.0, 1e-3);
    let volume: f64 = found.iter().map(|p| p.area * p.thickness).sum();
    let plies: f64 = own.iter().map(|p| size(p) * materials[0].thickness).sum();
    close(volume, plies, 1e-3);
}

#[test]
fn ends_in_a_field_are_told_with_their_length() {
    let s = skin(&plate(200.0, 100.0));
    let whole = Area::whole(&s, 0.01).unwrap();
    let ply = rectangle(&s, [0.0, 100.0], [0.0, 100.0]);
    let field = rectangle(&s, [90.0, 130.0], [30.0, 60.0]);
    let long = |ply: &Area, margin| ends_in(&s, &whole, ply, &field, margin, 0.01);
    close(long(&ply, 0.0), 30.0, 2.5);
    close(long(&ply, 10.0), 50.0, 2.5);
    close(long(&whole, 10.0), 0.0, 0.0);
    // Its end lies 20 beside the field.
    let short = rectangle(&s, [0.0, 70.0], [0.0, 100.0]);
    close(long(&short, 10.0), 0.0, 0.0);
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! Plies that end within a free-form skin, on both of its sides.

use crate::area::Area;
use crate::map::patches;
use crate::rosette::Rosette;
use crate::sample::Laid;
use crate::skin::Skin;
use crate::solid::{sheet, solid, stepped};
use crate::test_blade::{arch, band, nosed, on, side_of, through};
use crate::test_skins::{carbon, close, cylinder, sphere};
use crate::zones::LaidPly;
use glam::{DVec2, DVec3};
use kangal_composite::Layer;
use kangal_kernel::brep::Solid;
use kangal_kernel::check_solid_deep;
use kangal_kernel::measure::{sheet_properties, solid_properties};
use std::f64::consts::TAU;

fn size(s: &Solid) -> f64 {
    sheet_properties(s).unwrap().area
}

/// Checks the body and the map of plies on `s`: `most` edges, and as much
/// volume as the plies have within `off` of it (what a bend adds or takes).
#[track_caller]
fn made(s: &Skin, areas: &[&Area], most: usize, off: f64) {
    let own: Vec<LaidPly> = (areas.iter())
        .map(|a| LaidPly {
            layer: Layer::new(0, 0.0),
            area: (*a).clone(),
        })
        .collect();
    let laid = Laid {
        skin: s,
        plies: &own,
        materials: &[carbon()],
        rosette: &Rosette::Direction(DVec3::Y),
        cloths: &[],
        thicker_by_shear: false,
        slant: 0.0,
    };
    let sizes = areas.iter().map(|a| size(&sheet(s, a).unwrap()));
    let wanted = 0.25 * sizes.sum::<f64>();
    let body = solid(&laid).unwrap();
    check_solid_deep(&body.solid).unwrap();
    let edges = body.solid.edges.len();
    assert!(edges <= most, "{edges} edges");
    let volume = solid_properties(&body.solid).unwrap().volume;
    close(volume, wanted, off * wanted);
    // The feet of all cells grew together again.
    assert_eq!(body.bottom.len(), 1);
    let map: f64 = (patches(&laid).unwrap().iter())
        .map(|p| p.area * p.thickness)
        .sum();
    close(map, wanted, 1e-3 * wanted);
}

#[test]
fn pads_on_an_arch_are_light_on_both_sides() {
    let own = arch();
    for upper in [true, false] {
        let s = side_of(&own, upper);
        let all = Area::whole(&s, 0.01).unwrap();
        let pad = band(&s, 0.4, 0.15);
        made(&s, &[&all, &pad], 40, 0.01);
        // Within each other, as plies that end one after another.
        let (wide, narrow) = (band(&s, 0.4, 0.2), band(&s, 0.4, 0.1));
        made(&s, &[&all, &wide, &pad, &narrow], 90, 0.01);
        // Across each other, and one that touches no edge.
        let island = through(&s, &[[0.3, 0.3], [0.7, 0.35], [0.75, 0.6], [0.35, 0.55]]);
        made(&s, &[&all, &pad, &island], 60, 0.01);
    }
}

/// Round a tight nose the plies are laid on the outside; the pad begins behind
/// it.
#[test]
fn a_pad_behind_a_nose() {
    let s = side_of(&nosed(), true);
    let all = Area::whole(&s, 0.01).unwrap();
    made(&s, &[&all, &band(&s, 0.6, 0.12)], 40, 0.05);
}

/// Two areas that run along one line, one way and the other: it is cut once.
#[test]
fn neighbours_share_their_line() {
    let s = side_of(&arch(), true);
    let near = through(&s, &[[0.0, 0.0], [1.0, 0.0], [1.0, 0.4], [0.0, 0.45]]);
    let far = through(&s, &[[0.0, 0.45], [1.0, 0.4], [1.0, 1.0], [0.0, 1.0]]);
    let all = Area::whole(&s, 0.01).unwrap();
    made(&s, &[&all, &near, &far, &far], 40, 0.01);
    let halves = [&near, &far].map(|a| size(&sheet(&s, a).unwrap()));
    close(halves[0] + halves[1], size(s.sheet()), 1e-2);
}

/// The union is still there for what has sharp edges.
#[test]
fn both_ways_make_the_same_body() {
    let s = side_of(&arch(), true);
    let own = [Area::whole(&s, 0.01).unwrap(), band(&s, 0.5, 0.2)].map(|area| LaidPly {
        layer: Layer::new(0, 0.0),
        area,
    });
    let laid = Laid {
        skin: &s,
        plies: &own,
        materials: &[carbon()],
        rosette: &Rosette::Direction(DVec3::Y),
        cloths: &[],
        thicker_by_shear: false,
        slant: 0.0,
    };
    let volume = solid_properties(&stepped(&laid).unwrap()).unwrap().volume;
    let pad = sheet(&s, &own[1].area).unwrap();
    let slab = |sheet: &Solid, by: [f64; 2]| {
        let own = kangal_kernel::surface_solid::thicken(sheet, by[0], by[1]).unwrap();
        solid_properties(&own.solid).unwrap().volume
    };
    let wanted = slab(s.sheet(), [0.25, 0.0]) + slab(&pad, [0.5, -0.25]);
    close(volume, wanted, 1e-4 * wanted);
}

/// The size of what lies between four corners given in the parameters, from
/// small triangles: nothing of it comes from cutting a sheet.
fn measured(s: &Skin, corners: &[[f64; 2]; 4]) -> f64 {
    const N: usize = 120;
    let [a, b, c, d] = corners.map(DVec2::from_array);
    let at = |i: usize, j: usize| {
        let [x, y] = [i, j].map(|n| n as f64 / N as f64);
        let p = a.lerp(b, x).lerp(d.lerp(c, x), y);
        on(s, p.x, p.y)
    };
    let mut twice = 0.0;
    for i in 0..N {
        for j in 0..N {
            let [p, q, r, t] = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
            twice += (q - p).cross(r - p).length() + (r - p).cross(t - p).length();
        }
    }
    0.5 * twice
}

/// A pad within a curved skin and what is left around it, the strip on its
/// contour being lower than the skin rises: open and closed skins, exact and
/// free-form ones, laid from either side.
#[test]
fn a_pad_and_the_rest_have_their_own_size() {
    let free = [[0.3, 0.3], [0.6, 0.35], [0.62, 0.7], [0.32, 0.6]];
    let small = [[0.45, 0.45], [0.55, 0.47], [0.54, 0.56], [0.46, 0.54]];
    let round = [[1.0, 20.0], [2.6, 25.0], [2.5, 60.0], [1.1, 55.0]];
    let far_round = [[0.4, 20.0], [5.0, 25.0], [5.1, 60.0], [0.5, 55.0]];
    let ball = [[-0.8, -0.7], [0.7, -0.6], [0.8, 0.7], [-0.6, 0.8]];
    let cases = [
        ("arch", arch(), free),
        ("arch, small", arch(), small),
        ("nose", nosed(), free),
        (
            "nose, round it",
            nosed(),
            [[0.02, 0.3], [0.4, 0.3], [0.45, 0.6], [0.03, 0.7]],
        ),
        ("open tube", cylinder(50.0, 3.0, 80.0), round),
        ("closed tube", cylinder(50.0, TAU, 80.0), round),
        (
            "closed tube, far round",
            cylinder(50.0, TAU, 80.0),
            far_round,
        ),
        ("ball", sphere(50.0), ball),
    ];
    for (name, own, corners) in cases {
        for turned in [false, true] {
            let s = Skin::new(&own, turned).unwrap();
            let pad = through(&s, &corners);
            let whole = Area::whole(&s, 0.01).unwrap();
            let rest = whole.without(&s, &pad, 0.05).unwrap().unwrap();
            let [inner, outer] = [&pad, &rest].map(|a| size(&sheet(&s, a).unwrap()));
            let (wanted, all) = (measured(&s, &corners), size(s.sheet()));
            println!("{name}, turned {turned}: {inner} for {wanted}, {outer} of {all}");
            close(inner, wanted, 2e-3 * wanted);
            close(inner + outer, all, 1e-3 * all);
            // One ply of that shape alone, too.
            let ply = LaidPly {
                layer: Layer::new(0, 0.0),
                area: pad,
            };
            let laid = Laid {
                skin: &s,
                plies: &[ply],
                materials: &[carbon()],
                rosette: &Rosette::Direction(DVec3::new(0.1, 1.0, 0.2)),
                cloths: &[],
                thicker_by_shear: false,
                slant: 0.0,
            };
            let volume = solid_properties(&solid(&laid).unwrap().solid)
                .unwrap()
                .volume;
            // A radius of 50 gives or takes a quarter of a percent a side.
            close(volume, 0.25 * wanted, 0.02 * 0.25 * wanted);
        }
    }
}

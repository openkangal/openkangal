// SPDX-License-Identifier: AGPL-3.0-or-later
//! Solids whose plies can be worked out by hand.

use super::*;
use crate::rosette::Rosette;
use crate::sample::Laid;
use crate::test_skins::{carbon, close, cylinder, plate, skin};
use glam::{DVec2, DVec3};
use kangal_kernel::boolean::{unite, BooleanResult};
use kangal_kernel::geom::Plane;
use kangal_kernel::prism::prism;
use kangal_kernel::profile::{find_loops, regions, Curve2};
use kangal_kernel::surface_solid::thicken;

/// A profile in x and z, `wide` along y.
fn along_y(corners: &[[f64; 2]], wide: f64) -> Solid {
    let n = corners.len();
    let at = |k: usize| DVec2::from_array(corners[k % n]);
    let lines: Vec<Curve2> = (0..n)
        .map(|k| Curve2::Line {
            a: at(k),
            b: at(k + 1),
        })
        .collect();
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Z,
    };
    // The normal of this plane is -y.
    prism(&plane, &regions(&find_loops(&lines, 1e-9)), -wide, 0.0).0
}

/// 100 by 50, from 4 high down to nothing.
fn wedge() -> Solid {
    along_y(&[[0.0, 0.0], [100.0, 0.0], [0.0, 4.0]], 50.0)
}

fn layer(thickness: f64) -> Layer {
    Layer {
        thickness: Some(thickness),
        ..Layer::new(0, 0.0)
    }
}

fn filled(s: &Skin, solid: &Solid, thickness: f64, rule: &Rule) -> Filled {
    fill(s, solid, &[layer(thickness)], &[carbon()], rule).unwrap()
}

fn reach_in_x(p: &LaidPly) -> f64 {
    let points = p.area.loops.iter().flat_map(|l| l.points());
    points.map(|p| p.x).fold(f64::NEG_INFINITY, f64::max)
}

fn all() -> Rule {
    Rule {
        smallest: 0.0,
        ..Rule::default()
    }
}

#[test]
fn plies_of_a_wedge() {
    let s = skin(&plate(100.0, 50.0));
    let solid = wedge();
    // Share inside, plies, reach of the first and last one, volume.
    let cases = [
        (0.5, 20, 97.5, 2.5, 10_000.0),
        // The twentieth would have no width.
        (1.0, 19, 95.0, 5.0, 9_500.0),
        (0.0, 20, 100.0, 5.0, 10_500.0),
    ];
    for (inside, count, first, last, volume) in cases {
        let own = filled(&s, &solid, 0.2, &Rule { inside, ..all() });
        assert_eq!(own.plies.len(), count);
        close(reach_in_x(&own.plies[0]), first, 1e-3);
        close(reach_in_x(&own.plies[count - 1]), last, 1e-3);
        close(own.told.plies, volume, 0.1);
        close(own.told.solid, 10_000.0, 1e-6);
        // 5 mm for 0.2.
        close(own.told.slope.unwrap(), 25.0, 1e-3);
    }
    let own = filled(&s, &solid, 0.2, &all());
    let made = crate::solid::solid(&Laid {
        skin: &s,
        plies: &own.plies,
        materials: &[carbon()],
        rosette: &Rosette::Direction(DVec3::X),
        cloths: &[],
        thicker_by_shear: false,
        slant: 0.0,
    });
    let volume = solid_properties(&made.unwrap().solid).unwrap().volume;
    close(volume, 10_000.0, 0.1);
}

#[test]
fn small_plies_are_left_out_and_told() {
    let s = skin(&plate(100.0, 50.0));
    let own = filled(&s, &wedge(), 0.2, &Rule::default());
    assert_eq!(own.plies.len(), 18);
    assert_eq!(own.told.lost.0, 2);
    close(own.told.lost.1, 100.0, 0.01);
}

#[test]
fn from_the_middle_both_halves_end_alike() {
    // One half of the wedge 100 long and 4 high laid from its middle.
    let s = skin(&plate(100.0, 50.0));
    let half = along_y(&[[0.0, 0.0], [100.0, 0.0], [0.0, 2.0]], 50.0);
    let own = filled(&s, &half, 0.2, &all());
    assert_eq!(own.plies.len(), 10);
    for (ply, wanted) in own.plies.iter().zip([95.0, 85.0, 75.0]) {
        close(reach_in_x(ply), wanted, 1e-3);
    }
}

#[test]
fn covered_ends_have_the_largest_ply_on_top() {
    let s = skin(&plate(100.0, 50.0));
    let rule = Rule {
        covered: true,
        ..all()
    };
    let own = filled(&s, &wedge(), 0.2, &rule);
    close(reach_in_x(&own.plies[0]), 2.5, 1e-3);
    close(reach_in_x(&own.plies[19]), 97.5, 1e-3);
}

#[test]
fn plies_on_a_bent_tool_grow_with_their_height() {
    let sheet = cylinder(50.0, std::f64::consts::FRAC_PI_2, 100.0);
    let s = skin(&sheet);
    let solid = thicken(&sheet, 5.0, 0.0).unwrap().solid;
    let own = filled(&s, &solid, 0.25, &Rule::default());
    assert_eq!(own.plies.len(), 20);
    assert!(own.plies.iter().all(|p| p.area.is_whole()));
    // With the area on the tool for all of them it would be 4.76 % less.
    close(own.told.plies, 41_233.4036, 3e-4 * 41_233.0);
    assert_eq!(own.told.slope, None);
}

#[test]
fn normals_that_meet_are_refused() {
    let sheet = cylinder(4.0, std::f64::consts::FRAC_PI_2, 40.0);
    // Laid from the inside of the bend through a block around its axis.
    let s = Skin::new(&sheet, true).unwrap();
    let block = along_y(
        &[[-20.0, -20.0], [4.0, -20.0], [4.0, 4.0], [-20.0, 4.0]],
        40.0,
    );
    // The block stands along y, the bend along z: turned onto it.
    let turn = kangal_kernel::transform::Transform::rotation(
        DVec3::ZERO,
        DVec3::X,
        std::f64::consts::FRAC_PI_2,
    );
    let block = block.transformed(&turn.unwrap());
    let made = fill(&s, &block, &[layer(0.25)], &[carbon()], &Rule::default());
    assert!(matches!(made, Err(LayupError::Value(_))), "{made:?}");
}

#[test]
fn plies_are_squeezed_where_that_is_allowed() {
    let sheet = plate(60.0, 40.0);
    let s = skin(&sheet);
    let cases = [(0.95, 5, 0.19), (1.9, 9, 0.2111), (3.3, 16, 0.2062)];
    for (height, count, thickness) in cases {
        let solid = thicken(&sheet, height, 0.0).unwrap().solid;
        let rule = Rule {
            squeeze: 0.06,
            ..Rule::default()
        };
        let own = filled(&s, &solid, 0.2, &rule);
        assert_eq!(own.plies.len(), count);
        for p in &own.plies {
            close(p.layer.thickness.unwrap(), thickness, 1e-4);
        }
        close(own.told.plies, 2_400.0 * height, 1e-3);
    }
    let solid = thicken(&sheet, 1.9, 0.0).unwrap().solid;
    let rule = Rule {
        squeeze: 0.05,
        ..Rule::default()
    };
    let own = filled(&s, &solid, 0.2, &rule);
    assert!(
        matches!(own.told.squeezed, Squeezed::TooMuch(f) if (f - 1.0 - 1.0 / 18.0).abs() < 1e-9)
    );
    let s = skin(&plate(100.0, 50.0));
    let own = filled(&s, &wedge(), 0.2, &rule);
    assert_eq!(own.told.squeezed, Squeezed::Uneven);
}

#[test]
fn a_pad_with_walls_keeps_its_corners() {
    let sheet = plate(100.0, 100.0);
    let s = skin(&sheet);
    let base = thicken(&sheet, 1.0, 0.0).unwrap().solid;
    let pad = along_y(&[[30.0, 0.0], [70.0, 0.0], [70.0, 2.0], [30.0, 2.0]], 20.0);
    let by = kangal_kernel::transform::Transform::translation(DVec3::new(0.0, 40.0, 0.0));
    let BooleanResult::Solid { solid, .. } = unite(&base, &pad.transformed(&by)).unwrap() else {
        panic!("no solid");
    };
    let own = filled(&s, &solid, 0.25, &Rule::default());
    assert_eq!(own.plies.len(), 8);
    assert!(own.plies[..4].iter().all(|p| p.area.is_whole()));
    for p in &own.plies[4..] {
        let [one] = &p.area.loops[..] else {
            panic!("{} contours", p.area.loops.len());
        };
        assert_eq!(one.sides.len(), 4);
        let around: f64 = one.sides.iter().map(|s| s.length()).sum();
        close(around, 120.0, 0.01);
    }
    // Walls are no slope.
    assert_eq!(own.told.slope, None);
    close(own.told.plies, 10_800.0, 0.5);
}

#[test]
fn a_core_where_the_panel_is_thick_enough() {
    let s = skin(&plate(200.0, 100.0));
    let solid = along_y(&[[0.0, 0.0], [200.0, 0.0], [200.0, 20.0]], 100.0);
    let rule = Rule {
        smallest: 2.0,
        left: 1.0,
        core: Some(Cored {
            under: 4,
            least: 1.0,
        }),
        ..Rule::default()
    };
    let own = filled(&s, &solid, 0.25, &rule);
    let core = own.told.core.expect("a core");
    close(core.volume, 161_500.0, 1.0);
    let points = core.areas[0].loops[0].points();
    close(
        points.map(|p| p.x).fold(f64::INFINITY, f64::min),
        30.0,
        1e-3,
    );
    // Beyond four plies they lie in the tip alone.
    assert!(own.plies.len() > 4);
    let beyond = own.plies[4..].iter().map(reach_in_x);
    assert!(beyond.fold(0.0, f64::max) <= 30.001);
    // The body: its far side is moved in along its own normal, which is a little
    // more than 1 upwards.
    let made = core_body(&s, &solid, &core, 1.0).unwrap();
    assert_eq!((made.top.len(), made.bottom.len()), (1, 1));
    let wanted = 161_500.0 - 100.0 * 170.0 * (1.01f64.sqrt() - 1.0);
    close(solid_properties(&made.solid).unwrap().volume, wanted, 0.5);
}

#[test]
fn a_solid_on_the_other_side_is_refused() {
    let s = Skin::new(&plate(100.0, 50.0), true).unwrap();
    let made = fill(&s, &wedge(), &[layer(0.2)], &[carbon()], &Rule::default());
    assert!(matches!(made, Err(LayupError::Value(_))));
}

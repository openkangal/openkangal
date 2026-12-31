// SPDX-License-Identifier: AGPL-3.0-or-later

use super::side_by_side;
use crate::area::Area;
use crate::border::borders;
use crate::map::patches;
use crate::rosette::Rosette;
use crate::sample::Laid;
use crate::skin::Skin;
use crate::test_blade::{arch, band, on, side_of, through};
use crate::test_skins::{carbon, close, plate, rectangle, skin};
use crate::zones::{plies, LaidPly, RunOut, Zone};
use glam::DVec3;
use kangal_composite::Stack;
use kangal_kernel::measure::sheet_properties;

const CLOSE: f64 = 0.05;

fn whole(s: &Skin) -> Area {
    Area::whole(s, 0.01).unwrap()
}

fn size(s: &Skin, area: &Area) -> f64 {
    let sheet = crate::solid::sheet(s, area).unwrap();
    sheet_properties(&sheet).unwrap().area
}

/// The zones laid, each by its laminate.
fn laid(s: &Skin, zones: &[(Area, &str)]) -> Vec<LaidPly> {
    let areas: Vec<Area> = zones.iter().map(|z| z.0.clone()).collect();
    let own = side_by_side(s, &areas, CLOSE).unwrap();
    let zones: Vec<Zone> = (own.into_iter().zip(zones))
        .map(|(area, z)| Zone {
            area: area.unwrap(),
            stack: Stack::read(z.1, 0).unwrap(),
        })
        .collect();
    plies(s, &zones, &[carbon()], &RunOut::default()).unwrap()
}

/// Thickness and size of each patch, the thickest first.
fn map(s: &Skin, own: &[LaidPly]) -> Vec<(f64, f64)> {
    let laid = Laid {
        skin: s,
        plies: own,
        materials: &[carbon()],
        rosette: &Rosette::Direction(DVec3::Y),
        cloths: &[],
        thicker_by_shear: false,
        slant: 0.0,
    };
    let all = patches(&laid).unwrap();
    all.iter().map(|p| (p.thickness, p.area)).collect()
}

/// The whole surface and a zone on it, in both orders and on both sides: the
/// first one is what the second one leaves, not the second one alone.
#[test]
fn the_whole_surface_lies_around_the_other_zones() {
    let sheet = arch();
    for upper in [true, false] {
        let s = side_of(&sheet, upper);
        let all = sheet_properties(&sheet).unwrap().area;
        let pad = through(&s, &[[0.3, 0.3], [0.6, 0.35], [0.62, 0.7], [0.32, 0.6]]);
        for inner in [pad, band(&s, 0.4, 0.15)] {
            let part = size(&s, &inner);
            for swapped in [false, true] {
                let mut zones = vec![(whole(&s), "[0/90]"), (inner.clone(), "[0/45/90]")];
                if swapped {
                    zones.reverse();
                }
                let own = map(&s, &laid(&s, &zones));
                assert_eq!(own.len(), 2);
                close(own[0].0, 0.75, 1e-9);
                close(own[0].1, part, 1e-3 * part);
                close(own[1].0, 0.5, 1e-9);
                close(own[1].1, all - part, 1e-3 * all);
            }
        }
    }
}

/// Zones that share a line, and one around them.
#[test]
fn two_neighbours_and_the_rest_share_their_borders() {
    let s = side_of(&arch(), true);
    let first = through(&s, &[[0.0, 0.0], [1.0, 0.0], [1.0, 0.3], [0.0, 0.3]]);
    let second = through(&s, &[[0.0, 0.3], [1.0, 0.3], [1.0, 0.5], [0.0, 0.5]]);
    let zones = [whole(&s), first.clone(), second.clone()];
    let own = side_by_side(&s, &zones, CLOSE).unwrap();
    // What only lies beside another one is not touched.
    assert_eq!(own[1].as_ref(), Some(&first));
    assert_eq!(own[2].as_ref(), Some(&second));
    let rest = own[0].as_ref().unwrap();
    assert!(!rest.is_whole());
    assert_eq!(rest.loops.len(), 1);
    let areas = [rest, &first, &second];
    let mut pairs: Vec<[usize; 2]> = borders(&areas, CLOSE)
        .iter()
        .filter_map(|b| Some([b.area, b.neighbour?]))
        .collect();
    pairs.sort_unstable();
    pairs.dedup();
    assert_eq!(pairs, [[0, 2], [1, 2], [2, 0], [2, 1]]);
}

/// Of two contours the later one lies over the earlier one.
#[test]
fn nested_and_crossing_contours() {
    let s = skin(&plate(200.0, 100.0));
    let zones = [
        whole(&s),
        rectangle(&s, [20.0, 120.0], [10.0, 90.0]),
        rectangle(&s, [40.0, 80.0], [30.0, 60.0]),
        rectangle(&s, [100.0, 160.0], [40.0, 60.0]),
    ];
    let own = side_by_side(&s, &zones, CLOSE).unwrap();
    let sizes: Vec<f64> = own.iter().flatten().map(|a| size(&s, a)).collect();
    let over = [1200.0, 1200.0];
    let second = 8000.0 - over[0] - 20.0 * 20.0;
    let first = 20_000.0 - 8000.0 - (over[1] - 400.0);
    for (is, wanted) in sizes.iter().zip([first, second, over[0], over[1]]) {
        close(*is, wanted, 1e-3);
    }
    // One contour through the middle of a zone leaves it in two parts.
    let across = rectangle(&s, [90.0, 110.0], [0.0, 100.0]);
    let parts = whole(&s).without(&s, &across, CLOSE).unwrap().unwrap();
    assert_eq!(parts.loops.len(), 2);
    assert!(!parts.contains(on(&s, 100.0, 50.0), DVec3::Z));
    assert!(parts.contains(on(&s, 150.0, 50.0), DVec3::Z));
}

#[test]
fn a_covered_zone_is_told() {
    let s = side_of(&arch(), true);
    let small = through(&s, &[[0.3, 0.3], [0.6, 0.3], [0.6, 0.6], [0.3, 0.6]]);
    let large = through(&s, &[[0.2, 0.2], [0.7, 0.2], [0.7, 0.7], [0.2, 0.7]]);
    let left = |zones: &[Area]| -> Vec<bool> {
        let own = side_by_side(&s, zones, CLOSE).unwrap();
        own.iter().map(Option::is_some).collect()
    };
    assert_eq!(left(&[small.clone(), large.clone()]), [false, true]);
    assert_eq!(left(&[large, small.clone()]), [true, true]);
    assert_eq!(left(&[small.clone(), small]), [false, true]);
    assert_eq!(left(&[whole(&s), whole(&s)]), [false, true]);
}

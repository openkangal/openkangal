// SPDX-License-Identifier: AGPL-3.0-or-later
//! The walls and the room of a flow written and read.

use super::*;
use crate::analysis_fields::{Fields, Skin};
use crate::analysis_results::{decode, encode, Entry};
use glam::DVec3;

fn entry(id: u64, own: Step) -> Entry {
    let skin = Skin {
        nodes: [DVec3::ZERO, DVec3::X, DVec3::Y].to_vec(),
        triangles: vec![[0, 1, 2]],
        parabolic: false,
        faces: vec![0],
    };
    let fields = Fields {
        skin: Arc::new(skin),
        steps: vec![own],
    };
    (id, "s".into(), Arc::new(fields))
}

fn flow(warm: bool) -> Step {
    let piece = |face, x| WallPiece {
        body: 1,
        face,
        centre: [x, 0.5, 0.25],
        area: [0.0, 0.0, 2.0],
    };
    let walls = WallState {
        pieces: vec![piece(3, 1.0), piece(4, 2.0)],
        pressure: vec![0.5, 0.25],
        shear: vec![[0.125, 0.0, 0.0]; 2],
        temperature: if warm { vec![300.0, 310.0] } else { Vec::new() },
        ..WallState::default()
    };
    let room = RoomGrid {
        origin: [-1.0, 0.0, 0.5],
        step: 0.5,
        count: [2, 1, 2],
        depth: vec![-1.0, 0.5, 0.25, 1.0],
        velocity: vec![[1.0, 2.0, -3.0]; 4],
        pressure: vec![5.0; 4],
        temperature: if warm { vec![300.0; 4] } else { Vec::new() },
        share: if warm { Vec::new() } else { vec![0.5; 4] },
        mach: if warm { vec![0.25; 4] } else { Vec::new() },
        unburnt: if warm { vec![0.125; 4] } else { Vec::new() },
        age: if warm { vec![12.0; 4] } else { Vec::new() },
        felt: if warm { vec![-0.5; 4] } else { Vec::new() },
        gases: match warm {
            true => [vec![0.25; 4], Vec::new(), vec![0.5; 4]],
            false => Default::default(),
        },
    };
    let line = RoomLine {
        points: vec![[0.0, 0.5, 1.0], [0.25, 0.5, 1.5]],
        speed: vec![2.0, 4.0],
    };
    Step {
        pressure: vec![1.0, 2.0, 3.0],
        shear: vec![DVec3::X; 3],
        film: if warm { vec![8.0; 3] } else { Vec::new() },
        walls: Some(Arc::new(walls)),
        room: Some(Arc::new(room)),
        grains: if warm {
            vec![line.clone(), line]
        } else {
            Vec::new()
        },
        ways: vec![Way {
            points: vec![DVec3::ZERO, DVec3::X, DVec3::new(1.5, 0.5, -2.0)],
            colour: [255, 0, 7],
        }],
        ..Step::default()
    }
}

#[test]
fn a_flow_comes_back_with_its_walls_and_its_room() {
    // A study after it is read from its right place.
    let warm = Step {
        temperature: vec![1.0, 2.0, 3.0],
        ..Step::default()
    };
    let all = vec![entry(1, flow(true)), entry(2, warm), entry(3, flow(false))];
    assert_eq!(decode(&encode("doc", &all), "doc").unwrap(), all);
}

#[test]
fn the_heat_a_field_makes_comes_back_behind_the_others() {
    let mut heat = PlacedHeat::default();
    heat.add(0, [1.0, 2.0, 3.0], 0.5);
    heat.add(2, [-1.0, 0.25, 8.0], 0.125);
    let own = Step {
        placed_heat: Some(Arc::new(heat)),
        ..flow(true)
    };
    let all = vec![entry(1, own), entry(2, flow(false))];
    assert_eq!(decode(&encode("doc", &all), "doc").unwrap(), all);
}

#[test]
fn a_header_that_asks_for_too_much_is_no_room() {
    let huge = RoomHeader {
        origin: [0.0; 3],
        step: 1.0,
        count: [u32::MAX; 3],
        arrays: vec![List {
            name: "depth".into(),
            components: 1,
        }],
    };
    let own = Beside {
        room: Some(huge),
        ..Beside::default()
    };
    let mut data = Data {
        left: &[0; 64],
        width: 4,
    };
    assert_eq!(own.size(4), None);
    assert!(own.read(&mut data, &mut Step::default()).is_err());
}

#[test]
fn the_heat_of_a_field_comes_back() {
    let kept = KeptLosses {
        nodes: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.5], [0.0, 0.0, 2.0]],
        tets: vec![[0, 1, 2, 3]],
        body: vec![1],
        density: vec![0.25],
    };
    let step = |kept: &KeptLosses| Step {
        losses: Some(Arc::new(kept.clone())),
        ..Step::default()
    };
    // Behind the walls of another study.
    let all = [entry(1, flow(true)), entry(2, step(&kept))];
    assert_eq!(decode(&encode("doc", &all), "doc").unwrap(), all);
    let mut broken = kept;
    broken.tets[0][3] = 7;
    assert!(decode(&encode("doc", &[entry(2, step(&broken))]), "doc").is_err());
}

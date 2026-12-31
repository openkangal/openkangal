// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use crate::analysis_fields::{Fields, Skin, Step};
use std::sync::Arc;

/// A bore of radius 4 along x in a block of 40 x 20 x 10; the fluid is
/// fastest on the axis, at y = 10 and z = 5.
fn bore() -> Solved {
    let mut room = RoomGrid {
        origin: [0.0; 3],
        step: 1.0,
        count: [41, 21, 11],
        ..RoomGrid::default()
    };
    for i in 0..room.len() {
        let [_, y, z] = room.place(numbers(&room, i));
        let off = (y - 10.0).hypot(z - 5.0);
        room.depth.push((4.0 - off) as f32);
        room.velocity
            .push([(1.0 - off * off / 16.0).max(0.0) as f32, 0.0, 0.0]);
        room.pressure.push(5.0);
    }
    let skin = Skin {
        nodes: vec![DVec3::ZERO, DVec3::new(40.0, 20.0, 10.0), DVec3::X],
        triangles: vec![[0, 1, 2]],
        ..Skin::default()
    };
    let step = Step {
        room: Some(Arc::new(room)),
        ..Step::default()
    };
    Solved {
        fields: Arc::new(Fields {
            skin: Arc::new(skin),
            steps: vec![step],
        }),
        ..Solved::default()
    }
}

/// A picture of `shown` and nothing else.
fn shows(shown: Shown) -> Picture {
    Picture {
        shown,
        ..Picture::default()
    }
}

#[test]
fn a_room_is_cut_where_the_most_fluid_is() {
    let cut = usual_cut(&bore(), 0).unwrap();
    assert_eq!((cut.axis, cut.at, cut.far), (2, 5.0, false));
}

#[test]
fn the_section_is_the_fluid_alone() {
    let solved = bore();
    let area = |s: &Surface| -> DVec3 {
        let of = |t: &[u32; 3]| {
            let [a, b, c] = t.map(|n| s.at[n as usize]);
            0.5 * (b - a).cross(c - a)
        };
        s.triangles.iter().map(of).sum()
    };
    let mut cut = usual_cut(&solved, 0).unwrap();
    let own = section(&solved, &shows(Shown::Speed), cut).unwrap();
    assert!(
        area(&own).distance(DVec3::Z * 40.0 * 8.0) < 1e-6,
        "{}",
        area(&own)
    );
    let fastest = own.values.iter().copied().fold(0.0, f64::max);
    assert!((fastest - 1.0).abs() < 1e-6);
    // From the other side it is seen turned over.
    cut.far = true;
    let own = section(&solved, &shows(Shown::FlowPressure), cut).unwrap();
    assert!(area(&own).z < -319.0);
    assert!(own.values.iter().all(|v| (v - 5.0).abs() < 1e-6));
    // What is known on the walls only has none, nor has a plane outside.
    assert!(section(&solved, &shows(Shown::WallShear), cut).is_none());
    cut.at = 50.0;
    assert!(section(&solved, &shows(Shown::Speed), cut).is_none());
}

#[test]
fn lines_run_through_the_whole_bore() {
    let solved = bore();
    let room = solved.fields.steps[0].room.clone().unwrap();
    let all = starts(&room, 12);
    assert_eq!(all.len(), 12);
    for p in all {
        let line = room.line(p);
        let tube = tube(&line, 0.1);
        let far = |s: f64, p: &DVec3| s.max(p.x);
        assert!(tube.at.iter().fold(0.0, far) > 39.0);
        assert_eq!(tube.values.len(), tube.at.len());
    }
    assert!(tube(&RoomLine::default(), 0.1).triangles.is_empty());
}

/// Fluid that is as fast at the wall as in the middle has one colour, on a plane between the
/// points too, though the points in the material are at rest.
#[test]
fn the_colours_reach_the_wall() {
    let mut solved = bore();
    let fields = Arc::make_mut(&mut solved.fields);
    let mut room = (**fields.steps[0].room.as_ref().unwrap()).clone();
    for (v, d) in room.velocity.iter_mut().zip(&room.depth) {
        *v = [if *d > 0.0 { 1.0 } else { 0.0 }, 0.0, 0.0];
    }
    fields.steps[0].room = Some(Arc::new(room));
    for at in [5.0, 5.4, 6.7] {
        let cut = CutAt {
            axis: 2,
            at,
            far: false,
            normal: None,
        };
        let own = section(&solved, &shows(Shown::Speed), cut).unwrap();
        assert!(!own.values.is_empty());
        assert!(own.values.iter().all(|v| (v - 1.0).abs() < 1e-6), "{at}");
    }
}

/// The area and the flow through a slanted plane of a bore: the section is an
/// ellipse, and the same fluid passes it as passes one square to the bore.
#[test]
fn a_slanted_plane_lets_the_same_fluid_through() {
    let solved = bore();
    let room = solved.fields.steps[0].room.clone().unwrap();
    let through = |normal: [f64; 3]| {
        let along = DVec3::from(normal).normalize();
        let cut = CutAt {
            axis: 0,
            at: along.dot(DVec3::new(20.0, 10.0, 5.0)),
            far: false,
            normal: Some(normal),
        };
        let s = speed_through(&room, cut).unwrap();
        let mut sums = [0.0; 2];
        for t in &s.triangles {
            let [a, b, c] = t.map(|n| s.at[n as usize]);
            let area = 0.5 * (b - a).cross(c - a).length();
            let speed = t.iter().map(|n| s.values[*n as usize]).sum::<f64>() / 3.0;
            sums[0] += area;
            sums[1] += area * speed;
            for p in [a, b, c] {
                assert!((p.dot(along) - cut.at).abs() < 1e-9);
            }
        }
        sums
    };
    let [area, flow] = through([1.0, 0.0, 0.0]);
    let [wide, same] = through([1.0, 1.0, 0.0]);
    assert!((wide / area - 2.0_f64.sqrt()).abs() < 0.06, "{wide} {area}");
    assert!((same / flow - 1.0).abs() < 0.06, "{same} {flow}");
}

#[test]
fn a_formula_is_worked_out_on_the_plane() {
    let solved = bore();
    let cut = usual_cut(&solved, 0).unwrap();
    let mut picture = shows(Shown::Own);
    assert!(section(&solved, &picture, cut).is_none());
    picture.own = Some(crate::analysis::OwnValue {
        text: "length(u) * 2 + 0 m/s".into(),
        name: String::new(),
        unit: "m/s".into(),
    });
    let own = section(&solved, &picture, cut).unwrap();
    let fastest = own.values.iter().copied().fold(0.0, f64::max);
    assert!((fastest - 2.0).abs() < 1e-6);
}

/// In a flow that stays as it is the dye shows the line the fluid follows.
#[test]
fn dye_in_an_even_flow_runs_straight_on() {
    let mut solved = bore();
    let fields = Arc::make_mut(&mut solved.fields);
    let mut later = fields.steps[0].clone();
    later.at = 0.01;
    fields.steps.push(later);
    let mut scene = Scene::default();
    add_dye(&mut scene, &solved, 1, 4, None, [0; 3]);
    let all = scene.shaded(0.0);
    assert!(!all.is_empty());
    // One moment alone has no time to let dye in.
    let mut scene = Scene::default();
    add_dye(&mut scene, &solved, 0, 4, None, [0; 3]);
    assert!(scene.shaded(0.0).is_empty());
}

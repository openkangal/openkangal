// SPDX-License-Identifier: AGPL-3.0-or-later
//! Volutes of a compressor, a pump and a fan against closed forms.

use super::section::{Form, Frame, Piece};
use super::*;
use crate::duty::{leaving, size, Duty};
use kangal_kernel::measure::solid_properties;

fn near(found: f64, wanted: f64, part: f64) {
    assert!(
        (found - wanted).abs() <= part * wanted.abs(),
        "{found} instead of {wanted}"
    );
}

/// The volute of a wheel of this kind, sized for its usual duty.
fn after(kind: WheelKind, shape: Shape) -> VoluteSpec {
    let duty = Duty::preset(kind);
    let wheel = size(&duty, &WheelSpec::preset(kind)).unwrap().spec;
    let mut v = VoluteSpec {
        flow_angle: leaving(&duty, &wheel).unwrap(),
        shape,
        ..VoluteSpec::default()
    };
    v.follow(&wheel).unwrap();
    v.suit().unwrap();
    v
}

/// The housing of a radial fan: wide, with a square section.
fn fan() -> VoluteSpec {
    VoluteSpec {
        inlet: 300.0,
        width: 110.0,
        floor: 0.0,
        flow_angle: 72f64.to_radians(),
        shape: Shape::Trapezium,
        flank: 0.0,
        growth: Growth::MeanSpeed,
        tongue: 8.0,
        outlet: 200.0,
        outlet_length: 260.0,
        ..VoluteSpec::default()
    }
}

#[test]
fn sections_have_the_areas_and_moments_of_their_shapes() {
    // A circle that only touches the slit: area, and the integral of 1/r of
    // the volutes in the pump books, 2 pi (a - sqrt(a^2 - r^2)).
    let frame = Frame {
        base: 50.0,
        walls: [-1e-7, 1e-7],
        form: Form::Round,
    };
    let s = frame.section(12.0);
    let a: f64 = 62.0;
    near(s.area(), PI * 144.0, 1e-9);
    near(s.by_swirl(), TAU * (a - (a * a - 144.0).sqrt()), 1e-9);
    near(s.turned(), PI * 144.0 * a, 1e-9);
    near(s.outside(), 74.0, 1e-9);

    let flank = 30f64.to_radians();
    let frame = Frame {
        base: 40.0,
        walls: [3.0, 9.0],
        form: Form::Trapezium { flank },
    };
    let s = frame.section(52.0);
    let wide = 6.0 + 2.0 * 12.0 * flank.tan();
    near(s.area(), 12.0 * 0.5 * (6.0 + wide), 1e-12);
    near(s.corners[1].y, 9.0 + 12.0 * flank.tan(), 1e-12);

    // One-sided: a circle in the corner of the back wall and the end of the
    // slit, that corner filled.
    let frame = Frame {
        base: 40.0,
        walls: [2.0, 6.0],
        form: Form::OneSided,
    };
    let s = frame.section(9.0);
    let Piece::Arc { center, radius, .. } = s.belt else {
        panic!("no arc")
    };
    near(center.y - radius, 2.0, 1e-12);
    near(center.x - radius, 40.0, 1e-12);
    near(s.corners[1].y, 11.0, 1e-12);
    near(s.area(), 81.0 * (0.75 * PI + 1.0), 1e-9);
}

/// Between parallel walls a swirl that falls with the radius runs on
/// logarithmic spirals: the outer wall is one.
#[test]
fn the_wall_between_parallel_plates_is_a_logarithmic_spiral() {
    let spec = VoluteSpec {
        growth: Growth::Swirl,
        ..fan()
    };
    let first = spec.section(0.0).unwrap().outside();
    for turn in [0.25, 0.5, 1.0] {
        let angle = TAU * turn;
        let wall = spec.section(angle).unwrap().outside();
        println!("{turn} of a turn: {wall:.3} mm");
        near(wall, first * (angle / spec.flow_angle.tan()).exp(), 1e-10);
    }
}

/// At a constant mean speed the area grows evenly: from the first section by
/// the flow over the speed.
#[test]
fn the_area_grows_evenly_at_a_constant_speed() {
    let spec = fan();
    let area = |turn: f64| spec.section(TAU * turn).unwrap().area();
    // Radial speed 1: the flow, and the speed in the sections.
    let flow = PI * spec.inlet * spec.width;
    let speed = spec.speed * spec.flow_angle.tan();
    near(area(1.0) - area(0.0), flow / speed, 1e-9);
    near(area(0.5) - area(0.0), 0.5 * flow / speed, 1e-9);
}

fn volume(shaped: &Shaped) -> f64 {
    assert!(shaped.solid.is_closed());
    assert_eq!(shaped.faces.len(), shaped.solid.faces.len());
    let mut numbers = shaped.faces.clone();
    numbers.sort_unstable();
    numbers.dedup();
    assert_eq!(numbers.len(), shaped.faces.len(), "{:?}", shaped.faces);
    solid_properties(&shaped.solid).unwrap().volume
}

/// The room alone, without its outlet, against its sections turned about
/// the axis.
fn compare_room(name: &str, spec: &VoluteSpec) {
    let frame = spec.frame();
    let room = Scroll {
        frame: &frame,
        place: spec.place(),
        inner: 0.5 * spec.inlet,
        size: &|angle| spec.size_at(&frame, angle),
    }
    .solid(None)
    .unwrap_or_else(|e| panic!("{name}: {e}"));
    // Crowded towards the tongue, where the room grows fastest.
    let n = 2000;
    let place = |k: f64| TAU * (k / f64::from(n)).powi(2);
    let turned: f64 = (0..n)
        .map(|k| {
            let k = f64::from(k);
            let s = spec.section(place(k + 0.5)).unwrap();
            s.turned() * (place(k + 1.0) - place(k))
        })
        .sum();
    let slit = PI * (frame.base.powi(2) - 0.25 * spec.inlet.powi(2)) * spec.width;
    let found = volume(&room);
    println!(
        "{name}: room {found:.1} mm3, by its sections {:.1}",
        turned + slit
    );
    near(found, turned + slit, 1e-4);
    let whole = volume(&fluid(spec).unwrap_or_else(|e| panic!("{name}: {e}")));
    let last = spec.section(TAU).unwrap().area();
    let end = 0.25 * PI * spec.outlet * spec.outlet;
    let outlet = (whole - found) / spec.outlet_length;
    println!("{name}: outlet {outlet:.1} mm2 on the mean, {last:.1} to {end:.1}");
    assert!((0.7 * last.min(end)..1.1 * last.max(end)).contains(&outlet));
}

#[test]
fn rooms_have_the_volume_of_their_sections() {
    let kinds = [
        ("compressor", WheelKind::RadialCompressor),
        ("pump", WheelKind::Pump),
    ];
    for (name, kind) in kinds {
        for shape in [Shape::Round, Shape::Trapezium, Shape::OneSided] {
            compare_room(&format!("{name}, {shape:?}"), &after(kind, shape));
        }
    }
    compare_room("fan", &fan());
}

/// The other way round and turned over it is the mirror image.
#[test]
fn both_ways_of_turning_have_the_same_volume() {
    let spec = after(WheelKind::Pump, Shape::OneSided);
    let wanted = volume(&fluid(&spec).unwrap());
    for (clockwise, to_back) in [(true, false), (false, true), (true, true)] {
        let other = VoluteSpec {
            clockwise,
            to_back,
            ..spec.clone()
        };
        near(volume(&fluid(&other).unwrap()), wanted, 1e-9);
    }
}

#[test]
fn housings_stand_around_the_fluid() {
    for shape in [Shape::Round, Shape::Trapezium, Shape::OneSided] {
        let spec = after(WheelKind::Pump, shape);
        let made = housing(&spec, 5.0).unwrap_or_else(|e| panic!("{shape:?}: {e}"));
        let v = volume(&made);
        let room = volume(&fluid(&spec).unwrap());
        println!("{shape:?}: housing {v:.0} mm3 around {room:.0}");
        assert!((0.1 * room..1.5 * room).contains(&v));
        // The inside keeps its numbers.
        for number in [face::BELT, face::BELT + 3, face::TONGUE] {
            assert!(made.faces.contains(&number), "{shape:?} {number}");
        }
        assert!(!made.faces.contains(&face::INLET));
        assert!(!made.faces.contains(&face::OUTLET));
    }
}

#[test]
fn what_cannot_be_made_is_refused_by_name() {
    let bad = |change: fn(&mut VoluteSpec)| {
        let mut spec = VoluteSpec::default();
        change(&mut spec);
        fluid(&spec).err()
    };
    let named = |name| Some(WheelError::BadValue(name));
    assert_eq!(bad(|s| s.width = 0.0), named("slit"));
    assert_eq!(bad(|s| s.base = 1.0), named("base"));
    assert_eq!(bad(|s| s.tongue = 40.0), named("tongue"));
    assert_eq!(bad(|s| s.flow_angle = 1.6), named("flow_angle"));
    let axial = WheelSpec::preset(WheelKind::AxialFan);
    let refused = VoluteSpec::default().follow(&axial);
    assert_eq!(refused, Err(WheelError::BadValue("wheel")));
}

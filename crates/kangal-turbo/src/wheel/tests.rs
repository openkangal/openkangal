// SPDX-License-Identifier: AGPL-3.0-or-later
//! Wheels of a micro turbojet, a fan and a pump, built and measured.

use super::*;
use crate::spec::{Fibres, WheelKind, WheelSpec};
use glam::{DVec2, DVec3};
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::Mesh;
use kangal_kernel::measure::solid_properties;
use kangal_kernel::tess::tessellate;
use std::f64::consts::PI;
use std::time::Instant;

fn made(name: &str, spec: &WheelSpec) -> (Built, f64) {
    let wheel = spec.wheel().unwrap();
    let outer = match &wheel.outer {
        Outer::Tip(w) => w,
        Outer::Ring(t) => &t.wall,
    };
    let t = Instant::now();
    let laid = super::build::lay_out(&wheel, outer).unwrap_or_else(|e| panic!("{name}: {e}"));
    let laying = t.elapsed();
    let points = |p: &super::patches::Patches| -> Vec<[usize; 2]> {
        p.faces.iter().map(|f| f[0].count()).collect()
    };
    println!(
        "{name}: laid out in {laying:?}, {:?}",
        laid.iter().map(points).collect::<Vec<_>>()
    );
    let t = Instant::now();
    let b = build(&wheel).unwrap_or_else(|e| panic!("{name}: {e}"));
    let built = t.elapsed();
    let t = Instant::now();
    let mesh = tessellate(&b.solid);
    let drawn = t.elapsed();
    let v = solid_properties(&b.solid).unwrap().volume;
    println!(
        "{name}: {} faces, built {built:?}, drawn {drawn:?}, {} triangles, {v:.1} mm3",
        b.solid.faces.len(),
        mesh.tris.len()
    );
    let t = Instant::now();
    let shown = draft(&spec.wheel().unwrap()).unwrap();
    println!("{name}: draft in {:?}", t.elapsed());
    let (a, c) = (reach(&shown), reach(&mesh));
    assert!((a - c).abs().max_element() < 0.2, "{name}: draft {a}, {c}");
    // Flat pieces inside the round bodies; the open feet of the blades
    // count the hub below them once more.
    assert!(shown.volume() > 0.995 * bodies(spec), "{name}");
    let mut heavy: Vec<(usize, WheelFace)> = b.faces.iter().map(|f| (0, *f)).collect();
    mesh.tris.iter().for_each(|t| heavy[t.face as usize].0 += 1);
    heavy.sort_by_key(|h| std::cmp::Reverse(h.0));
    println!("{name}: heaviest {:?}", &heavy[..4]);
    assert_eq!(b.faces.len(), b.solid.faces.len());
    assert!(b.solid.is_closed());
    (b, v)
}

/// Outer radius, front and back of a wheel.
fn reach(mesh: &Mesh) -> DVec3 {
    let at = mesh.tris.iter().flat_map(|t| t.p);
    at.map(|p| DVec3::new(p.truncate().length(), p.z, -p.z))
        .fold(DVec3::NEG_INFINITY, DVec3::max)
}

/// The volume of the turned bodies alone.
fn bodies(spec: &WheelSpec) -> f64 {
    let w = spec.wheel().unwrap();
    let mut sum = 0.0;
    let mut add = |t: &Turned| sum += solid_properties(&t.solid(0.0).unwrap().0).unwrap().volume;
    add(&w.hub);
    if let Outer::Ring(r) = &w.outer {
        add(r);
    }
    sum
}

/// The volume of a crown whose blades keep their thickness all along.
fn volume_by_camber(row: &Row) -> f64 {
    let shape = row.skin.shape();
    let [hub, tip] = shape.thickness.largest;
    let n = 60;
    let mid = |k: u32| (f64::from(k) + 0.5) / f64::from(n);
    let cells = (0..n).flat_map(|i| (0..n).map(move |j| (mid(i), mid(j))));
    let blade: f64 = cells
        .map(|(m, s)| {
            let j = shape.camber.at(m, s);
            j.dm.cross(j.ds).length() * (hub + (tip - hub) * s)
        })
        .sum();
    blade / f64::from(n * n) * row.count as f64
}

fn blades(b: &Built, face: BladeFace) -> usize {
    b.faces
        .iter()
        .filter(|f| matches!(f, WheelFace::Blade { face: g, band: Band::Blade, .. } if *g == face))
        .count()
}

#[test]
fn compressor_wheel_with_splitters_flush_with_its_rim() {
    let spec = WheelSpec::preset(WheelKind::RadialCompressor);
    let (b, v) = made("compressor", &spec);
    assert_eq!(blades(&b, BladeFace::Tip), 14);
    assert_eq!(blades(&b, BladeFace::Trailing), 14);
    let added = v - bodies(&spec);
    // The camber surfaces times their thickness, a little more for the
    // fillets and less for the noses and the gap over the tips.
    let area: f64 = spec
        .wheel()
        .unwrap()
        .rows
        .iter()
        .map(volume_by_camber)
        .sum();
    assert!((added - area).abs() < 0.06 * area, "{added} {area}");
    let sharp = WheelSpec {
        fillet: 0.0,
        ..spec.clone()
    };
    let (_, w) = made("without fillets", &sharp);
    assert!(w < v && v - w < 0.3 * added, "{w} {v}");
}

#[test]
fn turbine_wheel_and_guide_vanes() {
    let rotor = WheelSpec::preset(WheelKind::AxialTurbine);
    let (b, v) = made("turbine", &rotor);
    assert_eq!(blades(&b, BladeFace::Tip), 21);
    let added = v - bodies(&rotor);
    // 21 blades, 12.5 high, about 12 long, 1.2 thick on the average.
    assert!((2500.0..5500.0).contains(&added), "{added}");
    let vanes = WheelSpec::preset(WheelKind::GuideVanes);
    let (b, v) = made("guide vanes", &vanes);
    assert_eq!(blades(&b, BladeFace::Tip), 0);
    assert_eq!(blades(&b, BladeFace::Plus), 15);
    assert!(v > bodies(&vanes));
}

/// Vanes between the flat walls of a diffuser: prisms, so their volume is
/// the thickness along the camber times the height.
#[test]
fn diffuser_vanes_stand_on_a_flat_plate() {
    let spec = WheelSpec {
        fillet: 0.0,
        edges: [1.0, 1.0],
        nose: 1.0,
        ..WheelSpec::preset(WheelKind::Diffuser)
    };
    let (b, v) = made("diffuser", &spec);
    assert_eq!(blades(&b, BladeFace::Tip), 15);
    let plate = PI * (52.0 * 52.0 - 33.75 * 33.75) * spec.disc;
    assert!((bodies(&spec) - plate).abs() < 1e-6 * plate);
    // Two round ends take (1 - pi/4) of a square each.
    let ends = 15.0 * 2.0 * (1.0 - PI / 4.0) * 0.5 * 4.0 * spec.width;
    let vanes = volume_by_camber(&spec.wheel().unwrap().rows[0]) - ends;
    let added = v - plate;
    assert!((added - vanes).abs() < 0.02 * vanes, "{added} {vanes}");
    // A cover on the vanes.
    let covered = WheelSpec {
        ring: 2.0,
        ..WheelSpec::preset(WheelKind::Diffuser)
    };
    let (b, _) = made("covered diffuser", &covered);
    assert_eq!(blades(&b, BladeFace::Tip), 0);
}

/// The vanes behind a compressor begin where the sizing says, clear of its
/// wheel, at the angle of the flow.
#[test]
fn a_diffuser_is_sized_for_its_compressor() {
    let wheel = WheelSpec::preset(WheelKind::RadialCompressor);
    let duty = crate::Duty::preset(WheelKind::RadialCompressor);
    let stage = crate::duty::size(&duty, &wheel).unwrap().spec;
    let now = WheelSpec::preset(WheelKind::Diffuser);
    let d = crate::duty::behind(&duty, &stage, &now).unwrap().spec;
    println!("{d:#?}");
    assert!(d.front_hub > stage.back_tip && d.front_tip > d.front_hub);
    assert!((d.front_tip - 1.1 * stage.back_tip).abs() < 1e-6);
    assert!((d.width - stage.width).abs() < 1e-6);
    assert!((d.disc - stage.disc).abs() < 1e-9);
    // Seven blades and seven splitters.
    assert_eq!(d.blades, 15);
    made("sized diffuser", &d);
}

#[test]
fn fan_pump_and_radial_turbine() {
    for kind in [
        WheelKind::AxialFan,
        WheelKind::Pump,
        WheelKind::RadialTurbine,
    ] {
        let spec = WheelSpec::preset(kind);
        let (_, v) = made(&format!("{kind:?}"), &spec);
        assert!(v > bodies(&spec));
    }
}

#[test]
fn a_blade_is_the_same_whichever_way_the_wheel_turns() {
    let spec = WheelSpec {
        lean: 0.2,
        ..WheelSpec::preset(WheelKind::RadialCompressor)
    };
    let turned = WheelSpec {
        clockwise: true,
        ..spec.clone()
    };
    let (_, a) = made("one way", &spec);
    let (_, b) = made("the other", &turned);
    assert!((a - b).abs() < 1e-3 * a, "{a} {b}");
}

#[test]
fn straight_and_radial_fibres() {
    let spec = WheelSpec::preset(WheelKind::RadialCompressor);
    for fibres in [Fibres::Straight, Fibres::Radial] {
        let s = WheelSpec {
            fibres,
            ..spec.clone()
        };
        made(&format!("{fibres:?}"), &s);
    }
    // Two points of a radial blade at the same height have the same angle.
    let s = WheelSpec {
        fibres: Fibres::Radial,
        ..spec
    };
    let wheel = s.wheel().unwrap();
    let camber = &wheel.rows[0].skin.shape().camber;
    let at_height = |s: f64, z: f64| {
        let m = (0..=4000)
            .map(|k| f64::from(k) / 4000.0)
            .find(|&m| camber.at(m, s).p.z <= z)
            .unwrap();
        let p = camber.at(m, s).p;
        p.y.atan2(p.x)
    };
    let (a, b) = (at_height(0.0, 20.0), at_height(1.0, 20.0));
    assert!((a - b).abs() < 1e-3, "{a} {b}");
}

#[test]
fn the_blade_has_the_angles_and_the_thickness_asked_for() {
    let spec = WheelSpec::preset(WheelKind::RadialCompressor);
    let wheel = spec.wheel().unwrap();
    let skin = &wheel.rows[0].skin;
    let camber = &skin.shape().camber;
    for (k, s) in [0.0, 0.5, 1.0].into_iter().enumerate() {
        assert!((camber.blade_angle(0.0, s) + spec.front_angles[k]).abs() < 1e-3);
        assert!((camber.blade_angle(1.0, s) + spec.back_angles[k]).abs() < 1e-3);
    }
    use crate::blade::Station;
    let across = |s: f64| {
        let p = |sign: f64| skin.point(Station::Side { sign, way: 0.5 }, s);
        p(1.0).distance(p(-1.0))
    };
    assert!((across(0.0) - 1.4).abs() < 1e-6);
    assert!((across(1.0) - 0.7).abs() < 1e-6);
}

#[test]
fn what_does_not_fit_is_said() {
    let spec = WheelSpec::preset(WheelKind::AxialTurbine);
    let fails = |s: WheelSpec| s.wheel().and_then(|w| build(&w)).err();
    assert_eq!(
        fails(WheelSpec {
            length: 9.8,
            ..spec.clone()
        }),
        Some(WheelError::OverEdge)
    );
    assert_eq!(
        fails(WheelSpec {
            blades: 90,
            ..spec.clone()
        }),
        Some(WheelError::BladesTouch)
    );
    assert_eq!(
        fails(WheelSpec { bore: 50.0, ..spec }),
        Some(WheelError::BadValue("bore"))
    );
}

#[test]
fn the_hub_is_turned_as_drawn() {
    // A hub of an axial wheel without blades is a tube.
    let spec = WheelSpec::preset(WheelKind::AxialTurbine);
    let tube = PI * (20.2 * 20.2 - 3.0 * 3.0) * 12.0;
    assert!((bodies(&spec) - tube).abs() < 1e-6 * tube);
    let w = spec.wheel().unwrap();
    assert_eq!(w.hub.wall.line.point(0.0), DVec2::new(20.2, 12.0));
}

/// Every kind sized for its preset duty, and the sized wheel built.
#[test]
fn sized_wheels_can_be_built() {
    for kind in WheelKind::ALL {
        let spec = WheelSpec::preset(kind);
        let sized = crate::duty::size(&crate::Duty::preset(kind), &spec).unwrap();
        println!("{:#?} {:?} {:?}", sized.spec, sized.figures, sized.warnings);
        made(&format!("sized {kind:?}"), &sized.spec);
    }
}

/// The passages of all sectors, the blades and the bodies fill the flow
/// path: a sector is the turned region less its part of the blades.
#[test]
fn passages_and_blades_fill_the_flow_path() {
    for kind in WheelKind::ALL {
        let spec = WheelSpec::preset(kind);
        let wheel = spec.wheel().unwrap();
        let t = Instant::now();
        let p = passage(&wheel).unwrap_or_else(|e| panic!("{kind:?}: {e}"));
        println!(
            "passage {kind:?}: {} faces, {:?}",
            p.faces.len(),
            t.elapsed()
        );
        let volume = |s: &Solid| solid_properties(s).unwrap().volume;
        let fluid = volume(&p.solid) * f64::from(spec.blades);
        let blades = volume(&build(&wheel).unwrap().solid) - bodies(&spec);
        // The region between the lines by Pappus, in thin strips.
        let (h, c) = (&wheel.hub.wall.line, &wheel.casing);
        let n = 4000;
        let edge = |k: usize| {
            let x = f64::from(k as u32) / f64::from(n as u32);
            [h.point(x), c.point(x)]
        };
        let room: f64 = (0..n)
            .map(|k| {
                let ([a, b], [d, e]) = (edge(k), edge(k + 1));
                let tri = |p: DVec2, q: DVec2, r: DVec2| {
                    0.5 * (q - p).perp_dot(r - p) * (p.x + q.x + r.x) / 3.0
                };
                tri(a, d, e) + tri(a, e, b)
            })
            .sum::<f64>()
            .abs()
            * 2.0
            * PI;
        assert!(
            (fluid + blades - room).abs() < 2e-3 * room,
            "{kind:?}: {fluid} + {blades} against {room}"
        );
    }
}

#[test]
fn a_housing_follows_the_casing() {
    let wheel = WheelSpec::preset(WheelKind::RadialCompressor)
        .wheel()
        .unwrap();
    let c = casing(&wheel, 2.0).unwrap();
    assert!(solid_properties(&c.solid).unwrap().volume > 1000.0);
    assert!(casing(&wheel, 0.0).is_err());
}

/// A slender compressor whose splitters start where the hub is thin. The way
/// along which its hub is opened must miss the feet of the blades at every angle
/// and thickness.
#[test]
fn the_hub_is_opened_clear_of_every_foot() {
    let slender = |back: f64, thick: f64, loading: f64| WheelSpec {
        front_hub: 37.6,
        front_tip: 115.73,
        back_hub: 37.03,
        back_tip: 188.0,
        width: 8.56,
        length: 67.68,
        chords: [28.48; 2],
        blades: 7,
        splitters: 0.38,
        front_angles: [30.0f64, 52.8, 60.6].map(f64::to_radians),
        back_angles: [back, 35.0, 35.0].map(f64::to_radians),
        thickness: [thick, 1.99],
        edges: [1.0; 2],
        nose: 2.0,
        fibres: Fibres::Free,
        stacking: 1.0,
        lean: 0.0,
        loading,
        fillet: 2.28,
        bore: 0.0,
        boss: 0.0,
        disc: 7.12,
        ..WheelSpec::preset(WheelKind::RadialCompressor)
    };
    for (back, thick, loading) in [(30.0, 3.99, 0.0), (35.0, 5.0, 0.0), (35.0, 3.99, -0.4)] {
        let name = format!("back {back}, thickness {thick}, loading {loading}");
        let wheel = slender(back, thick, loading).wheel().unwrap();
        let faces = build(&wheel).unwrap_or_else(|e| panic!("{name}: {e}"));
        let sector = passage(&wheel).unwrap_or_else(|e| panic!("{name}, passage: {e}"));
        println!(
            "{name}: {} and {} faces",
            faces.faces.len(),
            sector.faces.len()
        );
    }
}

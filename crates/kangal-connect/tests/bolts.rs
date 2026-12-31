// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bolted joints against hand calculations, and what the stored model does
//! with them (docs/design/connections.md).

mod common;

use common::*;
use glam::DVec3;
use kangal_connect::{
    find, BoltEnd, ConnectionKind, ConnectionSet, Findings, Layout, Options, Origin, ProposalKind,
};
use kangal_geom::brep::Solid;
use std::f64::consts::PI;

const O: DVec3 = DVec3::ZERO;

/// An angle bracket on a base plate, M10 with a washer and a square nut:
/// base 12, foot 8, washer 2.
struct Joint {
    base: Solid,
    bracket: Solid,
    washer: Solid,
    bolt: Solid,
    nut: Solid,
}

impl Joint {
    fn new() -> Joint {
        let foot = block(v(0.0, 0.0, 12.0), v(60.0, 80.0, 8.0));
        let wall = block(v(0.0, 0.0, 12.0), v(8.0, 80.0, 50.0));
        Joint {
            base: drilled(&block(O, v(120.0, 80.0, 12.0)), 30.0, 40.0, 5.5),
            bracket: drilled(&joined(&foot, &wall), 30.0, 40.0, 5.5),
            washer: ring(5.25, 10.0, 0.0, 2.0),
            bolt: screw(5.0, 32.0, 8.0, 6.0),
            nut: drilled(
                &block(v(-8.0, -8.0, -8.0), v(16.0, 16.0, 8.0)),
                0.0,
                0.0,
                5.0,
            ),
        }
    }

    fn parts(&self) -> Vec<(&'static str, &Solid, DVec3)> {
        vec![
            ("Base", &self.base, O),
            ("Bracket", &self.bracket, O),
            ("Washer", &self.washer, v(30.0, 40.0, 20.0)),
            ("Bolt", &self.bolt, v(30.0, 40.0, 22.0)),
            ("Nut", &self.nut, v(30.0, 40.0, 0.0)),
        ]
    }
}

fn only_bolt(f: &Findings) -> &kangal_connect::Bolt {
    assert_eq!(f.bolts.len(), 1, "{f:?}");
    assert!(f.warnings.is_empty(), "{:?}", f.warnings);
    &f.bolts[0]
}

#[test]
fn a_bolted_bracket_with_a_washer() {
    let j = Joint::new();
    let f = found(&j.parts(), 0.1);
    let b = only_bolt(&f);
    assert_eq!(
        (b.body, b.nuts.as_slice(), b.end),
        (3, &[4][..], BoltEnd::Nut)
    );
    assert_eq!(b.clamped, [2, 1, 0]);
    near(b.diameter, 10.0, 1e-9);
    near(b.clamped_length, 22.0, 1e-9);
    assert!(b.axis.distance(askew().direction(DVec3::NEG_Z)) < 1e-9);
    assert!(b.origin.distance(askew().point(v(30.0, 40.0, 22.0))) < 1e-6);
    assert!(b.sure && b.open.is_none());
    // Head on washer: from the washer's hole to the head's rim. Nut on
    // base: the square less the base's hole.
    assert_eq!((b.head.len(), b.far.len()), (1, 1));
    assert_eq!((b.head[0].part, b.far[0].part), (2, 0));
    near(b.head[0].area, PI * (64.0 - 5.25 * 5.25), 1e-9);
    near(b.far[0].area, 256.0 - PI * 30.25, 1e-9);
    // The rim of the head, and the circle as large as the square nut.
    near(b.bearing[0], 8.0, 1e-6);
    near(b.bearing[1], (256.0 / PI).sqrt(), 1e-6);

    // The bolt, washer on bracket, bracket on base.
    let kinds: Vec<_> = f.proposals.iter().map(|p| (p.kind, p.area)).collect();
    assert_eq!(kinds.len(), 3, "{:?}", f.proposals);
    assert_eq!(kinds[0].0, ProposalKind::Bolted { bolt: 0 });
    let slide = kinds.iter().find(|k| k.0 == ProposalKind::Sliding).unwrap();
    near(slide.1, 4800.0 - PI * 30.25, 1e-9);
    let bond = kinds.iter().find(|k| k.0 == ProposalKind::Bonded).unwrap();
    near(bond.1, PI * (100.0 - 30.25), 1e-9);
    let why = &f.proposals[0].reason;
    assert!(
        why.contains("Washer, Bracket and Base") && why.contains("22 mm clamped"),
        "{why}"
    );
}

#[test]
fn a_screw_without_its_nut_is_no_bolt() {
    let j = Joint::new();
    let mut parts = j.parts();
    parts.pop();
    let f = found(&parts, 0.1);
    assert!(f.bolts.is_empty(), "{f:?}");
}

#[test]
fn a_screw_in_a_tapped_hole() {
    // The hole drawn with the drill size: the thread overlaps it, and that
    // is no fault.
    let block_ = cut(
        &block(v(-30.0, -30.0, 0.0), v(60.0, 60.0, 30.0)),
        &rod(v(0.0, 0.0, 10.0), 4.25, 40.0),
    );
    let plate = drilled(
        &block(v(-30.0, -30.0, 30.0), v(60.0, 60.0, 8.0)),
        0.0,
        0.0,
        5.5,
    );
    let bolt = screw(5.0, 23.0, 8.0, 6.0);
    let f = found(
        &[
            ("Block", &block_, O),
            ("Plate", &plate, O),
            ("Screw", &bolt, v(0.0, 0.0, 38.0)),
        ],
        0.1,
    );
    let b = only_bolt(&f);
    assert_eq!(b.end, BoltEnd::ThreadedHole);
    assert_eq!((b.clamped.as_slice(), b.far[0].part), (&[1][..], 0));
    near(b.clamped_length, 8.0, 1e-9);
    near(b.head[0].area, PI * (64.0 - 30.25), 1e-9);
    near(b.bearing[0], 8.0, 1e-6);
    near(b.bearing[1], 4.25, 1e-6);
    assert!(b.sure);
    assert_eq!(f.proposals.len(), 2);
    assert_eq!(f.proposals[1].kind, ProposalKind::Sliding);
}

#[test]
fn a_countersunk_screw_is_clamped_from_its_top() {
    let base = turned(&[
        (0.0, 0.0),
        (30.0, 0.0),
        (30.0, 30.0),
        (5.0, 30.0),
        (5.0, 8.0),
        (0.0, 8.0),
    ]);
    let plate = turned(&[
        (5.5, 30.0),
        (30.0, 30.0),
        (30.0, 40.0),
        (10.0, 40.0),
        (5.5, 35.5),
    ]);
    let screw = turned(&[
        (0.0, 10.0),
        (5.0, 10.0),
        (5.0, 35.0),
        (10.0, 40.0),
        (0.0, 40.0),
    ]);
    let f = found(
        &[
            ("Base", &base, O),
            ("Plate", &plate, O),
            ("Screw", &screw, O),
        ],
        0.1,
    );
    let b = only_bolt(&f);
    assert_eq!((b.body, b.end), (2, BoltEnd::ThreadedHole));
    near(b.clamped_length, 10.0, 1e-6);
    near(b.diameter, 10.0, 1e-9);
    // The cone from radius 5.5 to 10.
    near(b.head[0].area, PI * 15.5 * 4.5 * 2f64.sqrt(), 0.02);
}

#[test]
fn a_rivet_and_a_stud() {
    let plate = drilled(
        &block(v(-20.0, -20.0, 0.0), v(40.0, 40.0, 5.0)),
        0.0,
        0.0,
        3.0,
    );
    let rivet = turned(&[
        (0.0, -4.0),
        (6.0, -4.0),
        (6.0, 0.0),
        (3.0, 0.0),
        (3.0, 10.0),
        (6.0, 10.0),
        (6.0, 14.0),
        (0.0, 14.0),
    ]);
    let up = v(0.0, 0.0, 5.0);
    let f = found(
        &[
            ("Lower", &plate, O),
            ("Upper", &plate, up),
            ("Rivet", &rivet, O),
        ],
        0.1,
    );
    let b = only_bolt(&f);
    assert_eq!((b.end, b.clamped.len()), (BoltEnd::Head, 2));
    near(b.clamped_length, 10.0, 1e-9);
    near(b.diameter, 6.0, 1e-9);
    assert_eq!(f.proposals.len(), 2, "{:?}", f.proposals);

    let stud = rod(v(0.0, 0.0, -10.0), 2.8, 30.0);
    let nut = ring(2.8, 6.0, 0.0, 5.0);
    let f = found(
        &[
            ("Lower", &plate, O),
            ("Upper", &plate, up),
            ("Stud", &stud, O),
            ("Nut.1", &nut, v(0.0, 0.0, -5.0)),
            ("Nut.2", &nut, v(0.0, 0.0, 10.0)),
        ],
        0.1,
    );
    let b = only_bolt(&f);
    assert_eq!((b.body, b.nuts.len(), b.clamped.len()), (2, 2, 2));
    near(b.clamped_length, 10.0, 1e-9);
    near(b.head[0].area, PI * (36.0 - 9.0), 1e-9);
    assert!(b.sure);
}

#[test]
fn a_bolt_circle_is_one_group_and_the_model_keeps_what_the_user_set() {
    const N: usize = 8;
    let place = |k: usize| {
        let a = std::f64::consts::TAU * k as f64 / N as f64;
        v(45.0 * a.cos(), 45.0 * a.sin(), 0.0)
    };
    let mut flange = rod(O, 60.0, 10.0);
    for k in 0..N {
        let p = place(k);
        flange = drilled(&flange, p.x, p.y, 4.5);
    }
    let bolt = screw(4.0, 28.0, 7.0, 5.0);
    let nut = ring(4.0, 7.0, -6.0, 0.0);
    let names: Vec<String> = (0..N).map(|k| format!("Bolt.{k}")).collect();
    let mut parts = vec![("Lower", &flange, O), ("Upper", &flange, v(0.0, 0.0, 10.0))];
    for (k, n) in names.iter().enumerate() {
        parts.push((n.as_str(), &bolt, place(k) + v(0.0, 0.0, 20.0)));
        parts.push(("Nut", &nut, place(k)));
    }
    let f = found(&parts, 0.1);
    assert_eq!(f.bolts.len(), N, "{f:?}");
    assert!(f.warnings.is_empty(), "{:?}", f.warnings);
    assert_eq!(f.proposals.len(), N + 1);
    near(f.proposals[N].area, PI * (3600.0 - N as f64 * 20.25), 1e-9);
    assert_eq!(f.groups.len(), 1);
    assert_eq!(f.groups[0].proposals.len(), N);
    let Layout::Circle {
        diameter, centre, ..
    } = f.groups[0].layout
    else {
        panic!("{:?}", f.groups)
    };
    near(diameter, 90.0, 1e-6);
    assert!(centre.distance(askew().point(v(0.0, 0.0, 20.0))) < 1e-6);

    // Into the model; the user sets a preload; one bolt is taken out.
    let mut set = ConnectionSet::default();
    let first = set.merge(&placed(&parts), &f);
    assert_eq!((first.added.len(), first.kept.len()), (N + 1, 0));
    assert!(set.all().iter().all(|c| c.on && c.origin == Origin::Found));
    let id = first.added[0];
    set.change(id, |c| c.settings.preload = Some(12_000.0))
        .unwrap();
    let mut fewer = placed(&parts);
    fewer.truncate(2 * N);
    let f = find(&fewer, &Options::default()).unwrap();
    let second = set.merge(&fewer, &f);
    assert!(second.added.is_empty(), "{second:?}");
    assert_eq!((second.kept.len(), second.gone.len()), (N, 1));
    let c = set.get(id).unwrap();
    assert_eq!(c.settings.preload, Some(12_000.0));
    let ConnectionKind::Bolted(data) = &c.kind else {
        panic!("{c:?}")
    };
    assert_eq!(data.fasteners, [102, 103]);
    assert_eq!(data.clamped, [101, 100]);
}

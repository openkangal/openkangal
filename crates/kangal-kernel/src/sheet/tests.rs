// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use crate::measure::solid_properties;
use crate::surface::Surface;
use std::f64::consts::{FRAC_PI_2, PI};

fn lines(pts: &[(f64, f64)]) -> Vec<Curve2> {
    let n = pts.len();
    (0..n)
        .map(|i| Curve2::Line {
            a: DVec2::new(pts[i].0, pts[i].1),
            b: DVec2::new(pts[(i + 1) % n].0, pts[(i + 1) % n].1),
        })
        .collect()
}

/// An `a` by `w` plate on the XY plane, corner at the origin.
pub(super) fn base(a: f64, w: f64, params: &SheetParams, side: MaterialSide) -> Plate {
    let curves = lines(&[(0.0, 0.0), (a, 0.0), (a, w), (0.0, w)]);
    plate_from_curves(&Plane::XY, &curves, 1e-9, params, side).unwrap()
}

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// Checks the solid and returns its volume.
pub(super) fn valid(solid: &Solid) -> f64 {
    check_solid(solid).unwrap();
    solid_properties(solid).unwrap().volume
}

pub(super) fn bounds(solid: &Solid) -> (DVec3, DVec3) {
    let lo = solid.vertices.iter().fold(DVec3::MAX, |a, &p| a.min(p));
    let hi = solid.vertices.iter().fold(DVec3::MIN, |a, &p| a.max(p));
    (lo, hi)
}

pub(super) fn bend(
    part: &SheetPart,
    edge: EdgeRef,
    height: f64,
    angle: f64,
    side: BendSide,
) -> WallOnEdge {
    wall_on_edge(part, &WallOnEdgeSpec::new(edge, height, angle, side)).unwrap()
}

/// The flat length of a strip with outside legs and bends: the legs less
/// two setbacks per bend, plus the allowances.
fn strip_length(legs: &[f64], angles: &[f64], p: &SheetParams) -> f64 {
    let (r, t, k) = (p.bend_radius, p.thickness, p.k());
    let setbacks: f64 = angles.iter().map(|a| 2.0 * (r + t) * (a / 2.0).tan()).sum();
    let allowances: f64 = angles.iter().map(|&a| bend_allowance(a, r, t, k)).sum();
    legs.iter().sum::<f64>() - setbacks + allowances
}

/// Points spread over every wall and bend of `part`, bends sampled on the
/// inner, neutral and outer fibres.
pub(super) fn samples(part: &SheetPart) -> Vec<DVec3> {
    let (t, h0) = (part.params.thickness, part.offset);
    let mut out = Vec::new();
    for wall in &part.walls {
        let pts = &wall.region.outer.points;
        let c = pts.iter().copied().sum::<DVec2>() / pts.len() as f64;
        // Towards the first corner whose way from the centre stays in the
        // material (a notch can make the outline concave).
        let line = wall.region.outer.outline();
        let holes: Vec<Vec<DVec2>> = wall.region.holes.iter().map(|h| h.outline()).collect();
        let fs = [(0.0, 0.0), (0.5, 0.3), (0.999, 1.0)];
        let Some(&corner) = pts.iter().find(|&&q| {
            fs.iter()
                .all(|(f, _)| flat::in_outline(&line, &holes, c + (q - c) * *f))
        }) else {
            continue;
        };
        for (f, z) in fs {
            let p = c + (corner - c) * f;
            out.push(wall.plane.point(p, h0 + z * t));
        }
    }
    for (i, b) in part.bends.iter().enumerate() {
        let f = part.bend_frame(i);
        for phi in [0.0, 0.3 * b.angle, 0.5 * b.angle, b.angle] {
            for r in [b.radius, b.neutral_radius(), b.radius + t] {
                for along in [0.0, 0.4 * b.length(), b.length()] {
                    out.push(f.point(phi, r, along));
                }
            }
        }
    }
    out
}

/// Every sample maps to the flat sheet and back to itself, and lands in
/// the flat solid's slab.
fn round_trips(part: &SheetPart, flat: &FlatPattern) {
    let h0 = part.offset;
    for p in samples(part) {
        let q = flat
            .to_flat(p)
            .unwrap_or_else(|| panic!("{p} is not on the sheet"));
        let z = (q - flat.plane.origin).dot(flat.plane.normal());
        assert!(z >= h0 - 1e-9 && z <= h0 + part.params.thickness + 1e-9);
        let back = flat
            .to_folded(q)
            .unwrap_or_else(|| panic!("{q} is not flat"));
        assert!(back.distance(p) < 1e-9, "{p} -> {q} -> {back}");
        let again = flat.to_flat(back).unwrap();
        assert!(again.distance(q) < 1e-9);
    }
}

#[test]
fn din_k_factor_matches_the_measured_grid() {
    let grid = [
        (0.5, 0.1, 0.150515),
        (0.5, 1.0, 0.400515),
        (0.5, 4.0, 0.5),
        (1.0, 0.5, 0.25),
        (1.0, 4.0, 0.475772),
        (2.0, 0.1, 0.0),
        (2.0, 4.0, 0.400515),
        (3.0, 0.5, 0.130720),
        (3.0, 10.0, 0.455977),
        (5.0, 4.0, std::f64::consts::LOG10_2),
        (5.0, 50.0, 0.5),
        (1.0, 0.01, 0.0),
    ];
    for (t, r, k) in grid {
        assert!((KFactor::din(r, t) - k).abs() < 1e-6, "T {t} R {r}");
    }
    assert_eq!(KFactor::Value(0.33).value(4.0, 2.0), 0.33);
    assert!((SheetParams::default().k() - 0.400515).abs() < 1e-6);
}

#[test]
fn a_plate_on_each_material_side() {
    let p = SheetParams::default();
    for (side, z0) in [
        (MaterialSide::Positive, 0.0),
        (MaterialSide::Negative, -2.0),
        (MaterialSide::Symmetric, -1.0),
    ] {
        let plate = base(40.0, 30.0, &p, side);
        assert!((valid(&plate.solid) - 2400.0).abs() < 1e-6);
        let (lo, hi) = bounds(&plate.solid);
        assert!((lo.z - z0).abs() < 1e-12 && (hi.z - z0 - 2.0).abs() < 1e-12);
        let flat = plate.part.flat_pattern().unwrap();
        assert!((valid(&flat.solid) - 2400.0).abs() < 1e-6);
    }
}

#[test]
fn an_l_bracket_unrolls_to_the_din_length() {
    // A = B = 50, T = 2, R = 4, DIN K: 95.541 mm (design note §2).
    let p = SheetParams::new(2.0, 4.0);
    let (a, b, w) = (50.0, 50.0, 30.0);
    let plate = base(a, w, &p, MaterialSide::Positive);
    let edge = plate.part.edge_at(v(a, 0.0, 0.0), v(a, w, 0.0)).unwrap();
    let r = bend(&plate.part, edge, b, FRAC_PI_2, BendSide::Positive);
    let k = KFactor::din(4.0, 2.0);
    let formula = a + b - 2.0 * (4.0 + 2.0) + FRAC_PI_2 * (4.0 + k * 2.0);
    assert!((formula - 95.541).abs() < 1e-3, "{formula}");
    assert_eq!(r.bend.k, k);
    assert!((r.bend.setback() - 6.0).abs() < 1e-12);
    assert_eq!((r.bend.parent, r.bend.child), (0, 1));
    assert!(r.bend.axis_dir.abs().distance(DVec3::Y) < 1e-12);
    assert!(
        (r.bend.axis_origin.x - 44.0).abs() < 1e-12 && (r.bend.axis_origin.z - 6.0).abs() < 1e-12
    );

    // The folded part keeps its outside dimensions.
    let (lo, hi) = bounds(&r.solid);
    assert!(lo.distance(v(0.0, 0.0, 0.0)) < 1e-9, "{lo}");
    assert!(hi.distance(v(a, w, b)) < 1e-9, "{hi}");
    let straight = 2.0 * w * (a - 6.0 + b - 6.0);
    let ring = FRAC_PI_2 / 2.0 * (6.0f64.powi(2) - 4.0f64.powi(2)) * w;
    assert!((valid(&r.solid) - straight - ring).abs() < 1e-6);

    let flat = r.part.flat_pattern().unwrap();
    let ext = flat.extent();
    assert!((ext.x - formula).abs() < 1e-9, "{} vs {formula}", ext.x);
    assert!((ext.y - w).abs() < 1e-9);
    assert!((valid(&flat.solid) - formula * w * 2.0).abs() < 1e-6);
    assert_eq!(flat.region.outer.points.len(), 4);
    round_trips(&r.part, &flat);

    // The middle of the neutral fibre lands half the allowance past the
    // base's tangent line.
    let f = r.part.bend_frame(0);
    let mid = f.point(FRAC_PI_2 / 2.0, r.bend.neutral_radius(), 10.0);
    let q = flat.to_flat(mid).unwrap();
    let expect = v(44.0 + r.bend.allowance() / 2.0, 10.0, 2.0 - 2.0 * k);
    assert!(q.distance(expect) < 1e-9, "{q} vs {expect}");
}

#[test]
fn a_u_channel_unrolls_to_its_legs_and_bends() {
    let p = SheetParams::new(1.5, 2.0);
    let (a, b, w) = (60.0, 40.0, 30.0);
    let plate = base(a, w, &p, MaterialSide::Positive);
    let right = plate.part.edge_at(v(a, 0.0, 0.0), v(a, w, 0.0)).unwrap();
    let one = bend(&plate.part, right, b, FRAC_PI_2, BendSide::Positive);
    let left = one.part.edge_at(v(0.0, w, 1.5), v(0.0, 0.0, 1.5)).unwrap();
    let two = bend(&one.part, left, b, FRAC_PI_2, BendSide::Positive);
    valid(&one.solid);
    valid(&two.solid);
    let (lo, hi) = bounds(&two.solid);
    assert!(lo.distance(v(0.0, 0.0, 0.0)) < 1e-9 && hi.distance(v(a, w, b)) < 1e-9);

    let flat = two.part.flat_pattern().unwrap();
    let expect = strip_length(&[b, a, b], &[FRAC_PI_2, FRAC_PI_2], &p);
    let ext = flat.extent();
    assert!((ext.x - expect).abs() < 1e-9, "{} vs {expect}", ext.x);
    assert!((ext.y - w).abs() < 1e-9);
    assert!((valid(&flat.solid) - expect * w * 1.5).abs() < 1e-6);
    round_trips(&two.part, &flat);
}

#[test]
fn bends_of_thirty_and_one_hundred_thirty_five_degrees() {
    let p = SheetParams::default();
    let (a, b, w) = (50.0, 40.0, 20.0);
    for deg in [30.0f64, 135.0] {
        let th = deg.to_radians();
        let plate = base(a, w, &p, MaterialSide::Positive);
        let edge = plate.part.edge_at(v(a, 0.0, 2.0), v(a, w, 2.0)).unwrap();
        let r = bend(&plate.part, edge, b, th, BendSide::Positive);
        valid(&r.solid);
        // The far end of the new wall's outer face lies `b` from the outer
        // mould line, along the wall.
        let tip = v(a, 0.0, 0.0) + v(th.cos(), 0.0, th.sin()) * b;
        assert!(
            r.solid.vertices.iter().any(|q| q.distance(tip) < 1e-9),
            "{deg}: no corner at {tip}"
        );
        let flat = r.part.flat_pattern().unwrap();
        let expect = strip_length(&[a, b], &[th], &p);
        assert!((flat.extent().x - expect).abs() < 1e-9, "{deg}");
        valid(&flat.solid);
        round_trips(&r.part, &flat);
    }
}

#[test]
fn a_downward_bend_on_a_plate_below_its_sketch() {
    let p = SheetParams::default();
    let (a, b, w) = (50.0, 30.0, 20.0);
    for side in [MaterialSide::Negative, MaterialSide::Symmetric] {
        let plate = base(a, w, &p, side);
        let z = plate.part.offset;
        let edge = plate.part.edge_at(v(a, 0.0, z), v(a, w, z)).unwrap();
        let r = bend(&plate.part, edge, b, FRAC_PI_2, BendSide::Negative);
        valid(&r.solid);
        // The outer face is the top one: the new wall's outside is flush
        // with the plate's end and reaches `b` below the top.
        let (lo, hi) = bounds(&r.solid);
        let top = z + 2.0;
        assert!(
            (hi.x - a).abs() < 1e-9 && (lo.z - (top - b)).abs() < 1e-9,
            "{lo} {hi}"
        );
        let flat = r.part.flat_pattern().unwrap();
        let expect = strip_length(&[a, b], &[FRAC_PI_2], &p);
        assert!((flat.extent().x - expect).abs() < 1e-9);
        round_trips(&r.part, &flat);
    }
}

#[test]
fn a_wall_on_the_new_wall_and_a_plate_with_a_hole() {
    // A hat-like chain: base, a wall up, a wall on its far edge turning
    // back out (a Z), on a plate with a round hole.
    let p = SheetParams::default();
    let (a, b, c, w) = (60.0, 30.0, 25.0, 40.0);
    let mut curves = lines(&[(0.0, 0.0), (a, 0.0), (a, w), (0.0, w)]);
    curves.push(Curve2::Circle {
        center: DVec2::new(20.0, 20.0),
        radius: 5.0,
    });
    let plate = plate_from_curves(&Plane::XY, &curves, 1e-9, &p, MaterialSide::Positive).unwrap();
    let edge = plate.part.edge_at(v(a, 0.0, 0.0), v(a, w, 0.0)).unwrap();
    let one = bend(&plate.part, edge, b, FRAC_PI_2, BendSide::Positive);
    let far = EdgeRef { wall: 1, edge: 1 };
    let two = bend(&one.part, far, c, FRAC_PI_2, BendSide::Negative);
    valid(&two.solid);
    // The last wall runs out along +x on top of the middle wall.
    let (_, hi) = bounds(&two.solid);
    assert!(
        (hi.z - b).abs() < 1e-9 && (hi.x - (a - 2.0 + c)).abs() < 1e-9,
        "{hi}"
    );

    let flat = two.part.flat_pattern().unwrap();
    assert_eq!(flat.region.holes.len(), 1);
    let expect = strip_length(&[a, b, c], &[FRAC_PI_2, FRAC_PI_2], &p);
    assert!((flat.extent().x - expect).abs() < 1e-9);
    let hole = PI * 25.0;
    let vol = valid(&flat.solid);
    assert!(
        (vol - 2.0 * (expect * w - hole)).abs() < 1e-3 * vol,
        "{vol}"
    );
    round_trips(&two.part, &flat);
    // The hole is not sheet.
    assert!(flat.to_flat(v(20.0, 20.0, 1.0)).is_none());
}

#[test]
fn refusals_name_the_problem() {
    let p = SheetParams::default();
    let plate = base(50.0, 30.0, &p, MaterialSide::Positive);
    let edge = plate
        .part
        .edge_at(v(50.0, 0.0, 0.0), v(50.0, 30.0, 0.0))
        .unwrap();
    let try_ = |part: &SheetPart, spec: WallOnEdgeSpec| wall_on_edge(part, &spec).unwrap_err();
    let spec = |angle| WallOnEdgeSpec::new(edge, 30.0, angle, BendSide::Positive);
    for angle in [0.0, PI, 200f64.to_radians(), -0.5, f64::NAN] {
        assert!(matches!(
            try_(&plate.part, spec(angle)),
            SheetError::BadValue(_)
        ));
    }
    assert!(matches!(
        try_(
            &plate.part,
            WallOnEdgeSpec::new(edge, 5.0, FRAC_PI_2, BendSide::Positive)
        ),
        SheetError::DoesNotFit { .. }
    ));
    assert!(matches!(
        try_(
            &plate.part,
            spec(FRAC_PI_2).with_k_factor(KFactor::Value(0.7))
        ),
        SheetError::BadValue(_)
    ));
    let bad = EdgeRef { wall: 0, edge: 9 };
    assert_eq!(
        try_(
            &plate.part,
            WallOnEdgeSpec::new(bad, 30.0, 1.0, BendSide::Positive)
        ),
        SheetError::UnknownEdge(bad)
    );
    let once = bend(&plate.part, edge, 30.0, FRAC_PI_2, BendSide::Positive);
    assert_eq!(
        try_(&once.part, spec(FRAC_PI_2)),
        SheetError::AlreadyBent(edge)
    );
    assert!(matches!(
        try_(&plate.part, spec(FRAC_PI_2).with_clearance(-1.0)),
        SheetError::BadValue(_)
    ));
    // The new wall's edge carrying the bend, and its sides.
    for e in [3, 0, 2] {
        let er = EdgeRef { wall: 1, edge: e };
        assert!(matches!(
            try_(
                &once.part,
                WallOnEdgeSpec::new(er, 30.0, FRAC_PI_2, BendSide::Positive)
            ),
            SheetError::AlreadyBent(_) | SheetError::NeighbourBent(_)
        ));
    }
    // Too short a plate for the setback.
    let short = base(5.0, 30.0, &p, MaterialSide::Positive);
    let e = short
        .part
        .edge_at(v(5.0, 0.0, 0.0), v(5.0, 30.0, 0.0))
        .unwrap();
    assert!(matches!(
        try_(
            &short.part,
            WallOnEdgeSpec::new(e, 30.0, FRAC_PI_2, BendSide::Positive)
        ),
        SheetError::DoesNotFit { .. }
    ));
    assert_eq!(
        plate_from_curves(
            &Plane::XY,
            &lines(&[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0)]),
            1e-9,
            &SheetParams::new(0.0, 4.0),
            MaterialSide::Positive
        )
        .unwrap_err(),
        SheetError::BadValue("the thickness must be greater than 0")
    );
}

#[test]
fn a_curved_edge_is_not_bent() {
    // A plate with a round end: the arc is refused, and so is the straight
    // edge next to it.
    let p = SheetParams::default();
    let mut curves = lines(&[(0.0, 20.0), (0.0, 0.0), (40.0, 0.0), (40.0, 20.0)]);
    curves.pop();
    curves.push(Curve2::Arc {
        center: DVec2::new(20.0, 20.0),
        start: DVec2::new(40.0, 20.0),
        end: DVec2::new(0.0, 20.0),
    });
    let plate = plate_from_curves(&Plane::XY, &curves, 1e-9, &p, MaterialSide::Positive).unwrap();
    let outer = &plate.part.walls[0].region.outer;
    let arc = outer
        .segs
        .iter()
        .position(|s| matches!(s, Seg::Arc { .. }))
        .unwrap();
    let arc = EdgeRef { wall: 0, edge: arc };
    let spec = |edge| WallOnEdgeSpec::new(edge, 20.0, FRAC_PI_2, BendSide::Positive);
    assert_eq!(
        wall_on_edge(&plate.part, &spec(arc)).unwrap_err(),
        SheetError::NotStraight(arc)
    );
    // A straight edge next to the arc bends: the cut-back meets the arc.
    let right = plate
        .part
        .edge_at(v(40.0, 0.0, 0.0), v(40.0, 20.0, 0.0))
        .unwrap();
    assert!(wall_on_edge(&plate.part, &spec(right)).is_ok());
    // The straight bottom edge has straight neighbours: it bends.
    let bottom = plate
        .part
        .edge_at(v(0.0, 0.0, 0.0), v(40.0, 0.0, 0.0))
        .unwrap();
    let r = wall_on_edge(&plate.part, &spec(bottom)).unwrap();
    valid(&r.solid);
    let flat = r.part.flat_pattern().unwrap();
    valid(&flat.solid);
    round_trips(&r.part, &flat);
}

/// A 100 mm plate along x, 30 mm deep, whose bottom edge (y = 0) is bent
/// 90° with T = 1, R = 1: the support is cut back to y = 2. `top` is the
/// rest of the profile from (100, 30) round to (0, 30).
fn cut_back_case(top: Vec<Curve2>) -> Result<WallOnEdge, SheetError> {
    let p = SheetParams::new(1.0, 1.0);
    let mut curves = lines(&[(0.0, 30.0), (0.0, 0.0), (100.0, 0.0), (100.0, 30.0)]);
    curves.pop();
    curves.extend(top);
    let plate = plate_from_curves(&Plane::XY, &curves, 1e-9, &p, MaterialSide::Positive).unwrap();
    let edge = plate
        .part
        .edge_at(v(0.0, 0.0, 0.0), v(100.0, 0.0, 0.0))
        .unwrap();
    wall_on_edge(
        &plate.part,
        &WallOnEdgeSpec::new(edge, 20.0, FRAC_PI_2, BendSide::Positive),
    )
}

fn polyline(pts: &[(f64, f64)]) -> Vec<Curve2> {
    pts.windows(2)
        .map(|w| Curve2::Line {
            a: DVec2::new(w[0].0, w[0].1),
            b: DVec2::new(w[1].0, w[1].1),
        })
        .collect()
}

/// The strip test compares distances with `LINEAR`, whatever the length of the
/// edge, and finds an arc that dips into the strip between its corners.
#[test]
fn material_reaching_the_cut_back_strip_is_refused() {
    let misfit = |r: Result<WallOnEdge, SheetError>| {
        matches!(
            r,
            Err(SheetError::DoesNotFit {
                what: "material lies where the wall is cut back for the bend",
                ..
            })
        )
    };
    // A V notch whose tip lies half a tolerance above the cut line.
    let tip = 2.0 + 0.5 * LINEAR;
    let v_notch = polyline(&[
        (100.0, 30.0),
        (60.0, 30.0),
        (50.0, tip),
        (40.0, 30.0),
        (0.0, 30.0),
    ]);
    assert!(misfit(cut_back_case(v_notch)));
    // A slot from the top ending in an arc: its corners stay 0.5 above the
    // cut line, the arc dips to y = 1, inside the strip.
    let (h, half) = (2.5, 10.0);
    let c = (half * half - 1.5 * 1.5) / (2.0 * 1.5); // r - c = 1.5, r² - c² = half²
    let mut slot = polyline(&[(100.0, 30.0), (60.0, 30.0), (60.0, h)]);
    slot.push(Curve2::Arc {
        center: DVec2::new(50.0, h + c),
        start: DVec2::new(40.0, h),
        end: DVec2::new(60.0, h),
    });
    slot.extend(polyline(&[(40.0, h), (40.0, 30.0), (0.0, 30.0)]));
    assert!(misfit(cut_back_case(slot)));
    // The same slot ending 2 mm higher clears the strip and bends.
    let h = 4.5;
    let mut clear = polyline(&[(100.0, 30.0), (60.0, 30.0), (60.0, h)]);
    clear.push(Curve2::Arc {
        center: DVec2::new(50.0, h + c),
        start: DVec2::new(40.0, h),
        end: DVec2::new(60.0, h),
    });
    clear.extend(polyline(&[(40.0, h), (40.0, 30.0), (0.0, 30.0)]));
    let r = cut_back_case(clear).unwrap();
    valid(&r.solid);
}

/// The records' fields are public; a bend naming a missing wall or edge is an
/// error in `solid` and `flat_pattern`, no panic.
#[test]
fn bad_record_indices_are_errors() {
    let p = SheetParams::default();
    let plate = base(50.0, 30.0, &p, MaterialSide::Positive);
    let edge = plate
        .part
        .edge_at(v(50.0, 0.0, 0.0), v(50.0, 30.0, 0.0))
        .unwrap();
    let once = bend(&plate.part, edge, 30.0, FRAC_PI_2, BendSide::Positive);
    assert!(once.part.validate().is_ok());
    let mut bad = once.part.clone();
    bad.bends[0].child = 7;
    assert_eq!(bad.solid().unwrap_err(), SheetError::UnknownWall(7));
    assert_eq!(bad.flat_pattern().unwrap_err(), SheetError::UnknownWall(7));
    let mut bad = once.part.clone();
    bad.bends[0].edge = 40;
    assert_eq!(
        bad.solid().unwrap_err(),
        SheetError::UnknownEdge(EdgeRef { wall: 0, edge: 40 })
    );
    let mut bad = once.part.clone();
    bad.walls[0].region.outer.segs.pop();
    assert!(matches!(bad.solid().unwrap_err(), SheetError::BadValue(_)));
    assert_eq!(bad.edge_at(v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.0)), None);
    let spec = WallOnEdgeSpec::new(edge, 30.0, FRAC_PI_2, BendSide::Positive);
    assert!(matches!(
        wall_on_edge(&bad, &spec).unwrap_err(),
        SheetError::BadValue(_)
    ));
    let mut bad = once.part.clone();
    bad.walls.clear();
    assert_eq!(bad.solid().unwrap_err(), SheetError::UnknownWall(0));
}

/// Two flanges on the prongs of a fork stand in one plane, so the plane alone
/// does not name their faces; the kernel tells them apart by a point inside the
/// face.
#[test]
fn coplanar_walls_are_told_apart() {
    let p = SheetParams::default();
    let fork = lines(&[
        (0.0, 0.0),
        (50.0, 0.0),
        (50.0, 30.0),
        (35.0, 30.0),
        (35.0, 10.0),
        (15.0, 10.0),
        (15.0, 30.0),
        (0.0, 30.0),
    ]);
    let plate = plate_from_curves(&Plane::XY, &fork, 1e-9, &p, MaterialSide::Positive).unwrap();
    let right = plate
        .part
        .edge_at(v(50.0, 30.0, 0.0), v(35.0, 30.0, 0.0))
        .unwrap();
    let one = bend(&plate.part, right, 20.0, FRAC_PI_2, BendSide::Positive);
    let left = one
        .part
        .edge_at(v(15.0, 30.0, 0.0), v(0.0, 30.0, 0.0))
        .unwrap();
    let two = bend(&one.part, left, 20.0, FRAC_PI_2, BendSide::Positive);
    let part = &two.part;
    let (w1, w2) = (&part.walls[1], &part.walls[2]);
    assert!(w1.plane.normal().cross(w2.plane.normal()).length() < 1e-12);
    assert!(
        (w2.plane.origin - w1.plane.origin)
            .dot(w1.plane.normal())
            .abs()
            < 1e-9
    );
    // A point inside each flange's bottom cap names that flange.
    for w in [1, 2] {
        let wall = &part.walls[w];
        let pts = &wall.region.outer.points;
        let c = pts.iter().copied().sum::<DVec2>() / pts.len() as f64;
        let at = wall.plane.point(c, part.offset);
        assert_eq!(
            part.record_at(at, wall.plane.normal()),
            Some(SheetFace::Cap {
                wall: w,
                top: false
            })
        );
    }
    // Every planar face of the folded solid lies on a record, and the two
    // flanges' caps are separate records.
    let mut caps = Vec::new();
    for f in 0..two.solid.faces.len() {
        if !matches!(two.solid.faces[f].surface, Surface::Plane(_)) {
            continue;
        }
        let r = part.planar_face_record(&two.solid, f);
        assert!(r.is_some(), "face {f}");
        if let Some(SheetFace::Cap { wall, top }) = r {
            caps.push((wall, top));
        }
    }
    for w in 0..3 {
        for top in [false, true] {
            assert!(caps.contains(&(w, top)), "{w} {top}: {caps:?}");
        }
    }
}

/// The front of a flanged plate (the base wall's side, the bend's end and
/// the flange's side, all in the plane y = 0) is three faces with the bend
/// limits between them, each on its own record. A
/// union that joins coplanar faces left one face named after the first
/// record only.
#[test]
fn coplanar_sides_of_walls_and_bends_stay_separate_faces() {
    let p = SheetParams::new(1.5, 2.0);
    let plate = base(80.0, 40.0, &p, MaterialSide::Positive);
    let right = plate
        .part
        .edge_at(v(80.0, 0.0, 0.0), v(80.0, 40.0, 0.0))
        .unwrap();
    let one = bend(&plate.part, right, 30.0, FRAC_PI_2, BendSide::Positive);
    let left = one
        .part
        .edge_at(v(0.0, 0.0, 0.0), v(0.0, 40.0, 0.0))
        .unwrap();
    let two = bend(&one.part, left, 20.0, FRAC_PI_2, BendSide::Positive);
    valid(&two.solid);
    let mut front = Vec::new();
    for f in 0..two.solid.faces.len() {
        let Surface::Plane(plane) = &two.solid.faces[f].surface else {
            continue;
        };
        if plane.normal().cross(DVec3::Y).length() < 1e-9 && plane.origin.y.abs() < 1e-9 {
            front.push(
                two.part
                    .planar_face_record(&two.solid, f)
                    .expect("a record"),
            );
        }
    }
    front.sort_by_key(|r| format!("{r:?}"));
    let mut want = vec![
        SheetFace::Side {
            wall: 0,
            ring: 0,
            edge: 0,
        },
        SheetFace::Side {
            wall: 1,
            ring: 0,
            edge: 0,
        },
        // The left edge runs from y = 40 down to y = 0 (the outer loop is
        // counter-clockwise): its bend ends there and its wall's last side
        // lies there.
        SheetFace::Side {
            wall: 2,
            ring: 0,
            edge: 2,
        },
        SheetFace::BendEnd { bend: 0, end: 0 },
        SheetFace::BendEnd { bend: 1, end: 1 },
    ];
    want.sort_by_key(|r| format!("{r:?}"));
    assert_eq!(front, want);
}

/// The straight, non-relief edge of wall `w`'s outer loop whose outward
/// normal (in the wall's plane) is `dir`.
fn edge_facing(part: &SheetPart, w: usize, dir: DVec2) -> EdgeRef {
    let outer = &part.walls[w].region.outer;
    let n = outer.points.len();
    let edge = (0..n)
        .find(|&i| {
            outer.segs[i] == Seg::Line
                && relief_of(outer.src[i]).is_none()
                && outward(outer.points[i], outer.points[(i + 1) % n]).distance(dir) < 1e-9
        })
        .unwrap_or_else(|| panic!("no edge of wall {w} faces {dir}"));
    EdgeRef { wall: w, edge }
}

/// The flat solid's volume from the records: every wall's area and every
/// strip's (allowance by length), times `T`.
fn flat_volume(part: &SheetPart) -> f64 {
    let walls: f64 = part
        .walls
        .iter()
        .map(|w| {
            w.region.outer.exact_area() - w.region.holes.iter().map(Loop::exact_area).sum::<f64>()
        })
        .sum();
    let strips: f64 = part.bends.iter().map(|b| b.allowance() * b.length()).sum();
    (walls + strips) * part.params.thickness
}

/// An electronics enclosure tray: a 120 x 80 base with a wall on every
/// edge, made in the order a user would (front, right, back, left).
fn enclosure(corner: CornerRelief, height: f64) -> Result<WallOnEdge, SheetError> {
    let p = SheetParams::new(1.5, 2.0).with_corner(corner);
    let plate = base(120.0, 80.0, &p, MaterialSide::Positive);
    let mut part = plate.part;
    let mut last = None;
    for dir in [DVec2::NEG_Y, DVec2::X, DVec2::Y, DVec2::NEG_X] {
        let edge = edge_facing(&part, 0, dir);
        let made = wall_on_edge(
            &part,
            &WallOnEdgeSpec::new(edge, height, FRAC_PI_2, BendSide::Positive),
        )?;
        part = made.part.clone();
        last = Some(made);
    }
    Ok(last.unwrap())
}

#[test]
fn clearance_and_an_inverted_side_move_the_wall_out() {
    // An L bracket, 50 x 30 base, 40 mm wall: a 1 mm clearance moves the
    // mould line 1 mm out (the support is cut back 1 mm less), an
    // inverted material side the thickness more.
    let p = SheetParams::new(2.0, 4.0);
    let (a, h, w) = (50.0, 40.0, 30.0);
    let plate = base(a, w, &p, MaterialSide::Positive);
    let edge = plate.part.edge_at(v(a, 0.0, 0.0), v(a, w, 0.0)).unwrap();
    let plain = WallOnEdgeSpec::new(edge, h, FRAC_PI_2, BendSide::Positive);
    let ba = bend_allowance(FRAC_PI_2, 4.0, 2.0, p.k());
    for (spec, shift) in [
        (plain.with_clearance(1.0), 1.0),
        (plain.inverted(true), 2.0),
        (plain.with_clearance(1.0).inverted(true), 3.0),
        // A gap wider than the setback (6 mm) grows the support.
        (plain.with_clearance(8.0), 8.0),
    ] {
        let r = wall_on_edge(&plate.part, &spec).unwrap();
        valid(&r.solid);
        let (_, hi) = bounds(&r.solid);
        assert!((hi.x - (a + shift)).abs() < 1e-9, "{shift}: {hi}");
        assert!((hi.z - h).abs() < 1e-9);
        let flat = r.part.flat_pattern().unwrap();
        let expect = (a - 6.0 + shift) + ba + (h - 6.0);
        assert!((flat.extent().x - expect).abs() < 1e-9, "{shift}");
        assert!((valid(&flat.solid) - flat_volume(&r.part)).abs() < 1e-6);
        round_trips(&r.part, &flat);
    }
    // At 120 degrees between the walls the line moves by the gap over
    // sin(60).
    let th = 60f64.to_radians();
    let r = wall_on_edge(
        &plate.part,
        &WallOnEdgeSpec::new(edge, h, th, BendSide::Positive).with_clearance(1.0),
    )
    .unwrap();
    let setback = 6.0 * (th / 2.0).tan();
    let cut = r.part.walls[0].region.outer.points[edge.edge].x;
    assert!((cut - (a - setback + 1.0 / th.sin())).abs() < 1e-9, "{cut}");
}

#[test]
fn height_types_measure_from_the_mould_lines_or_the_tangent_line() {
    let p = SheetParams::new(2.0, 4.0);
    let (a, h, w) = (50.0, 40.0, 30.0);
    let plate = base(a, w, &p, MaterialSide::Positive);
    let edge = plate.part.edge_at(v(a, 0.0, 0.0), v(a, w, 0.0)).unwrap();
    for (ty, straight) in [
        (HeightType::OuterMould, h - 6.0),
        (HeightType::InnerMould, h - 4.0),
        (HeightType::Straight, h),
    ] {
        let spec = WallOnEdgeSpec::new(edge, h, FRAC_PI_2, BendSide::Positive).with_height_type(ty);
        let r = wall_on_edge(&plate.part, &spec).unwrap();
        let wall = &r.part.walls[1].region.outer.points;
        assert!((wall[1].x - straight).abs() < 1e-9, "{ty:?}");
        let (_, hi) = bounds(&r.solid);
        assert!((hi.z - (6.0 + straight)).abs() < 1e-9, "{ty:?}");
    }
}

#[test]
fn an_enclosure_tray_with_walls_on_every_edge() {
    let h = 25.0;
    for corner in [
        CornerRelief::None,
        CornerRelief::Square(3.5),
        CornerRelief::Round(3.5),
        CornerRelief::TearDrop(2.0),
    ] {
        let tray = enclosure(corner, h).unwrap_or_else(|e| panic!("{corner:?}: {e}"));
        let part = &tray.part;
        assert_eq!((part.walls.len(), part.bends.len()), (5, 4));
        let vol = valid(&tray.solid);
        assert!(vol > 0.0);
        // The outside stays 120 x 80 x 25.
        let (lo, hi) = bounds(&tray.solid);
        assert!(lo.distance(v(0.0, 0.0, 0.0)) < 1e-9, "{corner:?} {lo}");
        assert!(hi.distance(v(120.0, 80.0, h)) < 1e-9, "{corner:?} {hi}");
        // Every bend ends at the relief: the front bend (made first) is
        // shortened at both corners, the left one (made last) too.
        let s = 3.5; // R + T
        let reach = match corner {
            CornerRelief::None => 0.0,
            CornerRelief::TearDrop(r) => r,
            CornerRelief::Square(r) | CornerRelief::Round(r) => r,
        };
        for (i, b) in part.bends.iter().enumerate() {
            let full = if i % 2 == 0 { 120.0 } else { 80.0 };
            assert!(
                (b.length() - (full - 2.0 * s - 2.0 * reach)).abs() < 1e-9,
                "{corner:?} bend {i}: {}",
                b.length()
            );
        }
        // The front wall keeps its whole length: it runs on past its bend.
        let front = &part.walls[1].region.outer.points;
        assert!((front[2].y - 120.0).abs() < 1e-9, "{front:?}");
        let flat = part.flat_pattern().unwrap();
        assert!(
            (valid(&flat.solid) - flat_volume(part)).abs() < 1e-6,
            "{corner:?}"
        );
        round_trips(part, &flat);
        // A slab per wall and per strip: the bend limits stay edges, and
        // every top face lies on one record.
        let tops: Vec<FlatRecord> = (0..flat.solid.faces.len())
            .filter(|&f| match &flat.solid.faces[f].surface {
                Surface::Plane(pl) => pl.normal().z.abs() > 0.5 && pl.origin.z > 1.0,
                _ => false,
            })
            .filter_map(|f| flat.face_record(f))
            .collect();
        assert_eq!(tops.len(), 9, "{corner:?}: {tops:?}");
        assert_eq!(flat.bend_lines().len(), 8);
        // The flat outline: the walls do not overlap in the corners.
        let ext = flat.extent();
        let ba = part.bends[0].allowance();
        let across = 120.0 - 2.0 * s + 2.0 * (ba + h - s);
        assert!((ext.x - across).abs() < 1e-9, "{corner:?} {ext}");
    }
}

#[test]
fn corner_reliefs_notch_the_base_with_their_shapes() {
    let tray = enclosure(CornerRelief::Round(3.0), 20.0).unwrap();
    let base = &tray.part.walls[0].region.outer;
    let arcs = base
        .segs
        .iter()
        .filter(
            |s| matches!(s, Seg::Arc { ccw: false, radius, .. } if (*radius - 3.0).abs() < 1e-12),
        )
        .count();
    assert_eq!(arcs, 4);
    assert!(base.src.iter().filter(|&&s| relief_of(s).is_some()).count() == 4);
    let tear = enclosure(CornerRelief::TearDrop(2.0), 20.0).unwrap();
    let base = &tear.part.walls[0].region.outer;
    // Each tear drop's circle lies in the base, beyond the corner of the
    // cut-back base (3.5, 3.5) on the diagonal.
    let centre = base.segs.iter().find_map(|s| match s {
        Seg::Arc { center, .. } if center.x < 60.0 && center.y < 40.0 => Some(*center),
        _ => None,
    });
    let c = centre.unwrap();
    assert!(c.distance(DVec2::new(5.5, 5.5)) < 1e-9, "{c}");
    // A square relief notch: three straight relief edges per corner.
    let sq = enclosure(CornerRelief::Square(2.0), 20.0).unwrap();
    let base = &sq.part.walls[0].region.outer;
    assert_eq!(
        base.src.iter().filter(|&&s| relief_of(s).is_some()).count(),
        8
    );
    assert!(base
        .points
        .iter()
        .any(|p| p.distance(DVec2::new(5.5, 5.5)) < 1e-9));
    // A relief edge cannot carry a wall.
    let i = base
        .src
        .iter()
        .position(|&s| relief_of(s).is_some())
        .unwrap();
    let err = wall_on_edge(
        &sq.part,
        &WallOnEdgeSpec::new(
            EdgeRef { wall: 0, edge: i },
            20.0,
            FRAC_PI_2,
            BendSide::Positive,
        ),
    )
    .unwrap_err();
    assert!(matches!(err, SheetError::Unsupported { .. }), "{err}");
}

#[test]
fn corners_that_cannot_be_made_are_refused() {
    // A relief longer than the edges.
    let err = enclosure(CornerRelief::Square(70.0), 20.0).unwrap_err();
    assert!(matches!(err, SheetError::DoesNotFit { .. }), "{err}");
    // Two walls leaning in over a corner (60 degrees between each wall and
    // the base) run into each other.
    let p = SheetParams::new(1.5, 2.0);
    let plate = base(100.0, 60.0, &p, MaterialSide::Positive);
    let lean = 120f64.to_radians();
    let front = edge_facing(&plate.part, 0, DVec2::NEG_Y);
    let one = wall_on_edge(
        &plate.part,
        &WallOnEdgeSpec::new(front, 30.0, lean, BendSide::Positive),
    )
    .unwrap();
    let right = edge_facing(&one.part, 0, DVec2::X);
    let err = wall_on_edge(
        &one.part,
        &WallOnEdgeSpec::new(right, 30.0, lean, BendSide::Positive),
    )
    .unwrap_err();
    assert!(matches!(err, SheetError::DoesNotFit { .. }), "{err}");
}

#[test]
fn a_bracket_on_a_non_rectangular_base_unfolds() {
    // A mounting bracket: a base with a chamfered corner, a rounded corner
    // and a slot-like hole, flanges on the two long edges and the short
    // straight edge, on oblique and square corners.
    let p = SheetParams::new(2.0, 3.0).with_corner(CornerRelief::Round(2.5));
    let mut curves = vec![
        Curve2::Line {
            a: DVec2::new(0.0, 0.0),
            b: DVec2::new(90.0, 0.0),
        },
        Curve2::Line {
            a: DVec2::new(90.0, 0.0),
            b: DVec2::new(100.0, 15.0),
        },
        Curve2::Line {
            a: DVec2::new(100.0, 15.0),
            b: DVec2::new(100.0, 50.0),
        },
        Curve2::Line {
            a: DVec2::new(100.0, 50.0),
            b: DVec2::new(10.0, 50.0),
        },
        Curve2::Arc {
            center: DVec2::new(10.0, 40.0),
            start: DVec2::new(10.0, 50.0),
            end: DVec2::new(0.0, 40.0),
        },
        Curve2::Line {
            a: DVec2::new(0.0, 40.0),
            b: DVec2::new(0.0, 0.0),
        },
    ];
    curves.push(Curve2::Circle {
        center: DVec2::new(50.0, 25.0),
        radius: 6.0,
    });
    let plate = plate_from_curves(&Plane::XY, &curves, 1e-9, &p, MaterialSide::Positive).unwrap();
    let mut part = plate.part;
    for dir in [DVec2::NEG_Y, DVec2::X, DVec2::NEG_X] {
        let edge = edge_facing(&part, 0, dir);
        let made = wall_on_edge(
            &part,
            &WallOnEdgeSpec::new(edge, 18.0, FRAC_PI_2, BendSide::Positive),
        )
        .unwrap_or_else(|e| panic!("{dir}: {e}"));
        valid(&made.solid);
        part = made.part;
    }
    let flat = part.flat_pattern().unwrap();
    assert_eq!(flat.region.holes.len(), 1);
    assert!((valid(&flat.solid) - flat_volume(&part)).abs() < 1e-3);
    round_trips(&part, &flat);
    // A flange on the chamfer edge between the front and the right
    // flanges: oblique corners on both sides. It folds, but the earlier
    // flanges run on past the corners (no mitre yet), so their flat walls
    // overlap the new one: the flat pattern is refused.
    let n = DVec2::new(15.0, -10.0).normalize();
    let chamfer = edge_facing(&part, 0, n);
    let made = wall_on_edge(
        &part,
        &WallOnEdgeSpec::new(chamfer, 12.0, FRAC_PI_2, BendSide::Positive),
    )
    .unwrap();
    valid(&made.solid);
    assert!(matches!(
        made.part.flat_pattern(),
        Err(SheetError::FlatOverlap)
    ));
}

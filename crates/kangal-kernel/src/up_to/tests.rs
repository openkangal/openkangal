// SPDX-License-Identifier: AGPL-3.0-or-later
//! Up to a curved surface: exact volumes of pockets and pads limited by a
//! cylinder, a cone and a sphere, from outside and from inside.

use super::*;
use crate::boolean::unite;
use crate::check::check_solid_deep;
use crate::measure::solid_properties;
use crate::primitive::make_box;
use crate::profile::{find_loops, regions, Curve2};
use crate::surface::{Cone, Cylinder, Sphere, Torus};
use crate::tess::tessellate_with;
use crate::testing::assert_watertight;
use std::f64::consts::{FRAC_PI_4, PI};

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// The horizontal plane at height `z` (normal +Z).
fn level(z: f64) -> Plane {
    Plane {
        origin: v(0.0, 0.0, z),
        x: DVec3::X,
        y: DVec3::Y,
    }
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Curve2> {
    let p = |x: f64, y: f64| DVec2::new(x, y);
    vec![
        Curve2::Line {
            a: p(x0, y0),
            b: p(x1, y0),
        },
        Curve2::Line {
            a: p(x1, y0),
            b: p(x1, y1),
        },
        Curve2::Line {
            a: p(x1, y1),
            b: p(x0, y1),
        },
        Curve2::Line {
            a: p(x0, y1),
            b: p(x0, y0),
        },
    ]
}

fn circle(x: f64, y: f64, r: f64) -> Curve2 {
    Curve2::Circle {
        center: DVec2::new(x, y),
        radius: r,
    }
}

struct Profile {
    plane: Plane,
    regions: Vec<Region>,
}

impl Profile {
    fn new(plane: Plane, curves: &[Curve2]) -> Profile {
        let regions = regions(&find_loops(curves, 1e-9));
        assert!(!regions.is_empty());
        Profile { plane, regions }
    }

    /// Boundary points on the plane, every loop.
    fn outline(&self) -> Vec<DVec3> {
        self.regions
            .iter()
            .flat_map(|r| std::iter::once(&r.outer).chain(&r.holes))
            .flat_map(|l| l.outline())
            .map(|p| self.plane.point(p, 0.0))
            .collect()
    }

    /// The limit of the side going along `sign · normal`, and the long tool
    /// from `back` behind the plane to the limit's far end.
    fn limited(
        &self,
        surface: &Surface,
        sign: f64,
        back: f64,
        at: Option<DVec3>,
    ) -> Result<Trimmed, UpToError> {
        let dir = self.plane.normal() * sign;
        let limit = SurfaceLimit::new(surface, self.plane.origin, dir, &self.outline(), at)?;
        let far = limit.far();
        let (h0, h1) = if sign > 0.0 {
            (-back, far)
        } else {
            (-far, back)
        };
        let tool = prism(&self.plane, &self.regions, h0, h1).0;
        limit.trim(&tool)
    }
}

fn volume(s: &Solid) -> f64 {
    solid_properties(s).expect("measurable").volume
}

/// Every property a trimmed tool must have; returns its volume.
fn valid(t: &Trimmed) -> f64 {
    let s = &t.solid;
    assert_eq!(check_solid(s), Ok(()));
    if let Err(d) = check_solid_deep(s) {
        panic!("deep check: {d:?}");
    }
    assert_eq!(t.faces.len(), s.faces.len());
    assert!(t.faces.contains(&TrimFace::Limit));
    assert!(s.is_closed());
    assert_watertight(&tessellate_with(s, 128));
    volume(s)
}

fn close(a: f64, b: f64) {
    assert!(
        (a - b).abs() <= 1e-6 * b.abs().max(1.0),
        "{a} != {b} (rel {:e})",
        (a - b).abs() / b.abs()
    );
}

fn solid_of(r: BooleanResult) -> Solid {
    match r {
        BooleanResult::Solid { solid, .. } => solid,
        BooleanResult::Empty => panic!("empty"),
    }
}

/// `∫_{−a}^{a} √(r² − x²) dx`.
fn segment(r: f64, a: f64) -> f64 {
    a * (r * r - a * a).sqrt() + r * r * (a / r).asin()
}

/// The bore of a pillow block: radius 10 along Y through the origin.
fn bore() -> Surface {
    Surface::Cylinder(Cylinder {
        frame: Frame::new(DVec3::ZERO, DVec3::Y, DVec3::X).unwrap(),
        radius: 10.0,
    })
}

#[test]
fn pocket_from_above_stops_on_a_cylinder() {
    // A 12 × 10 slot from z = 20 down onto the bore.
    let p = Profile::new(level(20.0), &rect(-6.0, -5.0, 6.0, 5.0));
    let t = p.limited(&bore(), -1.0, 0.0, None).unwrap();
    let expected = 10.0 * (20.0 * 12.0 - segment(10.0, 6.0));
    close(valid(&t), expected);
    // The pocket in a pillow block: 40 × 10 × 30 with the bore.
    let block = make_box(
        &Frame {
            origin: v(-20.0, -5.0, -15.0),
            ..Frame::WORLD
        },
        40.0,
        10.0,
        30.0,
    )
    .unwrap();
    let hole = make_cylinder(
        &Frame::new(v(0.0, -5.0, 0.0), DVec3::Y, DVec3::X).unwrap(),
        10.0,
        10.0,
    )
    .unwrap();
    let housing = solid_of(subtract(&block, &hole).unwrap());
    let pocketed = solid_of(subtract(&housing, &t.solid).unwrap());
    assert_eq!(check_solid(&pocketed), Ok(()));
    let removed = 10.0 * (15.0 * 12.0 - segment(10.0, 6.0));
    close(
        volume(&pocketed),
        40.0 * 10.0 * 30.0 - PI * 100.0 * 10.0 - removed,
    );
}

#[test]
fn pad_from_above_stops_on_a_tube() {
    // A rib pad down onto a round bar (radius 10 along Y).
    let bar = make_cylinder(
        &Frame::new(v(0.0, -5.0, 0.0), DVec3::Y, DVec3::X).unwrap(),
        10.0,
        10.0,
    )
    .unwrap();
    let p = Profile::new(level(20.0), &rect(-3.0, -5.0, 3.0, 5.0));
    let t = p.limited(&bore(), -1.0, 0.0, None).unwrap();
    let rib = 10.0 * (20.0 * 6.0 - segment(10.0, 3.0));
    close(valid(&t), rib);
    let padded = solid_of(unite(&bar, &t.solid).unwrap());
    assert_eq!(check_solid(&padded), Ok(()));
    assert_eq!(padded.lumps.len(), 1);
    close(volume(&padded), PI * 100.0 * 10.0 + rib);
}

#[test]
fn pad_from_inside_a_cylinder_stops_where_it_leaves_it() {
    // From the plane through the axis up to the cylinder, and 5 down.
    let p = Profile::new(level(0.0), &rect(-6.0, -5.0, 6.0, 5.0));
    let t = p.limited(&bore(), 1.0, 5.0, None).unwrap();
    assert!(
        SurfaceLimit::new(&bore(), DVec3::ZERO, DVec3::Z, &p.outline(), None)
            .unwrap()
            .inside()
    );
    close(valid(&t), 10.0 * (segment(10.0, 6.0) + 5.0 * 12.0));
}

#[test]
fn pocket_through_a_round_boss_stops_on_its_far_side() {
    // Up to Last through a solid cylinder: the crossing at the bottom.
    let p = Profile::new(level(20.0), &rect(-6.0, -5.0, 6.0, 5.0));
    let t = p
        .limited(&bore(), -1.0, 0.0, Some(v(0.0, 0.0, -10.0)))
        .unwrap();
    close(valid(&t), 10.0 * (20.0 * 12.0 + segment(10.0, 6.0)));
}

/// The cone around Z with apex at z = −10, opening upwards at 45°.
fn funnel() -> Surface {
    Surface::Cone(Cone {
        frame: Frame::WORLD,
        radius: 10.0,
        half_angle: FRAC_PI_4,
    })
}

#[test]
fn pocket_from_inside_a_cone() {
    // A round pocket from z = 10 down until it leaves the cone at z = ρ − 10.
    let p = Profile::new(level(10.0), &[circle(0.0, 0.0, 5.0)]);
    let t = p.limited(&funnel(), -1.0, 0.0, None).unwrap();
    close(valid(&t), 20.0 * PI * 25.0 - 2.0 * PI * 125.0 / 3.0);
}

#[test]
fn pad_from_below_onto_a_cone() {
    // A ring from z = −20 up onto the cone (outside it, below the apex).
    let p = Profile::new(
        level(-20.0),
        &[circle(0.0, 0.0, 5.0), circle(0.0, 0.0, 1.0)],
    );
    let t = p.limited(&funnel(), 1.0, 0.0, None).unwrap();
    // ∫ (ρ − 10 + 20) 2πρ dρ over [1, 5].
    let f = |r: f64| r.powi(3) / 3.0 + 5.0 * r * r;
    close(valid(&t), 2.0 * PI * (f(5.0) - f(1.0)));
}

/// The sphere of radius 10 at the origin, poles on X (away from the rays).
fn ball() -> Surface {
    Surface::Sphere(Sphere {
        frame: Frame::new(DVec3::ZERO, DVec3::X, DVec3::Y).unwrap(),
        radius: 10.0,
    })
}

/// `∫ √(100 − ρ²) dA` over the disc of radius `a`.
fn cap(a: f64) -> f64 {
    2.0 * PI / 3.0 * (1000.0 - (100.0 - a * a).powf(1.5))
}

#[test]
fn pocket_from_above_onto_a_sphere() {
    let p = Profile::new(level(20.0), &[circle(0.0, 0.0, 5.0)]);
    let t = p.limited(&ball(), -1.0, 0.0, None).unwrap();
    close(valid(&t), 20.0 * PI * 25.0 - cap(5.0));
    // Into a block holding the ball's lower part: a dome-bottomed pocket.
    let block = make_box(
        &Frame {
            origin: v(-15.0, -15.0, -12.0),
            ..Frame::WORLD
        },
        30.0,
        30.0,
        27.0,
    )
    .unwrap();
    let pocketed = solid_of(subtract(&block, &t.solid).unwrap());
    assert_eq!(check_solid(&pocketed), Ok(()));
    close(
        volume(&pocketed),
        30.0 * 30.0 * 27.0 - (15.0 * PI * 25.0 - cap(5.0)),
    );
}

#[test]
fn pad_from_the_centre_of_a_sphere() {
    let p = Profile::new(level(0.0), &[circle(0.0, 0.0, 5.0)]);
    let t = p.limited(&ball(), 1.0, 0.0, None).unwrap();
    close(valid(&t), cap(5.0));
}

#[test]
fn a_pad_onto_a_torus_is_valid() {
    let ring = Surface::Torus(Torus {
        frame: Frame::WORLD,
        major: 20.0,
        minor: 5.0,
    });
    let p = Profile::new(level(20.0), &[circle(20.0, 0.0, 2.0)]);
    let t = p.limited(&ring, -1.0, 0.0, None).unwrap();
    let vol = valid(&t);
    // Between the shortest and the longest ray.
    let shortest = 20.0 - 5.0;
    let longest = 20.0 - (25.0f64 - 4.0).sqrt();
    assert!(
        vol > PI * 4.0 * shortest && vol < PI * 4.0 * longest,
        "{vol}"
    );
}

/// Up to Last through a torus's tube (an inner round of a shell under a boss):
/// the extrusion stops where its rays leave the tube, the second crossing; a
/// profile wider than the tube is not covered.
#[test]
fn a_pocket_through_a_torus_tube_stops_where_it_leaves_it() {
    let ring = Surface::Torus(Torus {
        frame: Frame::WORLD,
        major: 20.0,
        minor: 5.0,
    });
    let p = Profile::new(level(20.0), &[circle(20.0, 0.0, 2.0)]);
    let t = p
        .limited(&ring, -1.0, 0.0, Some(v(20.0, 0.0, -5.0)))
        .unwrap();
    let vol = valid(&t);
    // Between the shortest and the longest ray, both past the centre.
    let shortest = 20.0 + (25.0f64 - 4.0).sqrt();
    let longest = 25.0;
    assert!(
        vol > PI * 4.0 * shortest && vol < PI * 4.0 * longest,
        "{vol}"
    );
    let wide = Profile::new(level(20.0), &[circle(20.0, 0.0, 6.0)]);
    assert_eq!(
        wide.limited(&ring, -1.0, 0.0, Some(v(20.0, 0.0, -5.0)))
            .err(),
        Some(UpToError::NotCovered)
    );
}

#[test]
fn refusals_are_errors_in_words() {
    // The profile on both sides of the bore: its corners outside, its
    // middle inside.
    let p = Profile::new(level(5.0), &rect(-9.0, -5.0, 9.0, 5.0));
    assert_eq!(
        p.limited(&bore(), -1.0, 0.0, None).err(),
        Some(UpToError::Crosses)
    );
    // Wider than the bore: the outer rays miss it.
    let p = Profile::new(level(20.0), &rect(-12.0, -5.0, 12.0, 5.0));
    assert_eq!(
        p.limited(&bore(), -1.0, 0.0, None).err(),
        Some(UpToError::NotCovered)
    );
    // Along the cylinder's axis.
    let side = Plane {
        origin: v(0.0, 20.0, 0.0),
        x: DVec3::Z,
        y: DVec3::X,
    };
    let p = Profile::new(side, &rect(-3.0, -3.0, 3.0, 3.0));
    assert_eq!(
        p.limited(&bore(), -1.0, 0.0, None).err(),
        Some(UpToError::Parallel)
    );
    // Planes are the caller's.
    let p = Profile::new(level(20.0), &rect(-3.0, -3.0, 3.0, 3.0));
    assert!(matches!(
        p.limited(&Surface::Plane(level(0.0)), -1.0, 0.0, None),
        Err(UpToError::Unsupported(_))
    ));
    // Away from the ball: nothing to meet.
    let p = Profile::new(level(20.0), &[circle(30.0, 0.0, 2.0)]);
    assert_eq!(
        p.limited(&ball(), -1.0, 0.0, None).err(),
        Some(UpToError::NotCovered)
    );
    // A small ball poking through the start plane inside the profile.
    let pea = Surface::Sphere(Sphere {
        frame: Frame::new(v(0.0, 0.0, 20.0), DVec3::X, DVec3::Y).unwrap(),
        radius: 1.0,
    });
    let p = Profile::new(level(20.0), &[circle(0.0, 0.0, 5.0)]);
    assert!(matches!(
        p.limited(&pea, -1.0, 0.0, None).err(),
        Some(UpToError::Crosses | UpToError::NotCovered)
    ));
}

// ---- three-way valve body ----------------

const DN: f64 = 25.0;

/// The bore of the +x port: radius Dn / 2 along X through the origin.
fn x_bore() -> Surface {
    Surface::Cylinder(Cylinder {
        frame: Frame::new(DVec3::ZERO, DVec3::X, DVec3::Y).unwrap(),
        radius: DN / 2.0,
    })
}

#[test]
fn an_equal_tee_stops_every_ray_on_the_bore() {
    // The +z bore, Dn from the +z flange face (z = 77) down Up to next onto the
    // +x bore of the same diameter. The outermost rays only touch the bore;
    // they stop there.
    let r = DN / 2.0;
    let p = Profile::new(level(77.0), &[circle(0.0, 0.0, r)]);
    let t = p.limited(&x_bore(), -1.0, 0.0, None).unwrap();
    // Above the bore's top: ∫∫ over the disc of √(r² − y²) is 8r³ / 3.
    close(valid(&t), PI * r * r * 77.0 - 8.0 * r.powi(3) / 3.0);
    // Drilled into the 70 cube with the +x bore through it.
    let cube = make_box(
        &Frame {
            origin: v(-35.0, -35.0, -35.0),
            ..Frame::WORLD
        },
        70.0,
        70.0,
        70.0,
    )
    .unwrap();
    let bore = make_cylinder(
        &Frame::new(v(-40.0, 0.0, 0.0), DVec3::X, DVec3::Y).unwrap(),
        r,
        80.0,
    )
    .unwrap();
    let body = solid_of(subtract(&cube, &bore).unwrap());
    let tee = solid_of(subtract(&body, &t.solid).unwrap());
    assert_eq!(check_solid(&tee), Ok(()));
    let drilled = PI * r * r * 35.0 - 8.0 * r.powi(3) / 3.0;
    let hand = 70.0f64.powi(3) - PI * r * r * 70.0 - drilled;
    assert!(
        (volume(&tee) - hand).abs() <= 1e-6 * hand,
        "{} vs {hand}",
        volume(&tee)
    );
}

/// The valve body with only its +x port: the 70 cube centred on the origin, the
/// port Ø(Dn + 30) x 30 and the flange Ø(Dn + 65) x 12.
fn valve() -> Solid {
    let cube = make_box(
        &Frame {
            origin: v(-35.0, -35.0, -35.0),
            ..Frame::WORLD
        },
        70.0,
        70.0,
        70.0,
    )
    .unwrap();
    let along_x = |x: f64| Frame::new(v(x, 0.0, 0.0), DVec3::X, DVec3::Y).unwrap();
    let port = make_cylinder(&along_x(35.0), (DN + 30.0) / 2.0, 30.0).unwrap();
    let flange = make_cylinder(&along_x(65.0), (DN + 65.0) / 2.0, 12.0).unwrap();
    let body = solid_of(unite(&cube, &port).unwrap());
    solid_of(unite(&body, &flange).unwrap())
}

/// What [`stop`] is asked.
fn spec(origin: DVec3, dir: DVec3, side: Side, effect: Effect, first: bool) -> StopSpec {
    StopSpec {
        origin,
        dir,
        side,
        effect,
        first,
    }
}

/// A plane 60 from the z axis at 45 degrees between x and y, its normal
/// pointing away from the cube.
fn plane_2() -> Plane {
    let c = FRAC_PI_4.cos();
    Plane {
        origin: v(60.0 * c, 60.0 * c, 0.0),
        x: v(-c, c, 0.0),
        y: DVec3::Z,
    }
}

/// The profile prism from its plane `length` along `sign · normal`, cut by
/// the box `keep` (the side of the limit plane the tool stays on). Returns
/// the tool and its faces on the limit plane, found as the faces with
/// normal `limit`.
fn cut_tool(
    p: &Profile,
    sign: f64,
    length: f64,
    keep: &Solid,
    limit: DVec3,
) -> (Solid, Vec<FaceId>) {
    let (h0, h1) = if sign > 0.0 {
        (0.0, length)
    } else {
        (-length, 0.0)
    };
    let tool = prism(&p.plane, &p.regions, h0, h1).0;
    let tool = solid_of(intersect(&tool, keep).unwrap());
    let ends = (0..tool.faces.len())
        .filter(|&f| {
            tool.faces[f]
                .plane()
                .is_some_and(|q| q.normal().dot(limit).abs() > 1.0 - 1e-9)
        })
        .collect();
    (tool, ends)
}

fn half_box(origin: DVec3, size: DVec3) -> Solid {
    make_box(
        &Frame {
            origin,
            ..Frame::WORLD
        },
        size.x,
        size.y,
        size.z,
    )
    .unwrap()
}

#[test]
fn the_flange_face_does_not_stop_the_45_degree_port() {
    // The port Ø(Dn + 30) on that plane, Pad up to next along the normal: its
    // nearest face is the back face of the +x flange (x = 65), which covers
    // only part of the profile; the rest would end on that face's plane out in
    // the air.
    let body = valve();
    let plane = plane_2();
    let p = Profile::new(plane, &[circle(0.0, 0.0, (DN + 30.0) / 2.0)]);
    let keep = half_box(v(-200.0, -200.0, -200.0), v(265.0, 400.0, 400.0));
    let (tool, ends) = cut_tool(&p, 1.0, 120.0, &keep, DVec3::X);
    assert!(!ends.is_empty());
    let n = plane.normal();
    assert_eq!(
        stop(
            &tool,
            &ends,
            &body,
            &spec(plane.origin, n, Side::Enter, Effect::Add, true)
        ),
        Ok(Stop::Partial)
    );
    // A small boss whose every ray lands on the flange's back face (it
    // starts in the air beside the port) is stopped by it.
    let c = FRAC_PI_4.cos();
    let small = Plane {
        origin: plane.origin + plane.x * -18.0 + DVec3::Z * 10.0,
        ..plane
    };
    let q = Profile::new(small, &[circle(0.0, 0.0, 1.0)]);
    let start = small.origin;
    assert!(
        start.y.hypot(start.z) > 27.5 + 1.5,
        "starts beside the port"
    );
    let landing = start + n * ((65.0 - start.x) / c);
    let rho = landing.y.hypot(landing.z);
    assert!(rho > 27.5 + 1.5 && rho < 45.0 - 1.5, "lands on the flange");
    let (tool, ends) = cut_tool(&q, 1.0, 120.0, &keep, DVec3::X);
    assert_eq!(
        stop(
            &tool,
            &ends,
            &body,
            &spec(start, n, Side::Enter, Effect::Add, true)
        ),
        Ok(Stop::Whole)
    );
}

#[test]
fn toward_the_cube_two_faces_share_the_45_degree_port() {
    // Reversed, toward the cube. The cube's +y face takes some rays, its +x
    // face and the port the others: the +y face covers only part of the
    // profile.
    let body = valve();
    let plane = plane_2();
    let p = Profile::new(plane, &[circle(0.0, 0.0, (DN + 30.0) / 2.0)]);
    let keep = half_box(v(-200.0, 35.0, -200.0), v(400.0, 200.0, 400.0));
    let (tool, ends) = cut_tool(&p, -1.0, 120.0, &keep, DVec3::Y);
    let n = -plane.normal();
    assert!(matches!(
        stop(
            &tool,
            &ends,
            &body,
            &spec(plane.origin, n, Side::Enter, Effect::Add, true)
        ),
        Ok(Stop::Partial | Stop::Earlier)
    ));
    // A small profile beyond the +y face, all of it over the cube: whole.
    let small = Plane {
        origin: plane.origin + plane.x * 20.0,
        ..plane
    };
    let q = Profile::new(small, &[circle(0.0, 0.0, 3.0)]);
    let (tool, ends) = cut_tool(&q, -1.0, 120.0, &keep, DVec3::Y);
    assert_eq!(
        stop(
            &tool,
            &ends,
            &body,
            &spec(small.origin, n, Side::Enter, Effect::Add, true)
        ),
        Ok(Stop::Whole)
    );
    // Leaving instead: the same end is where material starts, not where it
    // ends.
    assert_eq!(
        stop(
            &tool,
            &ends,
            &body,
            &spec(small.origin, n, Side::Leave, Effect::Add, false)
        ),
        Ok(Stop::Partial)
    );
}

#[test]
fn a_hole_through_a_plate_into_a_gap_stops_at_the_first_exit_only() {
    // Two plates 10 thick with a 10 gap: a hole from the top leaving the
    // first plate is stopped there; ending on the second plate's bottom it
    // left the material on its way (Up to next) though that face covers it.
    let top = half_box(v(-20.0, -20.0, 20.0), v(40.0, 40.0, 10.0));
    let bottom = half_box(v(-20.0, -20.0, 0.0), v(40.0, 40.0, 10.0));
    let plates = solid_of(unite(&top, &bottom).unwrap());
    let p = Profile::new(level(30.0), &[circle(0.0, 0.0, 3.0)]);
    let tool = |depth: f64| {
        let t = prism(&p.plane, &p.regions, -depth, 0.0);
        let ends: Vec<FaceId> = (0..t.0.faces.len())
            .filter(|&f| matches!(t.1[f], crate::prism::FaceTag::StartCap { .. }))
            .collect();
        (t.0, ends)
    };
    let (t, ends) = tool(10.0);
    let o = v(0.0, 0.0, 30.0);
    assert_eq!(
        stop(
            &t,
            &ends,
            &plates,
            &spec(o, -DVec3::Z, Side::Leave, Effect::Remove, true)
        ),
        Ok(Stop::Whole)
    );
    let (t, ends) = tool(30.0);
    assert_eq!(
        stop(
            &t,
            &ends,
            &plates,
            &spec(o, -DVec3::Z, Side::Leave, Effect::Remove, true)
        ),
        Ok(Stop::Earlier)
    );
    assert_eq!(
        stop(
            &t,
            &ends,
            &plates,
            &spec(o, -DVec3::Z, Side::Leave, Effect::Remove, false)
        ),
        Ok(Stop::Whole)
    );
    // Ending in the gap removes nothing more than the first exit does: up
    // to the last face that is all right, up to the next it is not.
    let (t, ends) = tool(15.0);
    assert_eq!(
        stop(
            &t,
            &ends,
            &plates,
            &spec(o, -DVec3::Z, Side::Leave, Effect::Remove, false)
        ),
        Ok(Stop::Whole)
    );
    assert_eq!(
        stop(
            &t,
            &ends,
            &plates,
            &spec(o, -DVec3::Z, Side::Leave, Effect::Remove, true)
        ),
        Ok(Stop::Earlier)
    );
    // Ending inside the second plate leaves a floor there.
    let (t, ends) = tool(25.0);
    assert_eq!(
        stop(
            &t,
            &ends,
            &plates,
            &spec(o, -DVec3::Z, Side::Leave, Effect::Remove, false)
        ),
        Ok(Stop::Partial)
    );
    // An oversized pocket through all: the rays beside the plates meet
    // nothing and change nothing.
    let wide = Profile::new(level(30.0), &rect(-30.0, -30.0, 30.0, 30.0));
    let t = prism(&wide.plane, &wide.regions, -30.0, 0.0);
    let ends: Vec<FaceId> = (0..t.0.faces.len())
        .filter(|&f| matches!(t.1[f], crate::prism::FaceTag::StartCap { .. }))
        .collect();
    assert_eq!(
        stop(
            &t.0,
            &ends,
            &plates,
            &spec(o, -DVec3::Z, Side::Leave, Effect::Remove, false)
        ),
        Ok(Stop::Whole)
    );
}

#[test]
fn air_runs_through_only_when_some_rays_meet_no_material() {
    // A step: block A (y < 0) nearer than block B (y > -1), overlapping in
    // y -1..0, so every ray of the profile (y -10..10) meets one of them.
    let a = half_box(v(-20.0, -20.0, 10.0), v(40.0, 20.0, 10.0));
    let b = half_box(v(-20.0, -1.0, 0.0), v(40.0, 21.0, 15.0));
    let step = solid_of(unite(&a, &b).unwrap());
    let p = Profile::new(level(40.0), &rect(-5.0, -10.0, 5.0, 10.0));
    let o = v(0.0, 0.0, 40.0);
    let long = prism(&p.plane, &p.regions, -60.0, 0.0).0;
    assert_eq!(air_through(&long, &step, o, -DVec3::Z, 60.0), Ok(false));
    // Block A alone: the rays at y > 0 pass beside it.
    assert_eq!(air_through(&long, &a, o, -DVec3::Z, 60.0), Ok(true));
}

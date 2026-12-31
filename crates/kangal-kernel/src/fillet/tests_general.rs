// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fillets and chamfers along closed chains of general edges
//! (docs/design/fillet-general.md). Every added or removed volume is
//! checked against an independent integration over the exact geometry: the
//! cross-section in the plane normal to the ball's spine (fillet) or to
//! the edge (chamfer), integrated in polar coordinates with the tube
//! formula. None of it uses the swept surface.

use super::tests::{bx, close, edge, fillets, solid_of, surfaces, v3, valid};
use super::*;
use crate::boolean::{subtract, unite};
use crate::bspline::query::integrate;
use crate::chamfer::{chamfer, ChamferError, ChamferFace, ChamferMode, ChamferSpec, Propagation};
use crate::geom::Frame;
use crate::measure::solid_properties;
use crate::primitive::make_cylinder;
use std::f64::consts::TAU;

fn exact_volume(s: &Solid) -> f64 {
    solid_properties(s).expect("measurable").volume
}

/// The general (not line, not circle) edges of `s`.
fn general_edges(s: &Solid) -> Vec<EdgeId> {
    (0..s.edges.len())
        .filter(|&e| !s.edges[e].seam && general::is_general(s, e))
        .collect()
}

/// The volume swept by a section of the plane normal to the curve `c`
/// (with first and second derivative `d1`, `d2`, parameter in [0, τ)):
/// `section(φ, q, T, u)` returns the integral over ρ of ρ·(|c'| − ρ u·T')
/// along the ray q + ρu, for unit directions u(ψ) in the plane normal to
/// the unit tangent T; it is integrated over ψ by the caller's pieces.
/// Tube formula: dV = ρ (|c'| − ρ u·dT/dφ) dρ dψ dφ.
struct Spine<'a> {
    c: &'a dyn Fn(f64) -> DVec3,
    d1: &'a dyn Fn(f64) -> DVec3,
    d2: &'a dyn Fn(f64) -> DVec3,
}

impl Spine<'_> {
    /// (point, |c'|, unit tangent, derivative of the unit tangent).
    fn frame(&self, phi: f64) -> (DVec3, f64, DVec3, DVec3) {
        let (d1, d2) = ((self.d1)(phi), (self.d2)(phi));
        let speed = d1.length();
        let t = d1 / speed;
        ((self.c)(phi), speed, t, (d2 - t * t.dot(d2)) / speed)
    }

    /// ∫ ρ (speed − ρ k) dρ from `lo` to `hi`.
    fn radial(speed: f64, k: f64, lo: f64, hi: f64) -> f64 {
        if hi <= lo {
            return 0.0;
        }
        speed * (hi * hi - lo * lo) / 2.0 - k * (hi.powi(3) - lo.powi(3)) / 3.0
    }
}

/// The smallest ρ ≥ 0 where the ray p + ρu meets the cylinder about the
/// axis through `o` along unit `d` with `radius`, from outside.
fn ray_cylinder(p: DVec3, u: DVec3, o: DVec3, d: DVec3, radius: f64) -> f64 {
    let perp = |v: DVec3| v - d * v.dot(d);
    let (p0, pu) = (perp(p - o), perp(u));
    let (a, b, c) = (pu.dot(pu), 2.0 * p0.dot(pu), p0.dot(p0) - radius * radius);
    let disc = b * b - 4.0 * a * c;
    if a < 1e-300 || disc < 0.0 {
        return f64::INFINITY;
    }
    let r = (-b - disc.sqrt()) / (2.0 * a);
    if r >= 0.0 {
        r
    } else {
        f64::INFINITY
    }
}

/// Bisection for the sign change of `f` in [a, b].
fn bisect(f: &dyn Fn(f64) -> f64, mut a: f64, mut b: f64) -> f64 {
    let fa = f(a);
    assert!(fa * f(b) <= 0.0, "no sign change");
    for _ in 0..200 {
        let m = 0.5 * (a + b);
        if (f(m) < 0.0) == (fa < 0.0) {
            a = m;
        } else {
            b = m;
        }
    }
    0.5 * (a + b)
}

// ---- Fillet: the inlet boss of a cover ----

const PLATE: f64 = 20.0;
const BOSS: f64 = 15.0;

/// The boss axis: through (0, 0, 40), leaning 30° about x; its frame.
fn boss_frame() -> Frame {
    let tilt = 30f64.to_radians();
    let d = DVec3::new(0.0, -tilt.sin(), tilt.cos());
    let o = DVec3::new(0.0, 0.0, 40.0) + d * ((10.0 - 40.0) / d.z);
    Frame::new(o, d, DVec3::X).unwrap()
}

/// A 200 × 200 × 20 plate united with a Ø30 boss whose axis leans 30°:
/// the boss meets the plate's top in one closed ellipse edge.
fn tilted_boss() -> Solid {
    let plate = bx([-100.0, -100.0, 0.0], [200.0, 200.0, PLATE]);
    let boss = make_cylinder(&boss_frame(), BOSS, 45.0).unwrap();
    solid_of(unite(&plate, &boss))
}

/// The material a concave fillet of radius `r` adds at the boss's root.
/// The ball's centre runs along the ellipse where the plane z = 20 + r
/// meets the cylinder of radius 15 + r; in the plane normal to it the
/// section is bounded by the ball's arc (ρ = r) and the first of the plate
/// and the boss the ray meets.
fn boss_root_fillet(r: f64) -> f64 {
    let f = boss_frame();
    let (o, d, e1, e2) = (f.origin, f.z, f.x, f.y);
    let big = BOSS + r;
    let h = PLATE + r;
    let radial = |phi: f64| e1 * phi.cos() + e2 * phi.sin();
    let radial_d = |phi: f64| -e1 * phi.sin() + e2 * phi.cos();
    // z(c) = h fixes the axial coordinate t(φ).
    let t = |phi: f64| (h - o.z - big * radial(phi).z) / d.z;
    let t1 = |phi: f64| -big * radial_d(phi).z / d.z;
    let t2 = |phi: f64| big * radial(phi).z / d.z;
    let c = |phi: f64| o + d * t(phi) + radial(phi) * big;
    let c1 = |phi: f64| d * t1(phi) + radial_d(phi) * big;
    let c2 = |phi: f64| d * t2(phi) - radial(phi) * big;
    let spine = Spine {
        c: &c,
        d1: &c1,
        d2: &c2,
    };
    let section = |phi: f64| {
        let (q, speed, _, dt) = spine.frame(phi);
        // From the foot on the plate (−z) to the foot on the boss.
        let ua = -DVec3::Z;
        let ub = -radial(phi);
        let alpha = ua.dot(ub).clamp(-1.0, 1.0).acos();
        let w = (ub - ua * ua.dot(ub)).normalize();
        let u = |psi: f64| ua * psi.cos() + w * psi.sin();
        let plate = |u: DVec3| {
            if u.z < 0.0 {
                (q.z - PLATE) / -u.z
            } else {
                f64::INFINITY
            }
        };
        let boss = |u: DVec3| ray_cylinder(q, u, o, d, BOSS);
        let hit = |psi: f64| {
            let u = u(psi);
            plate(u).min(boss(u))
        };
        let switch = bisect(
            &|psi| {
                let u = u(psi);
                (plate(u) - boss(u)).clamp(-1e3, 1e3)
            },
            0.0,
            alpha,
        );
        let f = |psi: f64| Spine::radial(speed, u(psi).dot(dt), r, hit(psi));
        integrate(&f, 0.0, switch, 1e-13) + integrate(&f, switch, alpha, 1e-13)
    };
    integrate(&section, 0.0, TAU, 1e-10)
}

/// The root edge (an ellipse) of the tilted boss, filleted: the result
/// is valid and adds exactly the material of the rolling ball's section.
#[test]
#[cfg_attr(not(feature = "slow-tests"), ignore = "slow: --features slow-tests")]
fn fillet_around_a_tilted_boss() {
    let s = tilted_boss();
    let root = general_edges(&s);
    assert_eq!(root.len(), 1, "one ellipse edge");
    let before = exact_volume(&s);
    for r in [2.0, 0.5] {
        let f = fillet(&s, &root, r).unwrap();
        valid(&s, &f);
        assert_eq!(fillets(&f), 1);
        let fillet_face = (0..f.faces.len())
            .find(|&k| matches!(f.faces[k], FilletFace::Fillet { .. }))
            .unwrap();
        assert!(matches!(
            f.solid.faces[fillet_face].surface,
            Surface::Sweep(_)
        ));
        let added = exact_volume(&f.solid) - before;
        let expected = boss_root_fillet(r);
        // About (1 − π/4) r² times the ellipse's length (≈ 100).
        close(added, expected, 1e-6);
    }
}

/// An outer root fillet wider than the wall of a hollow boss. The
/// bore runs 4 mm inside the root edge, within the reach of an R6 section,
/// but behind the faces the fillet never touches: the fillet is built, and
/// adds the same material as on the solid boss (whose exact integral,
/// `boss_root_fillet`, is too slow at this radius for a routine test).
#[test]
fn an_outer_root_fillet_wider_than_the_wall_of_a_hollow_boss() {
    let s = tilted_boss();
    let frame = Frame {
        origin: boss_frame().origin - boss_frame().z * 40.0,
        ..boss_frame()
    };
    let bore = make_cylinder(&frame, BOSS - 4.0, 120.0).unwrap();
    let s = solid_of(subtract(&s, &bore));
    let root: Vec<EdgeId> = general_edges(&s)
        .into_iter()
        .filter(|&e| {
            let x = s.edges[e].eval(0.5 * (s.edges[e].t0 + s.edges[e].t1));
            (x.z - PLATE).abs() < 1e-6 && x.distance(DVec3::new(0.0, 0.0, x.z)) > BOSS - 4.0
        })
        .collect();
    assert_eq!(root.len(), 1, "one root ellipse");
    let r = 6.0;
    let f = fillet(&s, &root, r).unwrap();
    assert_eq!(crate::check::check_solid_deep(&f.solid), Ok(()));
    let added = exact_volume(&f.solid) - exact_volume(&s);
    // The same fillet on the solid boss adds the same material.
    let solid = tilted_boss();
    let g = fillet(&solid, &general_edges(&solid), r).unwrap();
    close(added, exact_volume(&g.solid) - exact_volume(&solid), 1e-6);
}

/// A radius beyond what the faces allow along the chain is refused by
/// name, not built.
#[test]
fn fillet_around_a_tilted_boss_too_large() {
    let s = tilted_boss();
    let root = general_edges(&s);
    match fillet(&s, &root, 40.0) {
        Err(e) => {
            let text = e.to_string();
            assert!(
                text.contains("too large") || text.contains("does not fit"),
                "{text}"
            );
        }
        Ok(_) => panic!("a 40 mm fillet around a Ø30 boss"),
    }
}

// ---- Chamfer: the grease hole of a pillow block ----

const BORE: f64 = 20.0;
const HOLE: f64 = 2.0;
const AXIS_Z: f64 = 50.0;

/// A block with a Ø40 bore along y (axis at z = 50) and a Ø4 hole down
/// from the top into it: the hole meets the bore in a closed saddle curve.
/// With `seam_up` the bore's seam runs along its top, through the hole,
/// and splits the curve into several edges.
fn grease_hole(seam_up: bool) -> Solid {
    let block = bx([-40.0, -20.0, 20.0], [80.0, 40.0, 65.0]);
    let bore = make_cylinder(
        &Frame::new(
            DVec3::new(0.0, -30.0, AXIS_Z),
            DVec3::Y,
            if seam_up { DVec3::Z } else { DVec3::X },
        )
        .unwrap(),
        BORE,
        60.0,
    )
    .unwrap();
    let hole = make_cylinder(
        &Frame::new(DVec3::new(0.0, 0.0, 60.0), DVec3::Z, DVec3::X).unwrap(),
        HOLE,
        30.0,
    )
    .unwrap();
    solid_of(subtract(&solid_of(subtract(&block, &bore)), &hole))
}

/// The material an equal-distance chamfer of `dist` removes along the
/// saddle edge: in the plane normal to the edge at q, the chamfer joins
/// the points of the hole's and the bore's sections at distance `dist`
/// from q; the section is the material between q, those sections and the
/// chamfer line.
fn saddle_chamfer(dist: f64) -> f64 {
    saddle_chamfer_over(dist, [0.0, TAU])
}

/// [`saddle_chamfer`] over a range of the angle about the hole's axis. The
/// tube formula adds up whole sections, so the ends of the range are planes
/// normal to the edge.
fn saddle_chamfer_over(dist: f64, [from, to]: [f64; 2]) -> f64 {
    let s = |phi: f64| (BORE * BORE - (HOLE * phi.cos()).powi(2)).sqrt();
    let c = |phi: f64| v3([HOLE * phi.cos(), HOLE * phi.sin(), AXIS_Z + s(phi)]);
    let c1 = |phi: f64| {
        let (x, x1) = (HOLE * phi.cos(), -HOLE * phi.sin());
        v3([x1, HOLE * phi.cos(), -x * x1 / s(phi)])
    };
    let c2 = |phi: f64| {
        let (x, x1, x2) = (HOLE * phi.cos(), -HOLE * phi.sin(), -HOLE * phi.cos());
        let sv = s(phi);
        v3([
            x2,
            -HOLE * phi.sin(),
            -(x1 * x1 + x * x2) / sv - x * x * x1 * x1 / sv.powi(3),
        ])
    };
    let spine = Spine {
        c: &c,
        d1: &c1,
        d2: &c2,
    };
    let (zo, yo) = (DVec3::ZERO, v3([0.0, 0.0, AXIS_Z]));
    // dist² from the axis minus radius², both holes (the material is
    // outside both).
    let hole_f = |p: DVec3| p.x * p.x + p.y * p.y - HOLE * HOLE;
    let bore_f = |p: DVec3| p.x * p.x + (p.z - AXIS_Z).powi(2) - BORE * BORE;
    let section = |phi: f64| {
        let (q, speed, t, dt) = spine.frame(phi);
        let out = v3([phi.cos(), phi.sin(), 0.0]);
        // The directions into the hole's wall (up) and into the bore's
        // wall (away from the hole), normal to the edge.
        let ta = {
            let v = out.cross(t).normalize();
            if v.z > 0.0 {
                v
            } else {
                -v
            }
        };
        let tb = {
            let n = v3([q.x, 0.0, q.z - AXIS_Z]) / BORE;
            let v = n.cross(t).normalize();
            if v.dot(out) > 0.0 {
                v
            } else {
                -v
            }
        };
        // The point of a section at `dist` from q, near direction `from`
        // turning toward `to`.
        let foot = |from: DVec3, to: DVec3, f: &dyn Fn(DVec3) -> f64| {
            let m = (to - from * from.dot(to)).normalize();
            let at = |psi: f64| q + (from * psi.cos() + m * psi.sin()) * dist;
            let g = |psi: f64| f(at(psi));
            let n = 600;
            let step = 0.6 / f64::from(n);
            let (mut best, mut best_psi) = (f64::INFINITY, 0.0);
            for k in 0..n {
                let a = -0.3 + step * f64::from(k);
                if g(a) * g(a + step) <= 0.0 {
                    let psi = bisect(&g, a, a + step);
                    if psi.abs() < best {
                        (best, best_psi) = (psi.abs(), psi);
                    }
                }
            }
            assert!(best.is_finite(), "no section point at {phi}");
            at(best_psi)
        };
        let pa = foot(ta, tb, &hole_f);
        let pb = foot(tb, ta, &bore_f);
        let e1 = (pa - q) / dist;
        let e2 = ((pb - q) - e1 * e1.dot(pb - q)).normalize();
        let ang = |v: DVec3| v.dot(e2).atan2(v.dot(e1));
        let beta = ang(pb - q);
        let u = |psi: f64| e1 * psi.cos() + e2 * psi.sin();
        let nl = t.cross(pb - pa);
        let lo = |u: DVec3| {
            let root = |axis_o: DVec3, axis: DVec3| {
                let perp = |v: DVec3| v - axis * v.dot(axis);
                let (p0, pu) = (perp(q - axis_o), perp(u));
                let (a, b) = (pu.dot(pu), 2.0 * p0.dot(pu));
                if a < 1e-300 {
                    0.0
                } else {
                    (-b / a).max(0.0)
                }
            };
            root(zo, DVec3::Z).max(root(yo, DVec3::Y))
        };
        let f = |psi: f64| {
            let u = u(psi);
            let hi = (pa - q).dot(nl) / u.dot(nl);
            Spine::radial(speed, u.dot(dt), lo(u), hi)
        };
        let mut cuts = vec![0.0, beta];
        for k in [ang(ta), ang(tb)] {
            if k > 0.0 && k < beta {
                cuts.push(k);
            }
        }
        cuts.sort_by(f64::total_cmp);
        cuts.windows(2)
            .map(|w| integrate(&f, w[0], w[1], 1e-14))
            .sum::<f64>()
    };
    integrate(&section, from, to, 1e-11)
}

fn equal(d: f64) -> ChamferSpec {
    ChamferSpec {
        mode: ChamferMode::TwoLengths {
            length1: d,
            length2: d,
        },
        reference: None,
        propagation: Propagation::Tangency,
        reversed: false,
        flipped: Vec::new(),
        limits: Vec::new(),
        hold: None,
    }
}

/// The saddle edge where the grease hole meets the bore, chamfered: the
/// result is valid and removes exactly the material of the chamfer's
/// section.
#[test]
fn chamfer_where_a_hole_meets_a_bore() {
    for (seam_up, d) in [(false, 1.0), (false, 0.5), (true, 1.0)] {
        let s = grease_hole(seam_up);
        let saddle = general_edges(&s);
        assert_eq!(saddle.len() > 1, seam_up);
        let before = exact_volume(&s);
        let c = chamfer(&s, &saddle[..1], &equal(d)).unwrap();
        assert_eq!(check_solid(&c.solid), Ok(()));
        assert!(c.solid.is_closed());
        let mut chain = c.edges.clone();
        chain.sort_unstable();
        assert_eq!(chain, saddle, "the whole chain is chamfered");
        let removed = before - exact_volume(&c.solid);
        let expected = saddle_chamfer(d);
        close(removed, expected, 1e-6);
    }
}

/// Without propagation one edge of the chain is chamfered alone: from the
/// plane normal to it at its start to the one at its end, with a step face
/// in each, and the section's points at the chamfer's distance all along.
#[test]
fn chamfer_part_of_the_way_where_a_hole_meets_a_bore() {
    let s = grease_hole(true);
    let saddle = general_edges(&s);
    let d = 0.5;
    let spec = ChamferSpec {
        propagation: Propagation::Minimal,
        ..equal(d)
    };
    let mut all = 0.0;
    for &one in &saddle {
        let c = chamfer(&s, &[one], &spec).unwrap();
        assert_eq!(crate::check::check_solid_deep(&c.solid), Ok(()));
        assert_eq!(c.edges, [one], "this edge alone");
        let ends = |f: &&ChamferFace| matches!(f, ChamferFace::End { .. });
        assert_eq!(c.faces.iter().filter(ends).count(), 2);
        // The edge's range of the angle about the hole, in its direction.
        let e = &s.edges[one];
        let phi = |t: f64| {
            let p = e.eval(t);
            p.y.atan2(p.x)
        };
        let (a, m) = (phi(e.t0), phi(0.5 * (e.t0 + e.t1)));
        let half = (m - a + 0.5 * TAU).rem_euclid(TAU) - 0.5 * TAU;
        let whole = (phi(e.t1) - a).rem_euclid(TAU);
        let span = if half > 0.0 { whole } else { whole - TAU };
        let range = if span > 0.0 {
            [a, a + span]
        } else {
            [a + span, a]
        };
        let expected = saddle_chamfer_over(d, range);
        let removed = exact_volume(&s) - exact_volume(&c.solid);
        close(removed, expected, 1e-6);
        all += expected;
        // Where the chamfer leaves the two walls it is `d` from the edge.
        let face = |f: &ChamferFace| matches!(f, ChamferFace::Chamfer { .. });
        let face = c.faces.iter().position(face).unwrap();
        let mut rows = 0;
        for ce in c.solid.faces[face].loops.iter().flatten() {
            let rim = &c.solid.edges[ce.edge];
            let far: Vec<f64> = (1..8)
                .map(|k| rim.eval(rim.t0 + (rim.t1 - rim.t0) * f64::from(k) / 8.0))
                .map(|p| e.eval(e.curve.project_in(p, e.t0, e.t1)).distance(p))
                .collect();
            if far.iter().all(|x| (x - d).abs() < 1e-6) {
                rows += 1;
            }
        }
        assert_eq!(rows, 2, "one row of contacts on the hole, one on the bore");
    }
    // The pieces make up the whole.
    close(all, saddle_chamfer(d), 1e-9);
}

/// A chamfer reaching past the hole's 15 mm wall is refused.
#[test]
fn chamfer_where_a_hole_meets_a_bore_refusals() {
    let s = grease_hole(true);
    let saddle = general_edges(&s);
    match chamfer(&s, &saddle, &equal(18.0)) {
        Err(ChamferError::Unsupported { .. }) | Err(ChamferError::DoesNotFit { .. }) => {}
        Err(e) => panic!("unexpected refusal {e}"),
        Ok(_) => panic!("an 18 mm chamfer up a 15 mm hole"),
    }
}

/// The root of a tilted cone boss (a drafted boss leaning 30 deg) on a plate is
/// one closed curve where the plane cuts the cone off its axis: the closed
/// chain is swept like a cylinder's. Volume: about (1 − π/4) r² along the root,
/// a little more as the fillet's centroid lies outside the concave root.
#[test]
fn fillet_around_a_tilted_cone_boss() {
    let plate = bx([-100.0, -100.0, 0.0], [200.0, 200.0, PLATE]);
    let boss = crate::primitive::make_cone(&boss_frame(), BOSS, 10.0, 45.0).unwrap();
    let s = solid_of(unite(&plate, &boss));
    let root = general_edges(&s);
    assert_eq!(root.len(), 1, "one root edge");
    let e = &s.edges[root[0]];
    let length: f64 = (0..2000)
        .map(|k| {
            let t = |k: usize| e.t0 + (e.t1 - e.t0) * k as f64 / 2000.0;
            e.eval(t(k)).distance(e.eval(t(k + 1)))
        })
        .sum();
    let before = exact_volume(&s);
    let r = 1.5;
    let f = fillet(&s, &root, r).unwrap();
    valid(&s, &f);
    assert_eq!(fillets(&f), 1);
    let added = exact_volume(&f.solid) - before;
    let straight = (1.0 - std::f64::consts::PI / 4.0) * r * r * length;
    assert!(
        added > straight && added < straight * (1.0 + 0.5 * r / BOSS),
        "R{r}: {added} against {straight}"
    );
}

/// A chain that is open (it ends on the plate's side) is filleted up to the
/// faces closing it.
#[test]
fn an_open_general_edge_is_filleted_between_its_ends() {
    // The boss leaning out past the plate's side: its root is an open arc
    // of the ellipse ending on the plate's side face.
    let plate = bx([-100.0, -20.0, 0.0], [200.0, 40.0, PLATE]);
    let boss = make_cylinder(&boss_frame(), BOSS, 45.0).unwrap();
    let s = solid_of(unite(&plate, &boss));
    let open = general_edges(&s)
        .into_iter()
        .find(|&e| {
            let edge = &s.edges[e];
            (edge.eval(edge.t0).z - PLATE).abs() < 1e-6 && !edge.is_closed()
        })
        .expect("an open root edge");
    let f = fillet(&s, &[open], 1.0).unwrap();
    valid(&s, &f);
    assert_eq!(fillets(&f), 1);
    // The boss's seam splits the arc; both pieces are one chain.
    let length: f64 = f
        .edges
        .iter()
        .map(|&e| &s.edges[e])
        .map(|edge| {
            let t = |k: usize| edge.t0 + (edge.t1 - edge.t0) * k as f64 / 2000.0;
            (0..2000)
                .map(|k| edge.eval(t(k)).distance(edge.eval(t(k + 1))))
                .sum::<f64>()
        })
        .sum();
    let added = exact_volume(&f.solid) - exact_volume(&s);
    // The section between faces at 60 to 120 degrees, times the length.
    let area = |angle: f64| 1.0 / (angle / 2.0).tan() - (std::f64::consts::PI - angle) / 2.0;
    let (lo, hi) = (
        area(2.0 * std::f64::consts::FRAC_PI_3) * length,
        area(std::f64::consts::FRAC_PI_3) * length,
    );
    assert!(added > lo && added < hi, "{lo} {added} {hi}");
}

/// A tube joining a body across the tangent edge of its rounded top: the
/// junction loop runs over the body's cylinder and its round. Not supported;
/// the refusal says why.
#[test]
fn fillet_of_a_junction_over_tangent_faces_says_why() {
    let body = make_cylinder(&Frame::WORLD, 10.0, 20.0).unwrap();
    let top = (0..body.edges.len())
        .find(|&e| match body.edges[e].curve {
            Curve::Circle(c) => (c.center.z - 20.0).abs() < 1e-9,
            _ => false,
        })
        .unwrap();
    let body = fillet(&body, &[top], 3.0).unwrap().solid;
    let tube = Frame {
        origin: v3([0.0, 0.0, 17.0]),
        x: v3([0.0, 1.0, 0.0]),
        y: v3([0.0, 0.0, 1.0]),
        z: v3([1.0, 0.0, 0.0]),
    };
    let s = solid_of(unite(&body, &make_cylinder(&tube, 2.0, 20.0).unwrap()));
    let junction = general_edges(&s);
    assert!(!junction.is_empty());
    assert!(junction.iter().all(|&e| general::smooth_junction(&s, e)));
    let text = fillet(&s, &junction, 1.0).unwrap_err().to_string();
    assert!(text.contains("change smoothly"), "{text}");
    // A chain between two faces only is no such loop.
    let plain = solid_of(unite(
        &make_cylinder(&Frame::WORLD, 10.0, 20.0).unwrap(),
        &make_cylinder(&tube, 2.0, 20.0).unwrap(),
    ));
    assert!(general_edges(&plain)
        .iter()
        .all(|&e| !general::smooth_junction(&plain, e)));
}

// ---- Fillet: a line between a plane and a cylinder ----

const WALL: f64 = 25.0;
const HALF: f64 = 20.0;

/// A block 100 × 80 × 12 with a pocket 2 deep: x from the circle of
/// radius 25 about the z axis to 40, |y| ≤ 20. The pocket's walls are the
/// planes y = ±20 and x = 40 and the cylinder; its vertical edges at
/// (15, ±20) lie between a plane and the cylinder.
fn web_pocket() -> Solid {
    let block = bx([-40.0, -40.0, 0.0], [100.0, 80.0, 12.0]);
    let cut = bx([0.0, -HALF, 10.0], [40.0, 2.0 * HALF, 3.0]);
    let boss = make_cylinder(
        &Frame::new(DVec3::new(0.0, 0.0, 9.0), DVec3::Z, DVec3::X).unwrap(),
        WALL,
        5.0,
    )
    .unwrap();
    let cut = solid_of(subtract(&cut, &boss));
    solid_of(subtract(&block, &cut))
}

/// The vertical edges of the pocket between a plane and the cylinder.
fn plane_cylinder_edges(s: &Solid) -> Vec<EdgeId> {
    let x = (WALL * WALL - HALF * HALF).sqrt();
    [-HALF, HALF]
        .iter()
        .map(|&y| edge(s, [x, y, 10.0], [x, y, 12.0]))
        .collect()
}

/// The section a concave fillet of radius `r` adds in the corner between
/// the plane y = 20 (air below) and the circle of radius 25 (air outside),
/// by Green's theorem along the plane, the ball's arc and the circle.
fn plane_cylinder_corner(r: f64) -> f64 {
    let p = DVec2::new((WALL * WALL - HALF * HALF).sqrt(), HALF);
    // The ball: y = 20 − r, |c| = 25 + r, x > 0.
    let cy = HALF - r;
    let c = DVec2::new(((WALL + r).powi(2) - cy * cy).sqrt(), cy);
    let ta = DVec2::new(c.x, HALF);
    let tb = c * (WALL / (WALL + r));
    let arc = |centre: DVec2, rho: f64, a: DVec2, b: DVec2| {
        let (a0, a1) = ((a - centre).to_angle(), (b - centre).to_angle());
        let mut d = a1 - a0;
        if d > std::f64::consts::PI {
            d -= TAU;
        } else if d < -std::f64::consts::PI {
            d += TAU;
        }
        integrate(
            &|t: f64| {
                let th = a0 + d * t;
                let q = centre + DVec2::new(th.cos(), th.sin()) * rho;
                let dq = DVec2::new(-th.sin(), th.cos()) * rho * d;
                0.5 * q.perp_dot(dq)
            },
            0.0,
            1.0,
            1e-12,
        )
    };
    let seg = |a: DVec2, b: DVec2| 0.5 * a.perp_dot(b);
    (seg(p, ta) + arc(c, r, ta, tb) + arc(DVec2::ZERO, WALL, tb, p)).abs()
}

/// The two vertical edges between the planes and the cylinder, filleted:
/// each fillet face is a cylinder tangent to both, and the added volume is
/// the corner section times the pocket's depth.
#[test]
fn fillet_between_a_plane_and_a_cylinder() {
    let s = web_pocket();
    let edges = plane_cylinder_edges(&s);
    let before = exact_volume(&s);
    for r in [2.0, 0.5] {
        let f = fillet(&s, &edges, r).unwrap();
        valid(&s, &f);
        assert_eq!(fillets(&f), 2);
        for sf in surfaces(&f, |k| matches!(k, FilletFace::Fillet { .. })) {
            let Surface::Cylinder(cy) = sf else {
                panic!("not a cylinder: {sf:?}");
            };
            assert!((cy.radius - r).abs() < 1e-12);
        }
        let added = exact_volume(&f.solid) - before;
        close(added, 2.0 * 2.0 * plane_cylinder_corner(r), 1e-9);
    }
}

/// The section a convex fillet of radius `r` removes at the straight edge
/// of a D (the plane x = 0, the circle of radius `big`; material x > 0
/// inside the circle), by Green's theorem.
fn d_corner(big: f64, r: f64) -> f64 {
    let c = DVec2::new(r, ((big - r).powi(2) - r * r).sqrt());
    let p = DVec2::new(0.0, big);
    let (ta, tb) = (DVec2::new(0.0, c.y), c * (big / (big - r)));
    let arc = |centre: DVec2, rho: f64, a: DVec2, b: DVec2| {
        let (a0, a1) = ((a - centre).to_angle(), (b - centre).to_angle());
        let d = (a1 - a0 + std::f64::consts::PI).rem_euclid(TAU) - std::f64::consts::PI;
        integrate(
            &|t: f64| {
                let th = a0 + d * t;
                let q = centre + DVec2::new(th.cos(), th.sin()) * rho;
                0.5 * q.perp_dot(DVec2::new(-th.sin(), th.cos()) * rho * d)
            },
            0.0,
            1.0,
            1e-12,
        )
    };
    (0.5 * p.perp_dot(ta) + arc(c, r, ta, tb) + arc(DVec2::ZERO, big, tb, p)).abs()
}

/// The convex straight edges of a D (a half disc padded 3), filleted.
#[test]
fn fillet_the_straight_edges_of_a_d() {
    use super::tests::{arc, pad, seg};
    let d = pad(
        &[
            arc((0.0, 0.0), (0.0, -4.0), (0.0, 4.0)),
            seg((0.0, 4.0), (0.0, -4.0)),
        ],
        3.0,
    );
    let edges = [
        edge(&d, [0.0, 4.0, 0.0], [0.0, 4.0, 3.0]),
        edge(&d, [0.0, -4.0, 0.0], [0.0, -4.0, 3.0]),
    ];
    let before = exact_volume(&d);
    let f = fillet(&d, &edges, 0.5).unwrap();
    valid(&d, &f);
    let removed = before - exact_volume(&f.solid);
    close(removed, 2.0 * 3.0 * d_corner(4.0, 0.5), 1e-9);
}

/// A Ø16 shaft 30 long whose top end is chamfered 1, with a D-flat 2 off
/// the axis along its whole length: the flat's straight edges run from the
/// bottom face up to the chamfer's cone.
fn d_flat_shaft() -> Solid {
    let (r, h) = (8.0, 30.0);
    let shaft = make_cylinder(&Frame::WORLD, r, h).unwrap();
    let rim = super::tests::circle(&shaft, [0.0, 0.0, h], r);
    let shaft = chamfer(&shaft, &[rim], &ChamferSpec::symmetric(1.0))
        .unwrap()
        .solid;
    solid_of(subtract(
        &shaft,
        &bx([-10.0, -10.0, -1.0], [8.0, 20.0, 32.0]),
    ))
}

/// The straight edges of the D-flat (between the flat x = −2 and the
/// cylinder).
fn d_flat_edges(s: &Solid) -> Vec<EdgeId> {
    (0..s.edges.len())
        .filter(|&e| {
            let ed = &s.edges[e];
            let (p, q) = (s.vertices[ed.start], s.vertices[ed.end]);
            matches!(ed.curve, Curve::Line(_))
                && (p - q).cross(DVec3::Z).length() < 1e-9
                && (p.x + 2.0).abs() < 1e-9
                && (q.x + 2.0).abs() < 1e-9
        })
        .collect()
}

/// A D-flat edge (a line between a plane and a cylinder along its axis) ending
/// on the shaft end's chamfer cone, not on two planes: refused naming the
/// vertex.
#[test]
fn a_d_flat_edge_ending_on_a_chamfer_cone_is_refused_not_a_panic() {
    let s = d_flat_shaft();
    crate::check::check_solid(&s).expect("valid input");
    let edges = d_flat_edges(&s);
    assert_eq!(edges.len(), 2);
    for e in edges {
        match fillet(&s, &[e], 0.5) {
            Err(FilletError::UnsupportedVertex {
                vertex,
                faces,
                what,
            }) => {
                // The top end of the flat, on the chamfer's cone.
                assert!((s.vertices[vertex].z - 29.0).abs() < 1e-6);
                assert!(
                    faces
                        .iter()
                        .any(|&f| matches!(s.faces[f].surface, Surface::Cone(_))),
                    "{faces:?}"
                );
                assert!(what.contains("a plane and a cylinder"), "{what}");
            }
            other => panic!("{other:?}"),
        }
    }
}

/// A web pocket closed by two cylinders like the connecting rod's: x
/// between the circle of radius 25 about the z axis and the circle of
/// radius 17 about (70, 0), |y| ≤ 12.
fn closed_web() -> Solid {
    let block = bx([-40.0, -40.0, 0.0], [150.0, 80.0, 12.0]);
    let cut = bx([0.0, -12.0, 10.0], [70.0, 24.0, 3.0]);
    let boss = |x: f64, r: f64| {
        make_cylinder(
            &Frame::new(DVec3::new(x, 0.0, 9.0), DVec3::Z, DVec3::X).unwrap(),
            r,
            5.0,
        )
        .unwrap()
    };
    let cut = solid_of(subtract(
        &solid_of(subtract(&cut, &boss(0.0, 25.0))),
        &boss(70.0, 17.0),
    ));
    solid_of(subtract(&block, &cut))
}

/// A connecting rod's web pocket in a plain block: lines 5 inside the outline's
/// tangents of an R20 and an R12 end 150 apart, arcs R25 and R17 about the
/// ends, 2 deep.
fn rod_web() -> Solid {
    use super::tests::{arc, pad, seg};
    let nx: f64 = 8.0 / 150.0;
    let ny = (1.0 - nx * nx).sqrt();
    let meet = |up: bool, c: f64, r: f64, rr: f64| {
        let n = DVec2::new(nx, if up { ny } else { -ny });
        let base = DVec2::new(c, 0.0) + n * (r - 5.0);
        let dir = DVec2::new(-n.y, n.x);
        let dir = if (dir.x > 0.0) == (c == 0.0) {
            dir
        } else {
            -dir
        };
        let h = (r - 5.0).abs();
        let t = (rr * rr - h * h).sqrt();
        let p = base + dir * t;
        (p.x, p.y)
    };
    let (up1, dn1) = (meet(true, 0.0, 20.0, 25.0), meet(false, 0.0, 20.0, 25.0));
    let (up2, dn2) = (
        meet(true, 150.0, 12.0, 17.0),
        meet(false, 150.0, 12.0, 17.0),
    );
    let profile = [
        seg(dn1, dn2),
        arc((150.0, 0.0), up2, dn2),
        seg(up2, up1),
        arc((0.0, 0.0), dn1, up1),
    ];
    let tool = pad(&profile, 3.0);
    let tool = tool.transformed(&crate::transform::Transform::translation(DVec3::new(
        0.0, 0.0, 10.0,
    )));
    let block = bx([-30.0, -30.0, 0.0], [200.0, 60.0, 12.0]);
    solid_of(subtract(&block, &tool))
}

/// The vertical edges of a web pocket between `|y| = limit` lines and
/// its cylinders.
fn pocket_corners(s: &Solid, limit: f64) -> Vec<EdgeId> {
    (0..s.edges.len())
        .filter(|&e| {
            let ed = &s.edges[e];
            let (p, q) = (s.vertices[ed.start], s.vertices[ed.end]);
            matches!(ed.curve, Curve::Line(_))
                && (p - q).cross(DVec3::Z).length() < 1e-9
                && p.z.min(q.z) > 9.9
                && p.z.max(q.z) < 12.1
                && p.y.abs() < limit
        })
        .collect()
}

/// The floor's edges of a pocket (the plane z = 10 facing up).
fn floor_loop(s: &Solid) -> Vec<EdgeId> {
    let floor = (0..s.faces.len())
        .find(|&k| {
            matches!(&s.faces[k].surface, Surface::Plane(p)
                if (p.origin.z - 10.0).abs() < 1e-9 && p.normal().z.abs() > 0.99)
        })
        .expect("the floor");
    s.faces[floor]
        .loops
        .iter()
        .flatten()
        .map(|ce| ce.edge)
        .collect()
}

/// The usual order for a pocket closed by two bosses: the four vertical
/// corners first (plane / cylinder), then the floor's closed tangent loop
/// of lines, the corner fillets' arcs and the bosses' arcs.
#[test]
fn pocket_corners_then_its_floor() {
    let s = closed_web();
    let corners = pocket_corners(&s, 12.1);
    assert_eq!(corners.len(), 4);
    let f = fillet(&s, &corners, 2.0).unwrap();
    let v1 = valid(&s, &f);
    let s1 = f.solid;
    let floor = floor_loop(&s1);
    assert_eq!(floor.len(), 8);
    let g = fillet(&s1, &floor[..1], 0.5).unwrap();
    assert_eq!(g.edges.len(), 8, "the whole tangent loop");
    let v2 = valid(&s1, &g);
    // The floor fillet's section (1 − π/4) r² along a loop of about 140.
    let added = v2 - v1;
    assert!(added > 0.0 && added < 0.25 * 0.25 * 150.0, "{added}");
}

/// Open: the same order on the connecting rod's web pocket (lines not
/// parallel) fails in the boolean of the floor's tools ("an intersection
/// was missed"); it is refused, never built wrong.
#[test]
#[ignore = "open: boolean of the floor tools of the rod's web pocket"]
fn rod_web_corners_then_its_floor() {
    let s = rod_web();
    let f = fillet(&s, &pocket_corners(&s, 25.0), 2.0).unwrap();
    let s1 = f.solid;
    let floor = floor_loop(&s1);
    let g = fillet(&s1, &floor[..1], 0.5).unwrap();
    valid(&s1, &g);
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! What two parts do (docs/design/clash.md, "Classification" and "One
//! pair"). The distance between their boundaries comes first: it is cheap,
//! and only solids that touch, cross, or hold one another can share a
//! volume, so only those pay for the boolean intersection. What this exact
//! way does not answer, in time or at all, the triangles do (by_triangles.rs).

use super::by_triangles::{judged, Ask, Limits};
use super::one_axis::by_rounds;
use super::{Conflict, Kind, Options, Status};
use crate::build::Shape;
use crate::clash_mesh;
use crate::product::{part_of, ComponentId};
use glam::DVec3;
use kangal_kernel::boolean;
use kangal_kernel::brep::{Lump, Shell, Solid};
use kangal_kernel::geom::Mesh;
use kangal_kernel::interrupt::{self, Check};
use kangal_kernel::measure::{nets_within, solid_properties, Net};
use kangal_kernel::surface::Surface;
use kangal_kernel::tess::tessellate;
use kangal_kernel::transform::Transform;
use kangal_kernel::turned::Profile;
use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::HashSet;
use std::sync::{Arc, OnceLock};

/// Boundaries nearer than this may cross.
const TOUCHING: f64 = 1e-6;

/// A solid body of a part as the clash sees it: the exact solid and its
/// tessellation, both in the product's frame.
#[derive(Clone)]
pub(super) struct Body<'a> {
    pub(super) solid: Cow<'a, Solid>,
    pub(super) mesh: Cow<'a, Mesh>,
    /// An imported mesh: only `mesh` is there.
    pub(super) triangles_only: bool,
    /// Its box, once asked for ([`Body::extents`]).
    pub(super) held: OnceLock<Option<(DVec3, DVec3)>>,
    /// What its distance to others is measured with, once asked for
    /// ([`Body::net`]).
    pub(super) net: OnceLock<Arc<Net>>,
    /// Itself by radius and height, once asked for ([`super::one_axis`]);
    /// `None` in it: nothing of it is turned about an axis.
    pub(super) profile: OnceLock<Option<Arc<Profile>>>,
}

impl<'a> Body<'a> {
    pub(super) fn of(s: &'a Shape) -> Self {
        Body {
            solid: Cow::Borrowed(&s.solid),
            // Lent, not taken from the shape: one that stands elsewhere than its
            // form keeps its moved triangles for good once asked for them, and
            // a check asks every part of the product.
            mesh: s.mesh.lent(),
            triangles_only: s.is_mesh(),
            held: OnceLock::new(),
            net: OnceLock::new(),
            profile: OnceLock::new(),
        }
    }

    /// A body of its own, not one of a view.
    #[cfg(test)]
    pub(super) fn alone(solid: Solid) -> Body<'static> {
        Body {
            mesh: Cow::Owned(tessellate(&solid)),
            solid: Cow::Owned(solid),
            triangles_only: false,
            held: OnceLock::new(),
            net: OnceLock::new(),
            profile: OnceLock::new(),
        }
    }

    /// The box that holds it, by its faces: two large rounds that cross by
    /// less than their chords cut off have triangles, and boxes of triangles,
    /// that stand apart.
    pub(super) fn extents(&self) -> Option<(DVec3, DVec3)> {
        *self.held.get_or_init(|| {
            let drawn = self.mesh.bounds();
            let own = match self.triangles_only {
                true => None,
                false => crate::body::extents(&self.solid),
            };
            match (own, drawn) {
                (Some(a), Some(b)) => Some((a.0.min(b.0), a.1.max(b.1))),
                (own, drawn) => own.or(drawn),
            }
        })
    }

    /// What its distance to others is measured with: made for the first pair
    /// that asks and kept for the others, which it takes longer than. Not for
    /// every part beforehand: it holds more than the triangles drawn do.
    pub(super) fn net(&self) -> Arc<Net> {
        if let Some(net) = self.net.get() {
            return net.clone();
        }
        let net = Arc::new(Net::new(&self.solid));
        // One cut short is not kept.
        if !interrupt::stopped() {
            let _ = self.net.set(net.clone());
        }
        net
    }

    /// How much work its pairs are, in faces and triangles.
    pub(super) fn size(&self) -> usize {
        1 + 16 * self.solid.faces.len() + self.mesh.tris.len()
    }

    /// Moved by `t` (in the product's frame).
    pub(super) fn moved(&self, t: &Transform) -> Body<'static> {
        let mut mesh = self.mesh.as_ref().clone();
        for tri in &mut mesh.tris {
            for p in &mut tri.p {
                *p = t.point(*p);
            }
            tri.normal = t.direction(tri.normal);
        }
        Body {
            solid: Cow::Owned(self.solid.transformed(t)),
            mesh: Cow::Owned(mesh),
            triangles_only: self.triangles_only,
            held: OnceLock::new(),
            net: OnceLock::new(),
            profile: OnceLock::new(),
        }
    }
}

/// The solid bodies of part `c` in `shapes`.
pub(super) fn bodies(shapes: &[Shape], c: ComponentId) -> Vec<Body<'_>> {
    shapes
        .iter()
        .filter(|s| part_of(s.feature) == c && (is_solid(&s.solid) || s.is_mesh()))
        .map(Body::of)
        .collect()
}

fn is_solid(s: &Solid) -> bool {
    s.kind() == Some(kangal_kernel::brep::BodyKind::Solid)
}

/// The distance between two boxes (0 when they meet or overlap).
pub(super) fn box_gap(a: (DVec3, DVec3), b: (DVec3, DVec3)) -> f64 {
    let gap = (b.0 - a.1).max(a.0 - b.1).max(DVec3::ZERO);
    gap.length()
}

/// Whether the parts `a` and `b` may come within `reach`, by their boxes.
pub(super) fn near_boxes(a: &[Body], b: &[Body], reach: f64) -> bool {
    a.iter().any(|x| {
        b.iter().any(|y| match (x.extents(), y.extents()) {
            (Some(p), Some(q)) => box_gap(p, q) <= reach,
            _ => false,
        })
    })
}

/// [`near_boxes`] by the boxes of the triangles alone, which are there.
pub(super) fn near_drawn(a: &[Body], b: &[Body], reach: f64) -> bool {
    a.iter().any(|x| {
        b.iter().any(|y| match (x.mesh.bounds(), y.mesh.bounds()) {
            (Some(p), Some(q)) => box_gap(p, q) <= reach,
            _ => false,
        })
    })
}

/// How much work it is to look at two parts face by face: the triangles each
/// has where the other may be within `reach`.
// Not all they have: a long shaft and a wheel of blades are large, and meet in
// a few faces.
pub(super) fn work_of(a: &[Body], b: &[Body], reach: f64) -> usize {
    let within = |x: &Body, y: &Body| {
        let Some((lo, hi)) = y.extents() else {
            return 0;
        };
        let (lo, hi) = (lo - reach, hi + reach);
        let near = x.mesh.tris.iter().filter(|t| {
            let [p, q, r] = t.p;
            p.min(q).min(r).cmple(hi).all() && p.max(q).max(r).cmpge(lo).all()
        });
        near.count()
    };
    let pairs = a.iter().flat_map(|x| b.iter().map(move |y| (x, y)));
    pairs
        .map(|(x, y)| within(x, y).saturating_mul(within(y, x)))
        .fold(0, usize::saturating_add)
}

/// What two solids do.
pub(super) enum Met {
    /// They share a volume.
    Common {
        /// The exact solid; `None` from the triangles.
        solid: Option<Solid>,
        volume: f64,
        /// How deep the surfaces cross ([`thickness`]) where they do so
        /// deepest.
        thick: f64,
        /// The least move that takes them apart.
        depth: f64,
        /// The ends of a line through it, from the triangles.
        points: Option<(DVec3, DVec3)>,
    },
    /// Their distance, when at most the reach, with its points.
    Apart(Option<(f64, DVec3, DVec3)>),
    /// Not known: neither the exact way nor the triangles came to an end in
    /// their time. Within this distance of each other they are, if anything
    /// was found.
    Open(Option<f64>),
}

/// Twice the volume over the area: the thickness of a thin common slab or
/// ring (exact for a slab of infinite extent), how deep the surfaces
/// actually cross.
pub(super) fn thickness(volume: f64, area: f64) -> f64 {
    if area > 0.0 {
        2.0 * volume / area
    } else {
        0.0
    }
}

/// The thickness of the thickest of several separate pieces, by their
/// triangles; 0 for a single one. Of all of them together a wide thin piece
/// hides a small thick one.
fn thickest_piece(s: &Solid) -> f64 {
    if s.lumps.len() < 2 {
        return 0.0;
    }
    let mesh = tessellate(s);
    let piece = |lump: &Lump| {
        let faces = lump.shells.iter().flat_map(|k| &s.shells[*k].faces);
        let faces: HashSet<usize> = faces.copied().collect();
        let on = mesh.tris.iter();
        let on = on.filter(|t| faces.contains(&(t.face as usize)));
        let (volume, area) = on.fold((0.0, 0.0), |(v, a), t| {
            let n = (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]);
            (v + t.p[0].dot(n) / 6.0, a + n.length() / 2.0)
        });
        thickness(volume, area)
    };
    s.lumps.iter().map(piece).fold(0.0, f64::max)
}

/// A distance with its points; `None`: more than was looked for.
type Near = Option<(f64, DVec3, DVec3)>;

/// What `a` and `b` do, exactly, their distance looked for up to `reach`.
/// `None`: stopped, or the kernel refused their intersection. `measured`: their
/// distance, kept for the next try.
// The first try is cut short, mostly in the intersection; measured anew, two
// rings of blades took five seconds twice.
fn exact(a: &Body, b: &Body, reach: f64, measured: &OnceCell<Near>) -> Option<Met> {
    if interrupt::stopped() {
        return None;
    }
    let near = match measured.get() {
        Some(near) => *near,
        None => {
            let (of_a, of_b) = (a.net(), b.net());
            let sides = ((a.solid.as_ref(), &*of_a), (b.solid.as_ref(), &*of_b));
            let near = nets_within(sides.0, sides.1, reach);
            if interrupt::stopped() {
                return None;
            }
            let near = near.map(|c| (c.distance, c.a, c.b));
            *measured.get_or_init(|| near)
        }
    };
    // Boundaries apart, and neither solid in the other: nothing shared.
    if near.is_none_or(|n| n.0 > TOUCHING) && !holds(b, a) && !holds(a, b) {
        return Some(Met::Apart(near));
    }
    let shared = boolean::intersect(&a.solid, &b.solid).ok()?;
    if interrupt::stopped() {
        return None;
    }
    let common = shared.solid().and_then(|s| Some((s, solid_properties(s)?)));
    Some(match common {
        // More than a trace (touching faces share none).
        Some((s, p)) if p.volume > 1e-6 => Met::Common {
            solid: Some(s.clone()),
            volume: p.volume,
            thick: thickness(p.volume, p.area).max(thickest_piece(s)),
            depth: penetration(a, b),
            points: None,
        },
        _ => Met::Apart(near),
    })
}

/// What `a` and `b` do, and how far off its lengths may be when it was told
/// by their triangles: the exact way first, for as long as `late` lets it.
/// `None` when the operation was stopped.
pub(super) fn meet(
    a: &Body,
    b: &Body,
    limits: &Limits,
    late: Option<&Check>,
) -> Option<(Met, Option<f64>)> {
    // Two rings on one axis are told by radius and height at once.
    by_rounds(a, b, limits).or_else(|| face_by_face(a, b, limits, late))
}

/// [`meet`] without a look at radius and height.
pub(super) fn face_by_face(
    a: &Body,
    b: &Body,
    limits: &Limits,
    late: Option<&Check>,
) -> Option<(Met, Option<f64>)> {
    // Out of the time of the first try.
    let _ = interrupt::run(late.cloned(), || (a.net(), b.net()));
    let measured = OnceCell::new();
    // Left where it is once it is late, in whatever loop that is.
    let exactly = |late: Option<Check>| {
        let met = interrupt::run(late, || exact(a, b, limits.reach, &measured));
        met.map_or(Tried::Late, |m| m.map_or(Tried::Refused, Tried::Met))
    };
    let by_triangles = |known| {
        let last = judged(a, b, limits, Ask::Long, known)?;
        let off = last.off;
        let met = match last.told(limits) {
            // The exact way may have measured what it did not decide.
            Met::Open(within) => {
                let own = measured.get().and_then(|n| n.map(|n| n.0));
                Met::Open(own.or(within))
            }
            met => met,
        };
        Some((met, Some(off)))
    };
    // Most pairs are done at once. Where many free-form faces lie along each
    // other the triangles are asked before more time is spent: what they say
    // for certain, more time does not change.
    // Without a band (a distance is asked for) they are certain of nothing.
    let quick = late.filter(|_| limits.band > 0.0).and_then(|late| {
        let (quick, late) = (super::run::within(QUICK)?, late.clone());
        Some(Arc::new(move || quick() || late()) as Check)
    });
    let goes_on = quick.is_some();
    let tried = exactly(quick.or_else(|| late.cloned()));
    if interrupt::stopped() {
        return None;
    }
    match tried {
        Tried::Met(met) => return Some((met, None)),
        Tried::Late if goes_on => {}
        // More time does not help, or there was no more.
        _ => return by_triangles(None),
    }
    let soon = judged(a, b, limits, Ask::Soon, None)?;
    if soon.sure {
        return Some((soon.met, Some(soon.off)));
    }
    // The exact way has its time to itself. While the triangles took from it
    // a pair of turned parts that touch was left open: they used up all of it,
    // and it would have been done in two seconds more.
    let again = match limits.time {
        Some(time) => super::run::within(time),
        None => late.filter(|late| !late()).cloned(),
    };
    if again.is_some() {
        let tried = exactly(again);
        if interrupt::stopped() {
            return None;
        }
        if let Tried::Met(met) = tried {
            return Some((met, None));
        }
    }
    by_triangles(Some(soon))
}

/// The time of the first exact try: enough for two turned parts of some
/// hundred faces that touch.
const QUICK: std::time::Duration = std::time::Duration::from_secs(3);

/// What came of the exact way.
enum Tried {
    Met(Met),
    /// The kernel refused the intersection: more time does not help.
    Refused,
    Late,
}

/// Whether any piece of `a` is inside `b`, their boundaries apart.
fn holds(b: &Body, a: &Body) -> bool {
    a.solid
        .shells
        .iter()
        .any(|shell| is_inside(a, shell, b).is_some())
}

/// A point of `shell`, one of `a`, when it is inside `b`: all of the shell is
/// when it crosses nothing.
pub(super) fn is_inside(a: &Body, shell: &Shell, b: &Body) -> Option<DVec3> {
    let mut on = a.mesh.tris.iter();
    let tri = on.find(|t| shell.faces.contains(&(t.face as usize)));
    let point = tri?.p[0];
    clash_mesh::contains(&b.mesh, point).then_some(point)
}

/// What two parts (their solid bodies) do. `late` says when the exact way
/// has taken long enough; `None`: it takes the time it needs. Nothing is
/// known when the operation was stopped ([`interrupt::stopped`]).
#[cfg(test)]
pub(super) fn pair(a: &[Body], b: &[Body], o: &Options, late: Option<&Check>) -> Option<Conflict> {
    pair_by(a, b, o, &|a, b, limits| meet(a, b, limits, late))
}

/// How two solid bodies are looked at: as [`meet`].
pub(super) type Way<'a> = &'a dyn Fn(&Body, &Body, &Limits) -> Option<(Met, Option<f64>)>;

/// [`pair`], its bodies looked at by `way`.
pub(super) fn pair_by(a: &[Body], b: &[Body], o: &Options, way: Way) -> Option<Conflict> {
    let limits = Limits::of(o);
    let (band, reach) = (limits.band, limits.reach);
    let mut volume = 0.0;
    let mut depth: f64 = 0.0;
    let mut thick: f64 = 0.0;
    let mut accuracy: Option<f64> = None;
    let mut through = None;
    let mut common = Vec::new();
    let mut nearest: Option<(f64, DVec3, DVec3)> = None;
    let mut keep = |near: Option<(f64, DVec3, DVec3)>| {
        if let Some(n) = near {
            if nearest.is_none_or(|k| n.0 < k.0) {
                nearest = Some(n);
            }
        }
    };
    let mut meshes_cross = false;
    let mut open = false;
    // How near a pair left open is known to be.
    let mut within: Option<f64> = None;
    for sa in a {
        for sb in b {
            if !near_boxes(std::slice::from_ref(sa), std::slice::from_ref(sb), reach) {
                continue;
            }
            if sa.triangles_only || sb.triangles_only {
                let m = clash_mesh::meet(&sa.mesh, &sb.mesh, reach, true, true);
                meshes_cross |= m.crossing;
                keep(m.nearest);
                continue;
            }
            let (met, off) = way(sa, sb, &limits)?;
            if let Met::Open(near) = met {
                open = true;
                within = [within, near].into_iter().flatten().reduce(f64::min);
                continue;
            }
            if let Some(off) = off {
                accuracy = Some(accuracy.map_or(off, |a| a.max(off)));
            }
            match met {
                Met::Common {
                    solid,
                    volume: v,
                    thick: t,
                    depth: d,
                    points,
                } => {
                    volume += v;
                    thick = thick.max(t);
                    depth = depth.max(d);
                    common.extend(solid);
                    through = through.or(points);
                }
                Met::Apart(near) => keep(near),
                Met::Open(_) => {}
            }
        }
    }
    let conflict = |kind, value, points| Conflict {
        a: 0,
        b: 0,
        kind,
        value,
        volume,
        accuracy,
        points,
        common: common.clone(),
        status: Status::NotInspected,
        comment: String::new(),
        place: middle(&common).or(points.map(|(a, b)| (a + b) / 2.0)),
        late: false,
        change: None,
        was: Status::NotInspected,
    };
    // Surfaces that cross by less than the band touch (a pin of
    // radius 5 in a hole of 4.8 is a contact); deeper is a clash, valued by
    // the move that takes the parts apart. Told by the triangles, all that
    // may be a clash within their accuracy is one, never something less.
    let off = accuracy.unwrap_or(0.0);
    if volume > 0.0 && thick + off > band && depth + off > band {
        return Some(conflict(Kind::Clash, -depth, through));
    }
    if meshes_cross && volume == 0.0 {
        return Some(conflict(Kind::Clash, 0.0, None));
    }
    if open {
        // Another of their bodies may tell a contact: it could be worse.
        return Some(Conflict {
            late: true,
            accuracy: within,
            ..super::run::unknown()
        });
    }
    if volume > 0.0 {
        return Some(conflict(Kind::Contact, 0.0, through));
    }
    let (d, pa, pb) = nearest?;
    // One that only may be so near is open by now (`Judged::told`).
    if d <= band {
        return Some(conflict(Kind::Contact, 0.0, Some((pa, pb))));
    }
    match o.clearance {
        Some(c) if d - off < c => Some(conflict(Kind::Clearance, d, Some((pa, pb)))),
        _ => None,
    }
}

/// The middle of what is shared, by the box of its triangles.
fn middle(common: &[Solid]) -> Option<DVec3> {
    let boxes = common.iter().filter_map(|s| tessellate(s).bounds());
    let all = boxes.reduce(|(lo, hi), (l, h)| (lo.min(l), hi.max(h)))?;
    Some((all.0 + all.1) / 2.0)
}

/// The least translation along the candidate directions (the axes, the
/// normals of the planar faces and the axes of the round faces of both
/// parts) that takes the two apart: their extents along each direction
/// overlap by that much. Exact for boxes and for a pin through a hole (the
/// pin comes out along its axis).
pub(super) fn penetration(a: &Body, b: &Body) -> f64 {
    let mut dirs = vec![DVec3::X, DVec3::Y, DVec3::Z];
    for s in [a.solid.as_ref(), b.solid.as_ref()] {
        for f in &s.faces {
            let d = match &f.surface {
                Surface::Plane(p) => p.normal(),
                Surface::Cylinder(c) => c.frame.z,
                Surface::Cone(c) => c.frame.z,
                _ => continue,
            };
            if !dirs.iter().any(|k| k.cross(d).length() < 1e-9) {
                dirs.push(d.normalize());
            }
        }
    }
    let of_a = spans(a, &dirs);
    let of_b = spans(b, &dirs);
    let deep = of_a.iter().zip(of_b);
    deep.map(|([a0, a1], [b0, b1])| (a1 - b0).min(b1 - a0).max(0.0))
        .fold(f64::INFINITY, f64::min)
}

/// From where to where a body reaches along each of `dirs`.
fn spans(s: &Body, dirs: &[DVec3]) -> Vec<[f64; 2]> {
    let exact = match s.triangles_only {
        true => None,
        false => kangal_kernel::extents::along(&s.solid, dirs),
    };
    let by_triangles = |d: &DVec3| {
        let all = s.mesh.tris.iter().flat_map(|t| t.p).map(|p| p.dot(*d));
        all.fold([f64::INFINITY, f64::NEG_INFINITY], |[lo, hi], x| {
            [lo.min(x), hi.max(x)]
        })
    };
    exact.map_or_else(|| dirs.iter().map(by_triangles).collect(), |e| e.0)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use kangal_kernel::geom::Frame;
    use kangal_kernel::primitive::{make_box, make_cylinder};

    #[test]
    fn box_gaps_are_euclidean() {
        let a = (DVec3::ZERO, DVec3::splat(10.0));
        let b = (DVec3::new(13.0, 14.0, 0.0), DVec3::new(20.0, 20.0, 10.0));
        assert!((box_gap(a, b) - 5.0).abs() < 1e-12);
        assert_eq!(box_gap(a, a), 0.0);
    }

    /// A ring of inner radius `r` around the z axis, 10 high, and a disc of
    /// radius 130 in it: large round faces, where the triangles lie 0.16 off.
    pub(in crate::clash) fn ring_and_disc(r: f64) -> [Body<'static>; 2] {
        let z = |h: f64| Transform::translation(DVec3::new(0.0, 0.0, h));
        let round = |r: f64, h: f64| make_cylinder(&Frame::WORLD, r, h).unwrap();
        let hole = round(r, 20.0).transformed(&z(-5.0));
        let ring = boolean::subtract(&round(150.0, 10.0), &hole).unwrap();
        let ring = ring.solid().unwrap().clone();
        // Turned, so that the chords of the two do not run side by side.
        let turn = Transform::rotation(DVec3::ZERO, DVec3::Z, 0.049).unwrap();
        let disc = round(130.0, 6.0).transformed(&turn).transformed(&z(2.0));
        [ring, disc].map(Body::alone)
    }

    /// Two drums of 5 m side by side, 1 mm into each other. Their triangles
    /// lie up to 3 mm inside and their boxes stand apart by more than what
    /// still counts as touching.
    #[test]
    fn two_large_drums_that_cross_by_little_are_a_clash() {
        let turn = Transform::rotation(DVec3::ZERO, DVec3::Z, 0.049).unwrap();
        let drum = |x: f64| {
            let solid = make_cylinder(&Frame::WORLD, 2500.0, 100.0).unwrap();
            let at = Transform::translation(DVec3::new(x, 0.0, 0.0));
            let solid = solid.transformed(&turn).transformed(&at);
            Body::alone(solid)
        };
        let (a, b) = ([drum(0.0)], [drum(4999.0)]);
        let (of_a, of_b) = (a[0].mesh.bounds(), b[0].mesh.bounds());
        let drawn = box_gap(of_a.unwrap(), of_b.unwrap());
        assert!(drawn > Options::default().reach(), "{drawn}");
        assert!(near_boxes(&a, &b, 0.0));
        let found = pair(&a, &b, &Options::default(), None).expect("a clash");
        assert_eq!(found.kind, Kind::Clash);
        assert!((found.value + 1.0).abs() < 1e-6, "{found:?}");
    }

    /// Time is up before the exact way begins: the same answers come from
    /// the triangles, and say how far off they may be.
    #[test]
    fn a_pair_out_of_time_is_answered_by_its_triangles() {
        let late: Check = std::sync::Arc::new(|| true);
        for (r, clearance, kind) in [
            (130.6, None, None),
            (130.3, None, Some(Kind::Contact)),
            (130.9, Some(1.0), Some(Kind::Clearance)),
            (129.9, None, Some(Kind::Contact)),
            (129.0, None, Some(Kind::Clash)),
        ] {
            let [ring, disc] = ring_and_disc(r);
            // However slow the machine is.
            let o = Options {
                clearance,
                pair_limit: None,
                ..Options::default()
            };
            let (ring, disc) = ([ring], [disc]);
            let plain = pair(&ring, &disc, &o, None);
            let quick = pair(&ring, &disc, &o, Some(&late));
            assert_eq!(plain.as_ref().map(|c| c.kind), kind, "{r}");
            assert_eq!(quick.as_ref().map(|c| c.kind), kind, "{r}");
            let (Some(plain), Some(quick)) = (plain, quick) else {
                continue;
            };
            assert_eq!(plain.accuracy, None);
            let off = quick.accuracy.expect("told by the triangles");
            assert!(off > 0.0 && off < 0.3, "{r}: {off}");
            assert!((quick.value - plain.value).abs() <= off, "{r}: {quick:?}");
            // The common face is 2 pi 130 by 6.
            let open = 0.05 * plain.volume + off * 5000.0;
            assert!(
                (quick.volume - plain.volume).abs() <= open,
                "{r}: {quick:?}"
            );
        }
    }

    /// Two thin pins at the far corners of a plate dip into it: the box both
    /// parts are in is 900 by 900, the common volumes are 1.2 across.
    #[test]
    fn a_thin_pin_that_just_grazes_a_plate_is_not_missed() {
        let late: Check = std::sync::Arc::new(|| true);
        let at = |x: f64, z: f64| Transform::translation(DVec3::new(x, x, z));
        let plate = make_box(&Frame::WORLD, 1000.0, 1000.0, 10.0).unwrap();
        let plate = [Body::alone(plate)];
        for (dip, kind, least) in [
            (3.0, Kind::Clash, -3.0),
            (0.1, Kind::Contact, 0.0),
            (0.004, Kind::Contact, 0.0),
        ] {
            let pin = make_cylinder(&Frame::WORLD, 0.6, 40.0).unwrap();
            let pins = [50.3, 950.1].map(|x| pin.transformed(&at(x, 10.0 - dip)));
            let both = boolean::unite(&pins[0], &pins[1]).unwrap();
            let pins = [Body::alone(both.solid().unwrap().clone())];
            let row = pair(&plate, &pins, &Options::default(), Some(&late));
            let row = row.unwrap_or_else(|| panic!("free of clash at {dip}"));
            let off = row.accuracy.expect("told by the triangles");
            assert_eq!(row.kind, kind, "{dip}: {row:?}");
            assert!((row.value - least).abs() <= off, "{dip}: {row:?}");
            // What the lines could miss is within what is said.
            assert!(off > 0.0 && off < 0.4, "{dip}: {off}");
            let whole = 2.0 * std::f64::consts::PI * 0.36 * dip;
            let near = (row.volume - whole).abs() <= 0.05 * whole + 1e-3;
            assert!(near, "{dip}: {row:?} {whole}");
            let exact = pair(&plate, &pins, &Options::default(), None);
            assert_eq!(exact.map(|c| c.kind), Some(kind), "{dip}");
        }
    }
}

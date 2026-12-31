// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which way the skin of a part looks: where a flat line can run, and whether
//! a half comes off.

use glam::DVec3;
use kangal_kernel::brep::Solid;
use kangal_kernel::bvh::PickIndex;
use kangal_kernel::extents;
use kangal_kernel::geom::{Mesh, Ray};
use kangal_kernel::gsd_wire::reflect_lines;
use kangal_kernel::tess::tessellate;

/// A face leaning less than this against the pull stands along it (sine).
const UPRIGHT: f64 = 1e-4;
/// Points looked at along a silhouette.
const ALONG: usize = 64;

/// Places on the faces with how far the skin there leans to `d`.
fn leans<'a>(
    solid: &'a Solid,
    mesh: &'a Mesh,
    d: DVec3,
) -> impl Iterator<Item = (usize, DVec3, f64)> + 'a {
    mesh.tris.iter().flat_map(move |t| {
        let face = &solid.faces[t.face as usize];
        let [a, b, c] = t.p;
        let places = [(a + b + c) / 3.0, a, b, c];
        places.into_iter().filter_map(move |p| {
            let uv = face.surface.project(p);
            let n = face.normal(uv).dot(d);
            // The tip of a cone looks nowhere.
            n.is_finite()
                .then(|| (t.face as usize, face.surface.eval(uv), n))
        })
    })
}

/// From where to where along `d` a flat line can run on `solid`: from the upper
/// end of what looks down to the lower end of what looks up. When the first is
/// above the second there is no such line.
pub(super) fn line(solid: &Solid, d: DVec3) -> Option<[f64; 2]> {
    let mesh = tessellate(solid);
    // Of each face the ends of what looks up and of what looks down.
    let mut up = vec![f64::INFINITY; solid.faces.len()];
    let mut down = vec![f64::NEG_INFINITY; solid.faces.len()];
    for (f, p, n) in leans(solid, &mesh, d) {
        if n > UPRIGHT {
            up[f] = up[f].min(p.dot(d));
        } else if n < -UPRIGHT {
            down[f] = down[f].max(p.dot(d));
        }
    }
    let (mut from, mut to) = (f64::NEG_INFINITY, f64::INFINITY);
    for f in 0..solid.faces.len() {
        let (looks_up, looks_down) = (up[f].is_finite(), down[f].is_finite());
        if looks_up && looks_down {
            to = to.min(up[f]);
            from = from.max(down[f]);
            // Both: up to the silhouette, which lies between the places.
            let lines = reflect_lines(&[(solid, f)], d, 0.0).unwrap_or_default();
            for (curve, [t0, t1]) in lines {
                for k in 0..=ALONG {
                    let t = t0 + (t1 - t0) * k as f64 / ALONG as f64;
                    let h = curve.eval(t).dot(d);
                    to = to.min(h);
                    from = from.max(h);
                }
            }
        } else if looks_up || looks_down {
            let (spans, _) = extents::faces_along(solid, &[f], &[d])?;
            let [low, high] = *spans.first()?;
            if looks_up {
                to = to.min(low);
            } else {
                from = from.max(high);
            }
        }
    }
    (from.is_finite() && to.is_finite()).then_some([from, to])
}

/// Does the sheet look along `d` everywhere (`true`), or against it? `None`
/// when it does neither, or stands along it somewhere.
pub(super) fn sided(sheet: &Solid, d: DVec3) -> Option<bool> {
    let mesh = tessellate(sheet);
    let mut all = leans(sheet, &mesh, d).map(|(_, _, n)| n);
    let first = all.next()?;
    let along = first > 0.0;
    let same = |n: f64| if along { n > UPRIGHT } else { n < -UPRIGHT };
    (same(first) && all.all(same)).then_some(along)
}

/// A place where `half` holds on to the part when it goes off along `way`: its
/// skin looks that way. Faces `held` are the outside.
pub(super) fn caught(
    half: &Solid,
    way: DVec3,
    held: &dyn Fn(usize) -> bool,
) -> Option<(usize, DVec3)> {
    let mesh = tessellate(half);
    let found = leans(half, &mesh, way).find(|(f, _, n)| *n > UPRIGHT && !held(*f));
    found.map(|(f, p, _)| (f, p))
}

/// The skin of the part, to look along.
pub(super) struct Skin {
    mesh: Mesh,
    index: PickIndex,
    off: f64,
}

impl Skin {
    pub(super) fn new(solid: &Solid) -> Skin {
        let mesh = tessellate(solid);
        let index = PickIndex::new(&mesh, &solid.vertices);
        let size = extents::extents(solid).map_or(1.0, |e| {
            let (lo, hi) = e.corners();
            lo.distance(hi)
        });
        Skin {
            mesh,
            index,
            off: 1e-3 * size,
        }
    }

    /// Is nothing of the part before `p` along `way`?
    pub(super) fn free(&self, p: DVec3, way: DVec3) -> bool {
        let ray = Ray {
            origin: p + way * self.off,
            dir: way,
        };
        self.index.raycast(&self.mesh, &ray).is_none()
    }
}

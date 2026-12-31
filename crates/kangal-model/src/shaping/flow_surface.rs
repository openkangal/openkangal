// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flow along a surface: an element set from a flat rectangle, or from a
//! face, onto another face (docs/design/surface-options.md §21). A place
//! keeps its share of the way across the face in both directions and its
//! height over it.

use super::*;
use glam::{DVec2, DVec3};
use kangal_kernel::boolean::chart::FaceChart;
use kangal_kernel::brep::Solid;
use kangal_kernel::tess::tessellate;

/// How far (mm, or of the whole way across) a place may lie beside the
/// surface it is taken from.
const BESIDE: f64 = 1e-5;

/// Where the element is taken from.
enum From {
    /// A corner, the unit sides and the up direction, the size.
    Flat {
        corner: DVec3,
        sides: [DVec3; 2],
        up: DVec3,
        size: DVec2,
    },
    Face(Box<FaceChart>),
}

impl From {
    /// The shares of the way across, the height, and how far the place lies
    /// beside.
    fn place(&self, p: DVec3) -> (DVec2, f64, f64) {
        match self {
            From::Flat {
                corner,
                sides: [a, b],
                up,
                size,
            } => {
                let r = p - *corner;
                (DVec2::new(r.dot(*a), r.dot(*b)) / *size, r.dot(*up), 0.0)
            }
            From::Face(c) => {
                let (mut uv, at) = c.surface.closest(p);
                let dom = c.surface.domain();
                let mid = 0.5 * (c.lo + c.hi);
                if let Some(turn) = dom.u_period {
                    uv.x += turn * ((mid.x - uv.x) / turn).round();
                }
                if let Some(turn) = dom.v_period {
                    uv.y += turn * ((mid.y - uv.y) / turn).round();
                }
                let n = c.surface.normal(uv);
                let high = (p - at).dot(n);
                let beside = (p - at - n * high).length();
                ((uv - c.lo) / (c.hi - c.lo), high, beside)
            }
        }
    }
}

/// The one face `r` stands for.
fn face_of(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    r: &Reference,
) -> Result<FaceChart, Failure> {
    let mut geo = Geo::default();
    wf::gather(doc, built, body_of, r, &mut geo)?;
    let [(body, f)] = &geo.faces[..] else {
        return Err("err_deform_one_face".into());
    };
    let solid = &body.solid;
    FaceChart::new(&solid.vertices, &solid.edges, &solid.faces[*f])
        .map_err(|e| with("err_gsd_failed", e.to_string()))
}

/// Points spread over the element.
fn places(solid: &Solid) -> Vec<DVec3> {
    let mut out: Vec<DVec3> = solid.vertices.clone();
    for e in &solid.edges {
        out.extend((0..=32).map(|k| e.eval(e.t0 + (e.t1 - e.t0) * f64::from(k) / 32.0)));
    }
    if !solid.faces.is_empty() {
        out.extend(tessellate(solid).tris.iter().flat_map(|t| t.p));
    }
    out
}

/// The rectangle the element stands on, seen along `up`.
fn flat(at: &[DVec3], up: Option<DVec3>) -> Result<From, Failure> {
    let reach = |x: DVec3| {
        let along = at.iter().map(|p| p.dot(x));
        along.fold([f64::MAX, f64::MIN], |[lo, hi], z| [lo.min(z), hi.max(z)])
    };
    let long = |x: DVec3| {
        let [lo, hi] = reach(x);
        hi - lo
    };
    // It lies flat: up is where it is thinnest.
    let up = up.unwrap_or_else(|| super::deform::best_axis(|x| -long(x)));
    let square = |x: DVec3| (x - up * x.dot(up)).normalize_or_zero();
    let a = square(super::deform::best_axis(|x| {
        if square(x) == DVec3::ZERO || x.dot(up).abs() > 0.9 {
            f64::MIN
        } else {
            long(square(x))
        }
    }));
    let b = up.cross(a);
    let ([a0, a1], [b0, b1], [low, _]) = (reach(a), reach(b), reach(up));
    let size = DVec2::new(a1 - a0, b1 - b0);
    if size.min_element() <= kangal_kernel::tol::LINEAR {
        return Err("err_deform_flat".into());
    }
    Ok(From::Flat {
        corner: a * a0 + b * b0 + up * low,
        sides: [a, b],
        up,
        size,
    })
}

/// The lengths through the middle of a face in both directions.
fn across(c: &FaceChart) -> DVec2 {
    let mid = 0.5 * (c.lo + c.hi);
    let way = |at: &dyn Fn(f64) -> DVec2| -> f64 {
        let p = |k: i32| c.surface.eval(at(f64::from(k) / 32.0));
        (0..32).map(|k| p(k).distance(p(k + 1))).sum()
    };
    let size = c.hi - c.lo;
    DVec2::new(
        way(&|t| DVec2::new(c.lo.x + size.x * t, mid.y)),
        way(&|t| DVec2::new(mid.x, c.lo.y + size.y * t)),
    )
}

/// The map of a Flow along a surface; `up` is the picked direction.
pub(super) fn flow_surface(
    doc: &Document,
    built: &Build,
    def: &Deform,
    element: &Solid,
    up: Option<DVec3>,
    body_of: BodyOf,
) -> Result<impl Fn(DVec3) -> DVec3, Failure> {
    let onto = def.onto.as_ref().ok_or("err_gsd_missing")?;
    let onto = face_of(doc, built, body_of, onto)?;
    let at = places(element);
    let (from, turned) = match &def.base {
        Some(r) => {
            let base = face_of(doc, built, body_of, r)?;
            let turned = base.reversed;
            (From::Face(Box::new(base)), turned)
        }
        None => (flat(&at, up)?, false),
    };
    for p in &at {
        let (share, _, beside) = from.place(*p);
        let out = (-share).max(share - DVec2::ONE).max_element();
        if out > BESIDE || beside > BESIDE {
            return Err("err_deform_beside".into());
        }
    }
    // The longer side of the flat rectangle goes along the longer way.
    let quarter = match &from {
        From::Flat { size, .. } => {
            let way = across(&onto);
            (size.x > size.y) != (way.x > way.y)
        }
        From::Face(_) => false,
    };
    // To the other side of the face, not mirrored: one way runs back.
    let under = (turned != onto.reversed) != def.reversed;
    Ok(move |p: DVec3| {
        let (mut share, high, _) = from.place(p);
        if quarter {
            share = DVec2::new(1.0 - share.y, share.x);
        }
        if under {
            share.x = 1.0 - share.x;
        }
        let uv = onto.lo + share * (onto.hi - onto.lo);
        let n = onto.surface.normal(uv);
        onto.surface.eval(uv) + n * if under { -high } else { high }
    })
}

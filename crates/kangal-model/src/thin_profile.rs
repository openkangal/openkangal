// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thick profiles (Thick Profile of Rib, Slot, Shaft and Groove):
//! the curves of a sketch thickened into closed regions
//! (docs/design/rib_slot.md §3, revolve.md §7).
//!
//! The curves are cut into chains of lines and arcs joined end to end; each
//! chain is offset `first` to the left of its travel and `second` to the
//! right, an open chain closed by square ends, a circle made a ring. Every
//! kernel curve carries the name of the face it makes: `Side` of its element
//! on the left, `OtherSide` on the right, `Side` of the end element across an
//! open end.

use crate::body::Failure;
use crate::build::SKETCH_TOL;
use crate::naming::Role;
use crate::sketch::ElementId;
use glam::DVec2;
use kangal_kernel::profile::{self, Curve2, Loop, Region};
use kangal_kernel::tol;

/// The thicknesses to the left and to the right of the profile's travel:
/// (Thickness1, Thickness2), half the first on each side with Neutral Fiber.
pub fn sides(thickness1: f64, thickness2: f64, neutral: bool) -> (f64, f64) {
    if neutral {
        (thickness1 / 2.0, thickness1 / 2.0)
    } else {
        (thickness1, thickness2)
    }
}

/// An open end of a thickened chain: the square end from its left corner to
/// its right corner, and the unit direction out of the profile there (the
/// chain's tangent carried on).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OpenEnd {
    pub left: DVec2,
    pub right: DVec2,
    pub out: DVec2,
    /// The element the end belongs to.
    pub element: ElementId,
}

/// A thickened profile: its regions, the name of every kernel curve (in the
/// order the regions' loops number them) and the open ends.
pub struct Thick {
    pub regions: Vec<Region>,
    pub names: Vec<(Role, ElementId)>,
    pub ends: Vec<OpenEnd>,
}

/// `curves` (with their elements `ids`) thickened by `first` to the left of
/// travel and `second` to the right. Refused when a thickness is negative
/// or both are zero, when a curve is not a line, arc or circle, and when the
/// thickened profile crosses itself.
pub fn thicken(
    curves: &[Curve2],
    ids: &[ElementId],
    first: f64,
    second: f64,
) -> Result<Thick, Failure> {
    let usable = |t: f64| t.is_finite() && t >= 0.0;
    if !usable(first) || !usable(second) || first + second <= tol::LINEAR {
        return Err("err_rib_thickness".into());
    }
    let mut regions = Vec::new();
    let mut names = Vec::new();
    let mut ends = Vec::new();
    for (curves, elements, closed) in profile_chains(curves, ids)? {
        let (kernel_curves, chain_names, chain_ends) =
            thickened(&curves, &elements, closed, first, second)?;
        let loops = if closed { 2 } else { 1 };
        let mut region = region_of(&kernel_curves, loops).ok_or("err_rib_thick_self")?;
        let base = names.len();
        for lp in std::iter::once(&mut region.outer).chain(region.holes.iter_mut()) {
            for i in &mut lp.src {
                *i += base;
            }
        }
        names.extend(chain_names);
        ends.extend(chain_ends);
        regions.push(region);
    }
    Ok(Thick {
        regions,
        names,
        ends,
    })
}

/// The profile's curves cut into chains of lines and arcs joined end to
/// end (each travelled as stored or reversed), with their elements and
/// whether they close; a circle is a closed chain of its own.
type ProfileChain = (Vec<(Curve2, bool)>, Vec<ElementId>, bool);

fn profile_chains(curves: &[Curve2], ids: &[ElementId]) -> Result<Vec<ProfileChain>, Failure> {
    let mut used = vec![false; curves.len()];
    let mut out = Vec::new();
    for i in 0..curves.len() {
        if used[i] {
            continue;
        }
        match curves[i] {
            Curve2::Circle { .. } => {
                used[i] = true;
                out.push((vec![(curves[i].clone(), false)], vec![ids[i]], true));
                continue;
            }
            Curve2::Line { .. } | Curve2::Arc { .. } => {}
            _ => return Err("err_rib_thick_kind".into()),
        }
        let found = crate::geom2::chain_from(curves, i, false);
        for &(k, _) in &found.order {
            if used[k] {
                return Err("err_rib_thick_self".into());
            }
            used[k] = true;
        }
        out.push((
            found
                .order
                .iter()
                .map(|&(k, rev)| (curves[k].clone(), rev))
                .collect(),
            found.order.iter().map(|&(k, _)| ids[k]).collect(),
            found.closed,
        ));
    }
    Ok(out)
}

/// The start and end of a line or arc as travelled.
fn link_ends((curve, rev): &(Curve2, bool)) -> (DVec2, DVec2) {
    let (a, b) = match *curve {
        Curve2::Line { a, b } => (a, b),
        Curve2::Arc { start, end, .. } => (start, end),
        _ => (DVec2::ZERO, DVec2::ZERO),
    };
    if *rev {
        (b, a)
    } else {
        (a, b)
    }
}

/// The curves of a thickened profile, the name of each, and its open ends.
type Thickened = (Vec<Curve2>, Vec<(Role, ElementId)>, Vec<OpenEnd>);

/// A chain thickened: its offsets `first` to the left and `second` to the
/// right of travel, an open chain closed by square ends. The curves and the
/// name of each.
fn thickened(
    links: &[(Curve2, bool)],
    elements: &[ElementId],
    closed: bool,
    first: f64,
    second: f64,
) -> Result<Thickened, Failure> {
    // A circle, travelled counter-clockwise: its left is its inside.
    if let [(Curve2::Circle { center, radius }, _)] = links {
        let (inner, outer) = (radius - first, radius + second);
        if inner <= tol::LINEAR {
            return Err("err_rib_thick_self".into());
        }
        let e = elements[0];
        return Ok((
            vec![
                Curve2::Circle {
                    center: *center,
                    radius: inner,
                },
                Curve2::Circle {
                    center: *center,
                    radius: outer,
                },
            ],
            vec![(Role::Side, e), (Role::OtherSide, e)],
            Vec::new(),
        ));
    }
    let offset = |d: f64| -> Result<Vec<Curve2>, Failure> {
        if d.abs() <= tol::LINEAR {
            return Ok(links.iter().map(|(c, _)| c.clone()).collect());
        }
        crate::geom2::offset_chain(links, closed, d).map_err(|_| "err_rib_thick_self".into())
    };
    let left = offset(first)?;
    let right = offset(-second)?;
    let mut curves = Vec::new();
    let mut names = Vec::new();
    for (i, c) in left.iter().enumerate() {
        curves.push(c.clone());
        names.push((Role::Side, elements[i]));
    }
    for (i, c) in right.iter().enumerate() {
        curves.push(c.clone());
        names.push((Role::OtherSide, elements[i]));
    }
    let mut ends = Vec::new();
    if !closed {
        let last = links.len() - 1;
        let l_end = link_ends(&(left[last].clone(), links[last].1)).1;
        let r_end = link_ends(&(right[last].clone(), links[last].1)).1;
        let l_start = link_ends(&(left[0].clone(), links[0].1)).0;
        let r_start = link_ends(&(right[0].clone(), links[0].1)).0;
        curves.push(Curve2::Line { a: l_end, b: r_end });
        names.push((Role::Side, elements[last]));
        curves.push(Curve2::Line {
            a: r_start,
            b: l_start,
        });
        names.push((Role::Side, elements[0]));
        // Left of travel is the travel turned counter-clockwise: the
        // travel is the left-to-right vector turned clockwise.
        let along = |l: DVec2, r: DVec2| {
            let v = l - r;
            DVec2::new(v.y, -v.x).normalize_or_zero()
        };
        ends.push(OpenEnd {
            left: l_end,
            right: r_end,
            out: along(l_end, r_end),
            element: elements[last],
        });
        ends.push(OpenEnd {
            left: l_start,
            right: r_start,
            out: -along(l_start, r_start),
            element: elements[0],
        });
    }
    Ok((curves, names, ends))
}

/// The single region the curves bound, when they make `loops` simple loops
/// that use every curve.
fn region_of(curves: &[Curve2], loops: usize) -> Option<Region> {
    let found = profile::find_loops(curves, SKETCH_TOL);
    let used: usize = found.iter().map(|l| l.src.len()).sum();
    if found.len() != loops || used != curves.len() || crosses(&found) {
        return None;
    }
    let mut regions = profile::regions(&found);
    (regions.len() == 1).then(|| regions.remove(0))
}

/// Do the loops cross themselves or one another?
fn crosses(loops: &[Loop]) -> bool {
    let rings: Vec<Vec<DVec2>> = loops.iter().map(Loop::outline).collect();
    let mut segs: Vec<(usize, usize, DVec2, DVec2)> = Vec::new();
    for (r, ring) in rings.iter().enumerate() {
        for i in 0..ring.len() {
            segs.push((r, i, ring[i], ring[(i + 1) % ring.len()]));
        }
    }
    let cross = |o: DVec2, a: DVec2, b: DVec2| (a - o).perp_dot(b - o);
    for (x, &(ra, ia, a0, a1)) in segs.iter().enumerate() {
        for &(rb, ib, b0, b1) in &segs[x + 1..] {
            if ra == rb {
                let n = rings[ra].len();
                if (ia + 1) % n == ib || (ib + 1) % n == ia {
                    continue;
                }
            }
            let scale = (a1 - a0).length().max((b1 - b0).length()).max(1.0);
            let e = 1e-9 * scale * scale;
            let (d1, d2) = (cross(b0, b1, a0), cross(b0, b1, a1));
            let (d3, d4) = (cross(a0, a1, b0), cross(a0, a1, b1));
            if d1 * d2 < -e && d3 * d4 < -e {
                return true;
            }
        }
    }
    false
}

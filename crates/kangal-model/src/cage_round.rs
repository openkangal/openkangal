// SPDX-License-Identifier: AGPL-3.0-or-later
//! A cage round a scan or a body (docs/design/cage.md, "Round a scan"): a
//! coarse grid along the main axes of the shape gives a net of four-sided
//! faces, whose points are moved until the smooth skin of the cage lies on the
//! shape.

use crate::body::{Detail, Failure};
use crate::build::Build;
use crate::cage_skin::{drawn_to, failure, off, Cage, CageError, Off, MOST_FITTED};
use crate::doc::{Document, FeatureId};
use crate::implicit::MeshInput;
use crate::mesh_tools::deviation::Reference;
use glam::DVec3;
use kangal_kernel::measure::{mesh_mass_properties, principal_axes};
use kangal_mesh::coarse::Coarse;
use kangal_voxel::threads;

/// Faces along the longest side when no size is typed.
const ALONG: f64 = 8.0;
/// Where the grid begins before the shape, in cells: not at a round place, for
/// there flat sides would lie in the grid.
const BEFORE: f64 = 0.37;
/// A finer try has cells smaller by this.
const FINER: f64 = 1.4;
const TRIES: usize = 4;
/// Places of the grid at the most.
const MOST_PLACES: usize = 200_000;
/// Places the wall is looked at, and the share of the thinnest left out: chips
/// of a scan and the edge of a wedge.
const LOOKS: usize = 600;
const CHIPS: f64 = 0.02;

/// What is asked for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wish {
    /// The size of a face, mm; 0: an eighth of the longest side, or half of the
    /// thinnest wall.
    pub size: f64,
    /// Finer until the skin lies this near everywhere, mm; 0: as it comes.
    pub within: f64,
}

/// The cage and what is to be known of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Round {
    pub cage: Cage,
    /// The size of a face used, mm.
    pub size: f64,
    pub off: Off,
    /// The thinnest wall that was found, mm.
    pub wall: f64,
}

/// The shape `id` shows: a mesh, or a body.
pub fn shape_of(doc: &Document, built: &Build, id: FeatureId) -> Option<Reference> {
    let shape = built.shape(id)?;
    match MeshInput::of(doc, built, shape.feature) {
        Some(mesh) => Some(Reference::mesh(&mesh)),
        None => Reference::body(shape),
    }
}

/// The wall of the shape from `p` against the outward direction `n`; `None`
/// when the way along a side is too long to say.
fn wall(shape: &Reference, p: DVec3, n: DVec3, step: f64) -> Option<f64> {
    let mut gone = step;
    for _ in 0..400 {
        match shape.at(p - n * gone) {
            Some(d) if d < 0.0 => gone += (-d).max(step),
            _ => return Some(gone),
        }
    }
    None
}

/// The thinnest wall, chips left out.
fn thinnest(shape: &Reference, long: f64) -> Option<f64> {
    let all = shape.triangles(&[]);
    let every = all.len().div_ceil(LOOKS).max(1);
    let mut walls: Vec<f64> = (all.iter().step_by(every))
        .filter_map(|t| {
            let n = (t[1] - t[0]).cross(t[2] - t[0]).try_normalize()?;
            let middle = (t[0] + t[1] + t[2]) / 3.0;
            wall(shape, middle, n, 1e-3 * long)
        })
        .collect();
    walls.sort_by(f64::total_cmp);
    walls.get((walls.len() as f64 * CHIPS) as usize).copied()
}

/// Do all faces hang together?
fn is_one_piece(cage: &Cage) -> bool {
    let mut top: Vec<usize> = (0..cage.points.len()).collect();
    fn first(top: &mut [usize], mut k: usize) -> usize {
        while top[k] != k {
            top[k] = top[top[k]];
            k = top[k];
        }
        k
    }
    for f in &cage.faces {
        for p in &f[1..] {
            let (a, b) = (first(&mut top, f[0] as usize), first(&mut top, *p as usize));
            top[a] = b;
        }
    }
    (0..top.len()).filter(|&k| top[k] == k).count() == 1
}

/// The main axes of the shape, a right hand, and its reach along them.
fn frame(shape: &Reference) -> Option<([DVec3; 3], DVec3, DVec3)> {
    let all = shape.triangles(&[]);
    let m = mesh_mass_properties(all.iter().copied()).filter(|m| m.volume > 0.0)?;
    let (_, axes) = principal_axes(&m.inertia(1.0));
    let along = |p: DVec3| DVec3::from_array(axes.map(|a| a.dot(p)));
    let ends = (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY));
    let (lo, hi) = all
        .iter()
        .flatten()
        .fold(ends, |(lo, hi), p| (lo.min(along(*p)), hi.max(along(*p))));
    (lo.is_finite() && hi.is_finite() && (hi - lo).min_element() > 0.0).then_some((axes, lo, hi))
}

/// The net of a grid with cells of `size`, in the part.
fn net(
    shape: &Reference,
    (axes, lo, hi): &([DVec3; 3], DVec3, DVec3),
    size: f64,
) -> Result<Option<Cage>, CageError> {
    let from = *lo - BEFORE * size;
    let count = ((*hi - from) / size)
        .to_array()
        .map(|n| n.ceil().min(1e9) as usize + 1);
    let places = count.iter().try_fold(1usize, |all, n| all.checked_mul(*n));
    let places = places
        .filter(|n| *n <= MOST_PLACES)
        .ok_or(CageError::TooFine)?;
    // From the axes of the shape into the part.
    let back = |p: DVec3| axes[0] * p.x + axes[1] * p.y + axes[2] * p.z;
    let mut grid = Coarse {
        lo: from,
        cell: size,
        count,
        values: Vec::new(),
    };
    let mut values = vec![0.0; places];
    threads::pieces(&mut values, 256, |k, own| {
        for (i, v) in own.iter_mut().enumerate() {
            let n = k * 256 + i;
            let at = [
                n % count[0],
                n / count[0] % count[1],
                n / (count[0] * count[1]),
            ];
            *v = shape.at(back(grid.place(at))).unwrap_or(f64::INFINITY);
        }
    });
    grid.values = values;
    let Some(net) = grid.net() else {
        return Ok(None);
    };
    if net.faces.len() > MOST_FITTED {
        return Err(CageError::TooFine);
    }
    let cage = Cage {
        points: net.points.into_iter().map(back).collect(),
        faces: net.faces.into_iter().map(|f| f.to_vec()).collect(),
        ..Cage::default()
    };
    let whole = !cage.faces.is_empty() && cage.check().is_ok() && cage.is_closed();
    Ok(Some(cage).filter(|c| whole && is_one_piece(c)))
}

/// The cage round `shape`.
pub fn round(shape: &Reference, wish: Wish) -> Result<Round, Failure> {
    let sound = |v: f64| v.is_finite() && v >= 0.0;
    if !sound(wish.size) || !sound(wish.within) {
        return Err("err_cage_value".into());
    }
    if !shape.is_closed() {
        return Err("err_cage_round_open".into());
    }
    let frame = frame(shape).ok_or("err_cage_round_none")?;
    let long = (frame.2 - frame.1).max_element();
    let wall = thinnest(shape, long).unwrap_or(long);
    if wish.size > 0.5 * wall {
        // The net would jump through it.
        return Err(Failure {
            key: "err_cage_round_wall",
            detail: Some(Detail::raw(format!("{:.3} mm", 0.5 * wall))),
        });
    }
    let first = match wish.size > 0.0 {
        true => wish.size,
        false => (long / ALONG).min(0.5 * wall),
    };
    let foot = |p: DVec3| shape.place(p, &[]).map_or(p, |on| on.at);
    let mut best: Option<Round> = None;
    for k in 0..TRIES {
        let size = first / FINER.powi(k as i32);
        let cage = match net(shape, &frame, size) {
            Ok(Some(cage)) => cage,
            Ok(None) => continue,
            // The coarser one stands, if there is one.
            Err(CageError::TooFine) if best.is_none() => return Err("err_cage_round_fine".into()),
            Err(e) if best.is_none() => return Err(failure(e)),
            Err(_) => break,
        };
        let drawn = drawn_to(&cage, &foot).and_then(|c| Ok((off(&c, &foot)?, c)));
        let (off, cage) = drawn.map_err(failure)?;
        let better = best.as_ref().is_none_or(|b| off.worst < b.off.worst);
        if better {
            best = Some(Round {
                cage,
                size,
                off,
                wall,
            });
        }
        if wish.within <= 0.0 || off.worst <= wish.within {
            break;
        }
    }
    best.ok_or_else(|| "err_cage_round_apart".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cage_skin::skin;
    use kangal_kernel::brep::Solid;
    use kangal_kernel::geom::Frame;
    use kangal_kernel::primitive::{make_box, make_sphere};

    fn shape(solid: &Solid) -> Reference {
        Reference::solid(solid).unwrap()
    }

    /// Worked out beside this code: a ball of 20 with faces of 8 is met within
    /// 0.0121 on the whole and 0.056 at the worst place. Allowed: half as much
    /// again.
    #[test]
    fn a_cage_round_a_ball() {
        let ball = shape(&make_sphere(&Frame::WORLD, 20.0).unwrap());
        let wish = Wish {
            size: 8.0,
            within: 0.0,
        };
        let made = round(&ball, wish).unwrap();
        assert!((made.cage.faces.len() as i64 - 126).abs() < 20);
        assert!(made.off.rms < 1.5 * 0.0121, "{:?}", made.off);
        assert!(made.off.worst < 1.5 * 0.0563, "{:?}", made.off);
        // Points with more and with fewer than four edges balance to eight.
        let mut edges = vec![0i64; made.cage.points.len()];
        let ends = made.cage.edges();
        ends.iter().flatten().for_each(|p| edges[*p as usize] += 1);
        assert_eq!(edges.iter().map(|n| 4 - n).sum::<i64>(), 8);
        let sheet = skin(&made.cage, 1).unwrap().sheet;
        assert!(sheet.free_edges().is_empty());
        // Asked to lie nearer it takes smaller faces.
        let near = Wish {
            size: 8.0,
            within: 0.03,
        };
        let finer = round(&ball, near).unwrap();
        assert!(
            finer.size < 8.0 && finer.off.worst <= 0.03,
            "{:?}",
            finer.off
        );
    }

    #[test]
    fn a_thin_wall_asks_for_smaller_faces() {
        let plate = shape(&make_box(&Frame::WORLD, 60.0, 40.0, 6.0).unwrap());
        let wish = Wish {
            size: 5.0,
            within: 0.0,
        };
        assert_eq!(round(&plate, wish).unwrap_err().key, "err_cage_round_wall");
        let own = round(&plate, Wish::default()).unwrap();
        assert!((own.wall - 6.0).abs() < 0.1, "{}", own.wall);
        assert!(own.size <= 3.05);
    }
}

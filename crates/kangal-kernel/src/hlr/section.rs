// SPDX-License-Identifier: AGPL-3.0-or-later
//! Section views with their refinements (docs/design/product-drawing-options.md):
//! solids left whole (bolts and shafts are not cut along their axis, ISO
//! 128-50), a depth behind which nothing is shown, the cut alone without
//! what lies behind it, and a cut in parallel steps.

use super::cut::{cut, snapped};
use super::{check, cut_source, project_ids, HlrError, HlrOptions, ProjectedEdge, ViewFrame};
use crate::boolean::{intersect, subtract, BooleanResult};
use crate::brep::Solid;
use crate::draw2d::ClipRegion;
use glam::DVec2;

/// A section: the solids cut by the view plane of `frame`, the material on
/// the side the eye looks into kept. `faces` are the cut faces (outer loop
/// first, then holes) to be hatched; `owners` the solid each is cut from;
/// `edges` the projection of what is left behind the plane, hidden lines
/// removed.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Section {
    pub faces: Vec<Vec<Vec<DVec2>>>,
    pub owners: Vec<usize>,
    pub edges: Vec<ProjectedEdge>,
}

/// One further cut of a section: parallel to the first (a stepped cut), or
/// at an angle to it and shown turned into its plane (an aligned cut).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SectionLeg {
    /// Where it begins along [`SectionOptions::along`], view-plane
    /// millimetres; it runs to where the next begins.
    pub start: f64,
    /// Its own plane, laid so that its view-plane coordinates go on from
    /// those of the leg before.
    pub frame: ViewFrame,
}

/// What a section leaves out. The default cuts everything and shows all
/// that lies beyond the plane.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct SectionOptions {
    /// Solids (by index) the plane goes through but does not cut.
    pub whole: Vec<usize>,
    /// Material further than this beyond the plane is not shown.
    pub depth: Option<f64>,
    /// Only the outlines of the cut faces, nothing behind them.
    pub cut_only: bool,
    /// The direction of the cut line in the view plane, unit; read with
    /// `legs`.
    pub along: DVec2,
    /// Further cuts, `start` rising.
    pub legs: Vec<SectionLeg>,
    /// Ribs, webs and spokes the plane runs along: the material they share
    /// with a solid is left whole there (docs/design/drawing-parts.md).
    pub ribs: Vec<Rib>,
}

/// A rib as its feature made it, before what came after.
#[derive(Clone, Debug, PartialEq)]
pub struct Rib {
    /// The solid (by index) it is part of.
    pub of: usize,
    pub tool: Solid,
}

/// Edges of the material of ribs are numbered as those of this cut.
const RIB_CUT: usize = 30;

/// `solid` without the ribs of `how` the plane of `frame` goes through, and
/// each of these; `None`: there is none, or they do not come off cleanly.
fn without_ribs(
    solid: &Solid,
    index: usize,
    frame: &ViewFrame,
    how: &SectionOptions,
) -> Option<(Solid, Vec<Solid>)> {
    let mut rest = solid.clone();
    let mut ribs = Vec::new();
    for rib in how.ribs.iter().filter(|r| r.of == index) {
        let material = match intersect(solid, &rib.tool) {
            Ok(BooleanResult::Solid { solid, .. }) => solid,
            Ok(BooleanResult::Empty) => continue,
            Err(_) => return None,
        };
        if cut(&material, index, frame).ok()?.1.is_empty() {
            continue;
        }
        match subtract(&rest, &rib.tool) {
            Ok(BooleanResult::Solid { solid, .. }) => rest = solid,
            _ => return None,
        }
        ribs.push(material);
    }
    (!ribs.is_empty()).then_some((rest, ribs))
}

/// Cut `solids` by the view plane and project what lies beyond it.
///
/// The `source` of an edge names the input solid and the edge of the cut
/// solid (the boolean renumbers the edges), marked with the leg it is seen
/// in ([`super::cut_source`]) after the first.
pub fn section(
    solids: &[&Solid],
    frame: &ViewFrame,
    opts: &HlrOptions,
) -> Result<Section, HlrError> {
    section_with(solids, frame, opts, &SectionOptions::default())
}

/// [`section`] with its refinements.
pub fn section_with(
    solids: &[&Solid],
    frame: &ViewFrame,
    opts: &HlrOptions,
    how: &SectionOptions,
) -> Result<Section, HlrError> {
    check(frame)?;
    if how.legs.is_empty() {
        return one_plane(solids, frame, opts, how);
    }
    // Each plane shows its own strip of the view.
    let along = how.along.try_normalize().ok_or(HlrError::BadFrame)?;
    let mut out = Section::default();
    for k in 0..=how.legs.len() {
        let leg = k.checked_sub(1).map(|i| how.legs[i]);
        let lo = leg.map(|l| l.start);
        let hi = how.legs.get(k).map(|l| l.start);
        let plane = leg.map_or(*frame, |l| l.frame);
        check(&plane)?;
        let s = one_plane(solids, &plane, opts, how)?;
        let region = strip(along, lo, hi, solids, &plane);
        for e in s.edges {
            for prim in e.prim.clipped(&region, true) {
                let mut piece = e.clone();
                piece.prim = prim;
                piece.source = e.source.map(|(s, n)| (s, cut_source(k, n)));
                out.edges.push(piece);
            }
        }
        for (face, owner) in s.faces.iter().zip(&s.owners) {
            let loops: Vec<Vec<DVec2>> = face
                .iter()
                .map(|lp| {
                    let lp = match lo {
                        Some(t) => half_plane(lp, along, t),
                        None => lp.clone(),
                    };
                    match hi {
                        Some(t) => half_plane(&lp, -along, -t),
                        None => lp,
                    }
                })
                .filter(|lp| lp.len() >= 3)
                .collect();
            if !loops.is_empty() {
                out.faces.push(loops);
                out.owners.push(*owner);
            }
        }
    }
    Ok(out)
}

pub(super) fn one_plane(
    solids: &[&Solid],
    frame: &ViewFrame,
    opts: &HlrOptions,
    how: &SectionOptions,
) -> Result<Section, HlrError> {
    let frame = &snapped(solids, frame);
    let far = how.depth.filter(|d| *d > 0.0).map(|d| ViewFrame {
        origin: frame.origin + frame.look() * d,
        x: -frame.x,
        y: frame.y,
    });
    let mut rest = Vec::new();
    let mut ids = Vec::new();
    let mut rest_of_ribs = Vec::new();
    let mut out = Section::default();
    for (i, s) in solids.iter().enumerate() {
        let parted = match how.whole.contains(&i) {
            true => None,
            false => without_ribs(s, i, frame, how),
        };
        let s = match &parted {
            Some((rest, ribs)) => {
                if !how.cut_only {
                    rest_of_ribs.extend(ribs.iter().map(|r| (i, r.clone())));
                }
                rest
            }
            None => *s,
        };
        let (left, faces) = cut(s, i, frame)?;
        // A solid the plane goes through, asked to stay whole.
        if !faces.is_empty() && how.whole.contains(&i) {
            if !how.cut_only {
                rest.push(s.clone());
                ids.push(i);
            }
            continue;
        }
        out.owners.extend(faces.iter().map(|_| i));
        out.faces.extend(faces);
        let left = match (left, &far) {
            (Some(l), Some(far)) => cut(&l, i, far)?.0,
            (l, _) => l,
        };
        if let Some(left) = left {
            rest.push(left);
            ids.push(i);
        }
    }
    let first_rib = solids.len();
    let of_rib: Vec<usize> = rest_of_ribs.iter().map(|r| r.0).collect();
    for (k, (_, rib)) in rest_of_ribs.into_iter().enumerate() {
        rest.push(rib);
        ids.push(first_rib + k);
    }
    let refs: Vec<&Solid> = rest.iter().collect();
    out.edges = project_ids(&refs, &ids, frame, opts)?;
    for e in &mut out.edges {
        if let Some((s, n)) = e.source.filter(|(s, _)| *s >= first_rib) {
            e.source = Some((of_rib[s - first_rib], cut_source(RIB_CUT, n)));
        }
    }
    if how.cut_only {
        out.edges.retain(|e| {
            e.visible
                && e.source.is_some_and(|(solid, edge)| {
                    let k = ids.iter().position(|i| *i == solid);
                    k.is_some_and(|k| in_plane(refs[k], edge, frame))
                })
        });
    }
    Ok(out)
}

/// Does edge `edge` of `solid` lie in the plane of `frame`?
fn in_plane(solid: &Solid, edge: usize, frame: &ViewFrame) -> bool {
    solid.edges.get(edge).is_some_and(|e| {
        [0.0, 0.31, 0.5, 0.77, 1.0].iter().all(|k| {
            let p = e.eval(e.t0 + (e.t1 - e.t0) * k);
            (p - frame.origin).dot(frame.look()).abs() < 1e-6
        })
    })
}

/// The part of the view plane between `lo` and `hi` along `along`, as wide
/// as the solids need.
fn strip(
    along: DVec2,
    lo: Option<f64>,
    hi: Option<f64>,
    solids: &[&Solid],
    frame: &ViewFrame,
) -> ClipRegion {
    let reach = solids
        .iter()
        .flat_map(|s| {
            let ends = s.vertices.iter().copied();
            ends.chain(s.edges.iter().map(|e| e.eval((e.t0 + e.t1) / 2.0)))
        })
        .map(|p| frame.to_plane(p).length())
        .fold(1.0_f64, f64::max);
    let far = 10.0 * reach
        + [lo, hi]
            .iter()
            .flatten()
            .fold(0.0_f64, |m, t| m.max(t.abs()));
    let side = DVec2::new(-along.y, along.x);
    let at = |t: f64, u: f64| along * t + side * u;
    let (a, b) = (lo.unwrap_or(-far), hi.unwrap_or(far));
    ClipRegion::Polygon(vec![at(a, -far), at(b, -far), at(b, far), at(a, far)])
}

/// The part of loop `lp` where `p · dir >= t`.
fn half_plane(lp: &[DVec2], dir: DVec2, t: f64) -> Vec<DVec2> {
    let mut out = Vec::with_capacity(lp.len() + 2);
    for (i, &p) in lp.iter().enumerate() {
        let q = lp[(i + 1) % lp.len()];
        let (a, b) = (p.dot(dir) - t, q.dot(dir) - t);
        if a >= 0.0 {
            out.push(p);
        }
        if (a > 0.0 && b < 0.0) || (a < 0.0 && b > 0.0) {
            out.push(p + (q - p) * (a / (a - b)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boolean::unite;
    use crate::draw2d::signed_area;
    use crate::geom::Frame;
    use crate::primitive::{make_box, make_cylinder};
    use glam::DVec3;

    fn hole(from: &Solid, x: f64, y: f64, r: f64) -> Solid {
        let f = Frame::new(DVec3::new(x, y, -1.0), DVec3::Z, DVec3::new(0.6, 0.8, 0.0)).unwrap();
        match subtract(from, &make_cylinder(&f, r, 40.0).unwrap()).unwrap() {
            BooleanResult::Solid { solid, .. } => solid,
            BooleanResult::Empty => panic!("nothing left"),
        }
    }

    /// A flange plate 80 x 40 x 12 with a hole at (20, 10) and one at
    /// (60, 30), a Ø8 pin standing in the first and past the plate.
    fn plate_and_pin() -> (Solid, Solid) {
        let plate = make_box(&Frame::WORLD, 80.0, 40.0, 12.0).unwrap();
        let plate = hole(&hole(&plate, 20.0, 10.0, 5.0), 60.0, 30.0, 4.0);
        let f = Frame::new(DVec3::new(20.0, 10.0, -6.0), DVec3::Z, DVec3::Y).unwrap();
        (plate, make_cylinder(&f, 4.0, 24.0).unwrap())
    }

    /// Looking along +Y with the plane at `y`.
    fn at(y: f64) -> ViewFrame {
        ViewFrame {
            origin: DVec3::new(0.0, y, 0.0),
            x: DVec3::X,
            y: DVec3::Z,
        }
    }

    fn area_of(s: &Section, owner: usize) -> f64 {
        s.faces
            .iter()
            .zip(&s.owners)
            .filter(|(_, o)| **o == owner)
            .flat_map(|(f, _)| f.iter().map(|l| signed_area(l)))
            .sum()
    }

    /// A base 100 x 10 with a wall 10 wide and 50 high on it and a rib of 40
    /// by 40 between them, 8 thick, cut in the middle of the rib: 2300 mm2 of
    /// material, hatched 1500, the rib only outlined.
    #[test]
    fn a_rib_cut_along_is_left_whole() {
        let base = make_box(&Frame::WORLD, 100.0, 60.0, 10.0).unwrap();
        let f = Frame::new(DVec3::new(0.0, 0.0, 10.0), DVec3::Z, DVec3::X).unwrap();
        let wall = make_box(&f, 10.0, 60.0, 50.0).unwrap();
        let side = crate::geom::Plane {
            origin: DVec3::new(10.0, 26.0, 10.0),
            x: DVec3::X,
            y: DVec3::Z,
        };
        let corners = vec![DVec2::ZERO, DVec2::new(40.0, 0.0), DVec2::new(0.0, 40.0)];
        let triangle = crate::profile::Region {
            outer: crate::profile::Loop::polygon(corners, vec![0, 1, 2]),
            holes: Vec::new(),
        };
        let (rib, _) = crate::prism::prism(&side, &[triangle], -8.0, 0.0);
        let joined = |a: &Solid, b: &Solid| match unite(a, b).unwrap() {
            BooleanResult::Solid { solid, .. } => solid,
            BooleanResult::Empty => panic!("a body"),
        };
        let bracket = joined(&joined(&base, &wall), &rib);
        let opts = HlrOptions::default();
        let plain = section(&[&bracket], &at(30.0), &opts).unwrap();
        assert!((area_of(&plain, 0) - 2300.0).abs() < 1e-6);
        let how = SectionOptions {
            ribs: vec![Rib { of: 0, tool: rib }],
            ..Default::default()
        };
        let s = section_with(&[&bracket], &at(30.0), &opts, &how).unwrap();
        assert!((area_of(&s, 0) - 1500.0).abs() < 1e-6, "{}", area_of(&s, 0));
        let outline = |e: &&ProjectedEdge| e.source.is_some_and(|(s, n)| s == 0 && n >> 24 == 30);
        assert!(s.edges.iter().filter(outline).count() >= 3);
        // Beside the rib it changes nothing.
        let s = section_with(&[&bracket], &at(10.0), &opts, &how).unwrap();
        assert!((area_of(&s, 0) - 1500.0).abs() < 1e-6);
        assert!(!s.edges.iter().any(|e| outline(&e)));
    }

    #[test]
    fn section_refinements_keep_cut_limit_and_step() {
        let (plate, pin) = plate_and_pin();
        let solids = [&plate, &pin];
        let opts = HlrOptions::default();
        let plain = section(&solids, &at(10.0), &opts).unwrap();
        assert!((area_of(&plain, 0) - 12.0 * 70.0).abs() < 1e-6);
        assert!((area_of(&plain, 1) - 8.0 * 24.0).abs() < 1e-6);

        // The pin stays whole: not hatched, still drawn.
        let whole = SectionOptions {
            whole: vec![1],
            ..Default::default()
        };
        let s = section_with(&solids, &at(10.0), &opts, &whole).unwrap();
        assert_eq!(area_of(&s, 1), 0.0);
        assert!(s.edges.iter().any(|e| e.source.is_some_and(|e| e.0 == 1)));

        // The cut alone: every edge bounds a cut face.
        let only = SectionOptions {
            cut_only: true,
            ..Default::default()
        };
        let s = section_with(&solids, &at(20.0), &opts, &only).unwrap();
        assert!((area_of(&s, 0) - 12.0 * 80.0).abs() < 1e-6);
        assert_eq!(s.edges.len(), 4, "{:#?}", s.edges);

        // The hole at y = 30 is behind the plane at 20: seen through its
        // rims only when hidden lines are on, and not within 5 mm.
        let hidden = HlrOptions {
            hidden: true,
            smooth: false,
        };
        let far = section(&solids, &at(20.0), &hidden).unwrap();
        let near = SectionOptions {
            depth: Some(5.0),
            ..Default::default()
        };
        let near = section_with(&solids, &at(20.0), &hidden, &near).unwrap();
        let hidden_in = |s: &Section| s.edges.iter().filter(|e| !e.visible).count();
        assert!(hidden_in(&far) > 0);
        assert_eq!(hidden_in(&near), 0, "{:#?}", near.edges);

        // Stepped from the first hole's row to the second's at x = 40: both
        // holes are open in the cut.
        let stepped = SectionOptions {
            along: DVec2::X,
            legs: vec![SectionLeg {
                start: 40.0,
                frame: at(30.0),
            }],
            ..Default::default()
        };
        let s = section_with(&solids, &at(10.0), &opts, &stepped).unwrap();
        let want = 12.0 * (80.0 - 10.0 - 8.0);
        assert!((area_of(&s, 0) - want).abs() < 1e-6, "{}", area_of(&s, 0));
        assert!((area_of(&s, 1) - 8.0 * 24.0).abs() < 1e-6);
    }

    /// A flange with a hole at the top and one 30 degrees below the
    /// horizontal, cut from the top to the middle and on through the second
    /// hole: turned into the first plane, both are at their true distance.
    #[test]
    fn an_aligned_cut_shows_a_turned_leg_at_its_true_length() {
        let disc = make_cylinder(&Frame::WORLD, 60.0, 14.0).unwrap();
        let (sin, cos) = (-30f64).to_radians().sin_cos();
        let disc = hole(&hole(&disc, 0.0, 45.0, 6.0), 45.0 * cos, 45.0 * sin, 4.0);
        // The first leg runs down from the top (look +x), the second to the
        // hole; the paper runs down the first.
        let first = ViewFrame {
            origin: DVec3::ZERO,
            x: -DVec3::Y,
            y: DVec3::Z,
        };
        let second = ViewFrame {
            x: DVec3::new(cos, sin, 0.0),
            ..first
        };
        let how = SectionOptions {
            along: DVec2::X,
            legs: vec![SectionLeg {
                start: 0.0,
                frame: second,
            }],
            ..Default::default()
        };
        let s = section_with(&[&disc], &first, &HlrOptions::default(), &how).unwrap();
        let want = 14.0 * (120.0 - 12.0 - 8.0);
        assert!((area_of(&s, 0) - want).abs() < 1e-6, "{}", area_of(&s, 0));
        // The walls of both holes, measured from the middle.
        let wall = |x: f64| {
            s.edges.iter().any(|e| {
                matches!(e.prim, crate::draw2d::Prim::Line { a, b }
                    if (a.x - x).abs() < 1e-6 && (b.x - x).abs() < 1e-6)
            })
        };
        assert!([-51.0, -39.0, 41.0, 49.0].into_iter().all(wall));
    }
}

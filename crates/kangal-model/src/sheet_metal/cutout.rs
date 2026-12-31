// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cutout in the core (docs/design/sheetmetal-flanges.md): its replay on
//! the sheet and the names of its faces.

use super::{kernel_failure, sheet_of, Sheet, SmFlatHome};
use crate::body::Failure;
use crate::build::Build;
use crate::doc::{Document, FeatureId, SmCutout};
use crate::naming::{FaceName, Role};
use crate::sketch::ElementId;
use kangal_kernel::sheet::{self as ks, FlatHome, Iso2, SheetFace, SheetPart};

/// A Cutout: the closed areas of its sketch cut through the wall they face,
/// and over its bends into the next ones when it says so.
pub(super) fn cut(
    doc: &Document,
    built: &Build,
    before: &Sheet,
    id: FeatureId,
    x: &SmCutout,
) -> Result<Sheet, Failure> {
    let sketch = x.sketch.ok_or("err_sm_cutout_no_sketch")?;
    let profile = crate::extrude::profile(doc, built, sketch)?;
    let tag = before.names.cuts.len();
    let (sheet, plane, regions) = (&before.part, &profile.plane, &profile.regions);
    let made = match &x.flat {
        Some(home) => {
            let home = home_of(before, home)?;
            ks::cutout_in_flat(sheet, plane, regions, tag, &home)
        }
        None if x.over_bends => {
            ks::cutout_over_bends(sheet, plane, regions, tag).map(|m| (m.0, m.1))
        }
        None => ks::cutout(sheet, plane, regions, tag).map(|m| (m.0, m.1)),
    };
    let (part, solid) = made.map_err(kernel_failure)?;
    let mut names = before.names.clone();
    let side = |e: &ElementId| FaceName::new(id, Role::Side, *e, 0);
    names.cuts.push(profile.elements.iter().map(side).collect());
    Ok(sheet_of(part, names, id, solid))
}

/// The wall or the bend of the sheet that a stored home names.
fn home_of(before: &Sheet, home: &SmFlatHome) -> Result<FlatHome, Failure> {
    let lost = || Failure::from("err_sm_home_lost");
    let part = &before.part;
    let map = Iso2 {
        origin: home.origin.into(),
        x: home.axis.into(),
    };
    if let Some(share) = home.share {
        let face = FaceName {
            piece: 0,
            ..home.face
        };
        let of = |i: &usize| {
            let own = before.names.bend(*i, 1);
            own.is_some_and(|n| before.names.called(n) == face)
        };
        let i = (0..part.bends.len()).find(of).ok_or_else(lost)?;
        return Ok(FlatHome {
            wall: part.bends[i].parent,
            bend: Some((i, share)),
            map,
        });
    }
    let body = &before.body;
    let same = |n: &FaceName| {
        let whole = |n: &FaceName| (n.feature, n.role, n.element, n.instance);
        whole(n) == whole(&home.face)
    };
    // The piece it was, or any other: a wall that a bend divided keeps its name.
    let mut faces: Vec<usize> = (0..body.faces.len())
        .filter(|k| same(&body.faces[*k]))
        .collect();
    faces.sort_by_key(|k| body.faces[*k].piece != home.face.piece);
    let wall = faces.into_iter().find_map(|k| {
        let record = part.planar_face_record(&body.solid, k)?;
        match record {
            SheetFace::Cap { wall, .. } => Some(wall),
            _ => None,
        }
    });
    Ok(FlatHome {
        wall: wall.ok_or_else(lost)?,
        bend: None,
        map,
    })
}

/// Where `sketch`, drawn on the flat sheet that `editing` works on, belongs:
/// what a Cutout stores of it.
pub fn flat_home(
    doc: &Document,
    built: &Build,
    editing: Option<FeatureId>,
    sketch: FeatureId,
) -> Result<SmFlatHome, Failure> {
    let before = super::copies::sheet_before(doc, built, editing).ok_or("err_sm_no_wall")?;
    let profile = crate::extrude::profile(doc, built, sketch)?;
    let part = &before.part;
    let home = ks::flat_home(part, &profile.plane, &profile.regions).map_err(kernel_failure)?;
    let face = match home.bend {
        Some((i, _)) => before.names.bend(i, 1).map(|n| before.names.called(n)),
        None => {
            let own = |k: &usize| {
                let record = part.planar_face_record(&before.body.solid, *k);
                matches!(record, Some(SheetFace::Cap { wall, .. }) if wall == home.wall)
            };
            let found = (0..before.body.faces.len()).find(own);
            found.map(|k| before.body.faces[k])
        }
    };
    Ok(SmFlatHome {
        face: face.ok_or("err_sm_home_lost")?,
        share: home.bend.map(|b| b.1),
        origin: home.map.origin.into(),
        axis: home.map.x.into(),
    })
}

/// The faces a cut makes, by the number of the curve of its profile.
pub(super) type CutNames = Vec<FaceName>;

/// The side face of edge `edge` of loop `ring` of cut `cut` of wall `w`:
/// `Side` of the Cutout by the sketch element of the edge, or the face of
/// the drilled hole.
pub(super) fn cut_name(
    part: &SheetPart,
    cuts: &[CutNames],
    w: usize,
    cut: usize,
    ring: usize,
    edge: usize,
) -> Option<FaceName> {
    let c = part.walls.get(w)?.cuts.get(cut)?;
    let l = if ring == 0 {
        &c.region.outer
    } else {
        c.region.holes.get(ring - 1)?
    };
    let src = l.src.get(edge).or(l.src.first()).copied().unwrap_or(0);
    let names = cuts.get(c.tag)?;
    names.get(src).or(names.first()).copied()
}

/// The name of a face the kernel found to be a cut's.
pub(super) fn cut_side(part: &SheetPart, cuts: &[CutNames], face: SheetFace) -> Option<FaceName> {
    match face {
        SheetFace::Cut {
            wall,
            cut,
            ring,
            edge,
        } => cut_name(part, cuts, wall, cut, ring, edge),
        _ => None,
    }
}

/// A wall's loops: its profile's, then its cutouts', each with the place it
/// has: the ring of the profile, or the cut and its ring.
pub(super) fn wall_loops(
    wall: &ks::Wall,
) -> impl Iterator<Item = (Option<usize>, usize, &kangal_kernel::profile::Loop)> {
    let own = std::iter::once(&wall.region.outer)
        .chain(&wall.region.holes)
        .enumerate()
        .map(|(ring, l)| (None, ring, l));
    let cut = wall.cuts.iter().enumerate().flat_map(|(c, cut)| {
        std::iter::once(&cut.region.outer)
            .chain(&cut.region.holes)
            .enumerate()
            .map(move |(ring, l)| (Some(c), ring, l))
    });
    own.chain(cut)
}

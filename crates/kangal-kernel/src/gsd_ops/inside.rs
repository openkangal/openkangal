// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part of a sheet inside a solid (docs/design/surface-options.md §16):
//! the area a surface or a plane cuts out of a body, holes left out.

use crate::boolean::split::{split, Keep, SplitError};
use crate::boolean::Operand;
use crate::brep::{FaceId, Solid};

/// The part of `sheet` inside `solid`, facing as the sheet does, and the
/// face of the sheet every face of it is a part of. The sheet must cut the
/// solid through.
pub fn inside(solid: &Solid, sheet: &Solid) -> Result<(Solid, Vec<FaceId>), SplitError> {
    // What closes the back half are the pieces of the sheet inside the
    // solid, turned out of it: as the sheet faces.
    let made = split(solid, sheet, Keep::Back)?;
    let from = |f: FaceId| made.history.faces[f].source;
    let cut: Vec<FaceId> = (0..made.body.faces.len())
        .filter(|&f| from(f).operand == Operand::B)
        .collect();
    if cut.is_empty() {
        return Err(SplitError::NoIntersection);
    }
    let part = crate::body::extract_faces(&made.body, &cut).map_err(|_| SplitError::Undecided)?;
    let sources = part.faces.iter().map(|&f| from(f).face).collect();
    Ok((part.sheet, sources))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boolean::split::plane_cutter;
    use crate::boolean::{boolean, BooleanResult, Operation};
    use crate::geom::Frame;
    use crate::measure::face_area_if_exact;
    use crate::primitive::{make_box, make_cylinder};
    use glam::DVec3;

    /// A bored block cut across the bore: the square less the circle, facing
    /// as the plane.
    #[test]
    fn the_area_of_a_bored_block_leaves_out_the_bore() {
        let at = |origin: DVec3| Frame {
            origin,
            ..Frame::WORLD
        };
        let block = make_box(&at(DVec3::ZERO), 40.0, 40.0, 20.0).unwrap();
        let bore = make_cylinder(&at(DVec3::new(20.0, 20.0, -5.0)), 8.0, 30.0).unwrap();
        let BooleanResult::Solid { solid, .. } =
            boolean(Operation::Subtract, &block, &bore).unwrap()
        else {
            panic!("nothing left");
        };
        let plane = plane_cutter(DVec3::Z * 9.0, DVec3::Z, &solid).unwrap();
        let (part, from) = inside(&solid, &plane).unwrap();
        assert_eq!((part.faces.len(), from), (1, vec![0]));
        assert_eq!(part.faces[0].loops.len(), 2);
        let area = face_area_if_exact(&part, 0).unwrap().area;
        let want = 1600.0 - std::f64::consts::PI * 64.0;
        println!("area {area} for {want}");
        assert!((area - want).abs() < 1e-6 * want);
        let face = &part.faces[0];
        assert!(
            face.normal(face.surface.project(DVec3::Z * 9.0))
                .dot(DVec3::Z)
                > 0.99
        );
    }
}

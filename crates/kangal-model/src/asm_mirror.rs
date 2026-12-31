// SPDX-License-Identifier: AGPL-3.0-or-later
//! Symmetry of components (docs/design/assembly.md, "Symmetry"): a component
//! cannot be placed by a reflection, so its image is another part, or the
//! same one turned where the part is its own mirror image.

use crate::asm_constraint::ElementRef;
use crate::product::ComponentId;
use glam::DVec3;
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::Plane;
use kangal_kernel::transform::Transform;

/// What the image of a component is made of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Image {
    /// The same part where it is its own mirror image, else a new one.
    #[default]
    AsFits,
    /// A new part, mirrored.
    NewPart,
    /// The same part, turned.
    SamePart,
    /// The same part at the mirrored place, which is no mirror image.
    Moved,
}

impl Image {
    pub const KEYS: &'static [&'static str] = &[
        "asm_sym_fits",
        "asm_sym_new",
        "asm_sym_same",
        "asm_sym_moved",
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_index(i: usize) -> Self {
        [Image::AsFits, Image::NewPart, Image::SamePart, Image::Moved][i.min(3)]
    }
}

/// What Symmetry asks the workspace for (`Live::mirror`).
#[derive(Clone, Debug, PartialEq)]
pub struct MirrorRequest {
    pub components: Vec<ComponentId>,
    /// The plane, in the frame of the product.
    pub plane: Plane,
    /// The face the plane was read from.
    pub on: Option<ElementRef>,
    pub image: Image,
    /// The images follow their originals (asm_follow/).
    pub follow: bool,
    /// What the new parts are called ([`mirrored_name`]).
    pub names: String,
}

/// The name of the image of a part called `name` by `rule`: `<name>` stands
/// for it, and a pair `left=right` changes the one word into the other where
/// the name has it. Without either the rule is an ending.
pub fn mirrored_name(name: &str, rule: &str) -> String {
    let rule = rule.trim();
    if let Some((a, b)) = rule.split_once('=') {
        let (a, b) = (a.trim(), b.trim());
        if !a.is_empty() && name.contains(a) {
            return name.replacen(a, b, 1);
        }
        if !b.is_empty() && name.contains(b) {
            return name.replacen(b, a, 1);
        }
        return format!("{name}{NAME_ENDING}");
    }
    match rule {
        "" => format!("{name}{NAME_ENDING}"),
        r if r.contains("<name>") => r.replace("<name>", name),
        r => format!("{name}{r}"),
    }
}

/// The ending of a mirrored part's name when nothing else is asked for.
pub const NAME_ENDING: &str = "-mirrored";

/// The plane through `origin` square to `normal` (not zero).
pub fn across(origin: DVec3, normal: DVec3) -> Plane {
    let n = normal.normalize_or(DVec3::Z);
    let x = n.any_orthonormal_vector();
    Plane {
        origin,
        x,
        y: n.cross(x),
    }
}

/// Where the image of a part goes that stands at `world`: the part mirrored
/// by `own` in its own frame (made new, or itself where that mirror leaves
/// it as it is), then placed so that it is the image by `mirror`.
pub fn placed(world: &Transform, mirror: &Transform, own: &Transform) -> Transform {
    // mirror . world . p = (mirror . world . own) . (own . p)
    own.then(world).then(mirror)
}

/// A plane about which `solids` together are their own mirror image: one
/// through the middle of their box, square to an axis of the part. `None`:
/// there is none.
pub fn own_plane(solids: &[&Solid]) -> Option<Plane> {
    let marks: Vec<Vec<DVec3>> = solids.iter().map(|s| marks(s)).collect();
    let all = || marks.iter().flatten();
    let (lo, hi) = all().fold((DVec3::MAX, DVec3::MIN), |(l, h), p| (l.min(*p), h.max(*p)));
    if !(lo.is_finite() && hi.is_finite()) {
        return None;
    }
    let near = 1e-6 * (hi - lo).length().max(1.0);
    [DVec3::X, DVec3::Y, DVec3::Z].into_iter().find_map(|n| {
        let plane = across((lo + hi) / 2.0, n);
        let mirror = Transform::mirror(&plane);
        // Solid by solid: two that change places are no part of one piece.
        let same = marks.iter().all(|m| {
            m.iter().all(|p| {
                let image = mirror.point(*p);
                m.iter().any(|q| q.distance(image) <= near)
            })
        });
        same.then_some(plane)
    })
}

/// Points that tell the shape of `solid`: along every edge. The points of a
/// whole circle depend on where it begins, so it is told by its middle and
/// the tips of its axis.
fn marks(solid: &Solid) -> Vec<DVec3> {
    use kangal_kernel::curve::Curve;
    let mut out = Vec::new();
    for e in &solid.edges {
        let whole = (e.eval(e.t0) - e.eval(e.t1)).length() < 1e-9;
        match &e.curve {
            Curve::Circle(c) if whole => {
                let n = c.normal() * c.radius;
                out.extend([c.center, c.center + n, c.center - n]);
            }
            _ => out.extend([0.0, 0.25, 0.5, 0.75, 1.0].map(|k| e.eval(e.t0 + (e.t1 - e.t0) * k))),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_kernel::geom::Frame;
    use kangal_kernel::primitive::{make_box, make_cylinder};

    #[test]
    fn a_box_and_a_round_bar_are_their_own_image_a_wedge_is_not() {
        let block = make_box(&Frame::WORLD, 10.0, 20.0, 30.0).unwrap();
        assert!(own_plane(&[&block]).is_some());
        let bar = make_cylinder(&Frame::WORLD, 5.0, 40.0).unwrap();
        assert!(own_plane(&[&bar]).is_some());
        // Two blocks of other sizes beside each other in all directions.
        let at = Transform::translation(DVec3::new(13.0, 24.0, 35.0));
        let other = make_box(&Frame::WORLD, 1.0, 2.0, 3.0).unwrap();
        assert!(own_plane(&[&block, &other.transformed(&at)]).is_none());
    }

    #[test]
    fn the_name_of_an_image_follows_its_rule() {
        for (rule, name, want) in [
            ("", "Bracket", "Bracket-mirrored"),
            ("-R", "Bracket", "Bracket-R"),
            ("M_<name>_2", "Bracket", "M_Bracket_2"),
            ("Left=Right", "Door Left", "Door Right"),
            ("Left=Right", "Door Right", "Door Left"),
            ("Left=Right", "Hood", "Hood-mirrored"),
        ] {
            assert_eq!(mirrored_name(name, rule), want);
        }
    }

    #[test]
    fn the_image_of_a_part_is_placed_without_a_reflection() {
        let turn = Transform::rotation(DVec3::ZERO, DVec3::new(1.0, 2.0, 0.5), 0.7).unwrap();
        let world = turn.then(&Transform::translation(DVec3::new(40.0, -3.0, 8.0)));
        let plane = across(DVec3::new(0.0, 5.0, 0.0), DVec3::new(0.2, 1.0, 0.0));
        let mirror = Transform::mirror(&plane);
        let own = Transform::mirror(&across(DVec3::ZERO, DVec3::X));
        let to = placed(&world, &mirror, &own);
        assert!(!to.is_mirror());
        let p = DVec3::new(3.0, 7.0, 11.0);
        let wanted = mirror.point(world.point(p));
        assert!(to.point(own.point(p)).distance(wanted) < 1e-9);
    }
}

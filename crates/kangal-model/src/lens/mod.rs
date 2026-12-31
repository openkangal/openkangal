// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lens Row (Part Design, docs/design/optics.md, "Lens Row"): lenses given by
//! a row for each surface, as a designer writes them down. Each piece of
//! glass is a feature in a body of its own, so that each can have its glass
//! and be cut, held and studied alone. The first keeps the row; the others
//! name it and their number.
//!
//! Names: `Side` with the numbers of [`solid`].

pub mod solid;

use crate::body::{Body, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, FeatureKind, Reference};
use crate::material::{self, Material, Target};
use crate::naming::{FaceName, Role};
use crate::sketch::ElementId;
use crate::transformation::{resolve, Geometry};
use glam::{DMat3, DVec3};
use kangal_kernel::transform::Transform;
use kangal_optics::lens::rows::{Element, LensRow};
use serde::{Deserialize, Serialize};

/// The rows, the glasses and what light does, for the dialog.
pub use kangal_optics as optics;

/// More pieces than anybody grinds into one lens.
pub const MOST: usize = 60;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lens {
    /// The surfaces; of a piece with `of` they do not count.
    #[serde(default)]
    pub row: LensRow,
    /// Which piece of glass this is, from 0 on.
    #[serde(default)]
    pub piece: u32,
    /// The lens that keeps the row and the place, for all pieces but it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<FeatureId>,
    /// How far the glass goes past its larger face, for its holder, mm.
    #[serde(default)]
    pub margin: f64,
    /// The plane the first surface touches on the axis; the part's XY plane
    /// without one. The light goes along its normal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plane: Option<Reference>,
    /// A point the axis passes through; without one, the point of the
    /// plane closest to the part's origin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub center: Option<Reference>,
    /// The light goes against the normal.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reversed: bool,
}

impl Lens {
    pub fn new(row: LensRow) -> Lens {
        Lens {
            row,
            piece: 0,
            of: None,
            margin: 0.0,
            plane: None,
            center: None,
            reversed: false,
        }
    }

    /// Another piece of the lens `first`.
    pub fn piece_of(first: FeatureId, piece: u32) -> Lens {
        Lens {
            piece,
            of: Some(first),
            ..Lens::new(LensRow::default())
        }
    }

    /// Features it is made from.
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        let picked = self.plane.iter().chain(&self.center);
        self.of.into_iter().chain(picked.flat_map(|r| r.features()))
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        self.plane.iter_mut().chain(&mut self.center)
    }

    /// The pieces of glass of its row, or why it makes none.
    pub fn pieces(&self) -> Result<Vec<Element>, &'static str> {
        self.row.system().map_err(|e| match e {
            optics::OpticsError::Glass(_) => "err_lens_glass",
            _ => "err_lens_value",
        })?;
        let all = self.row.elements();
        if all.is_empty() {
            return Err("err_lens_empty");
        }
        if all.len() > MOST {
            return Err("err_lens_many");
        }
        if !all.windows(2).all(|w| solid::keep_apart(&w[0], &w[1])) {
            return Err("err_lens_touch");
        }
        Ok(all)
    }
}

/// The lens that keeps the row: `data` itself, or the one it is a piece of.
pub fn owner<'a>(
    doc: &'a Document,
    data: &'a Lens,
    feature: Option<FeatureId>,
) -> Result<&'a Lens, Failure> {
    let Some(of) = data.of else {
        return Ok(data);
    };
    if feature.is_some_and(|me| me == of || doc.is_downstream(of, me)) {
        return Err("err_ref_later".into());
    }
    match doc.feature(of).map(|f| &f.kind) {
        Some(FeatureKind::Lens(first)) if first.of.is_none() => Ok(first),
        _ => Err("err_lens_of".into()),
    }
}

/// The other pieces of the lens `first` in the part: feature and number.
pub fn others(doc: &Document, first: FeatureId) -> Vec<(FeatureId, u32)> {
    let of = |f: &crate::doc::Feature| match &f.kind {
        FeatureKind::Lens(l) if l.of == Some(first) => Some((f.id, l.piece)),
        _ => None,
    };
    doc.state.features.iter().filter_map(of).collect()
}

/// The solid the feature adds to its body.
pub fn tool(
    doc: &Document,
    built: &Build,
    data: &Lens,
    feature: Option<FeatureId>,
    input: Option<&Body>,
) -> Result<Body, Failure> {
    let first = owner(doc, data, feature)?;
    let pieces = first.pieces()?;
    let piece = pieces.get(data.piece as usize).ok_or("err_lens_piece")?;
    body(doc, built, first, feature, input, piece)
}

/// The solid of one piece of the lens `first`, in its place.
pub fn body(
    doc: &Document,
    built: &Build,
    first: &Lens,
    feature: Option<FeatureId>,
    input: Option<&Body>,
    piece: &Element,
) -> Result<Body, Failure> {
    let place = placement(doc, built, first, feature, input)?;
    let (made, faces) = solid::solid(piece, first.margin)?;
    let me = feature.unwrap_or(FeatureId(0));
    let name = |n: &u32| FaceName::new(me, Role::Side, ElementId(*n), 0);
    let faces = faces.iter().map(name).collect();
    Ok(Body::new(made.transformed(&place), faces))
}

/// Where the lens stands: its first surface on the plane, the light along the
/// normal.
fn placement(
    doc: &Document,
    built: &Build,
    data: &Lens,
    feature: Option<FeatureId>,
    input: Option<&Body>,
) -> Result<Transform, Failure> {
    let find = |r: &Reference| resolve(doc, built, input, feature, r).map_err(Failure::from);
    let (origin, x, z) = match &data.plane {
        None => (DVec3::ZERO, DVec3::X, DVec3::Z),
        Some(r) => match find(r)? {
            Geometry::Plane(p) => (p.origin, p.x, p.normal()),
            _ => return Err("err_lens_plane".into()),
        },
    };
    let through = match &data.center {
        None => DVec3::ZERO,
        Some(r) => find(r)?.point().ok_or("err_lens_center")?,
    };
    let foot = through - z * (through - origin).dot(z);
    let z = if data.reversed { -z } else { z };
    let turn = DMat3::from_cols(x, z.cross(x), z);
    Transform::from_parts(turn, foot).ok_or_else(|| "err_lens_plane".into())
}

/// The material of a piece: the glass of the library, or for a glass given by
/// its numbers plain glass under these numbers, by which studies of light
/// know it.
pub fn material_of(glass: &str) -> Option<Material> {
    let known = optics::glass::glass(glass).map_or(glass, |g| g.name);
    let library = match known {
        "Polycarbonate" => "PC",
        name => name,
    };
    material::builtin(library).or_else(|| {
        let mut plain = material::builtin("Glass")?;
        plain.name = known.to_owned();
        if let Some(data) = &mut plain.data {
            data.name = known.to_owned();
        }
        Some(plain)
    })
}

/// Gives the body of `feature` the material of its glass, where it has none
/// or still that of the glass it was before.
pub fn give_material(doc: &mut Document, feature: FeatureId, before: Option<&str>, glass: &str) {
    let Some(body) = doc.body_of(feature) else {
        return;
    };
    let target = Target::Body(body);
    let ours = before.and_then(material_of).map(|m| m.name);
    let own = doc.state.materials.own(target).map(|m| m.name.clone());
    if own.is_none() || own == ours {
        doc.state.materials.set(target, material_of(glass));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_optics::lens::rows::Row;

    #[test]
    fn a_row_that_makes_no_lens_says_why() {
        let of = |rows: Vec<Row>| Lens::new(LensRow { rows, stop: 0 }).pieces().err();
        let glass = |name: &str, d| Row::new(50.0, d, name, 20.0);
        let last = || Row::new(0.0, 0.0, "", 20.0);
        assert_eq!(of(vec![glass("N-BK7", 4.0), last()]), None);
        assert_eq!(of(vec![last(), last()]), Some("err_lens_empty"));
        assert_eq!(
            of(vec![glass("Cheese", 4.0), last()]),
            Some("err_lens_glass")
        );
        // The middle of the second lens stands inside the first one.
        let bent = || Row::new(-20.0, 0.1, "", 20.0);
        let into = vec![
            glass("F2", 4.0),
            bent(),
            Row::new(0.0, 3.0, "F2", 20.0),
            last(),
        ];
        assert_eq!(of(into), None);
        let out = Row::new(20.0, 0.1, "", 20.0);
        let into = vec![
            glass("F2", 4.0),
            out,
            Row::new(0.0, 3.0, "F2", 20.0),
            last(),
        ];
        assert_eq!(of(into), Some("err_lens_touch"));
    }

    #[test]
    fn the_glasses_of_the_built_in_rows_are_in_the_library() {
        for name in ["N-BK7", "F2", "N-LAK22", "N-F2", "PMMA", "Polycarbonate"] {
            let own = material_of(name).unwrap();
            assert!(own.usable_density().is_some());
            assert!(optics::glass::glass(&own.name).is_some(), "{name}");
        }
        assert_eq!(material_of("1.6/40").unwrap().name, "1.6/40");
    }

    #[test]
    fn a_lens_is_written_and_read_the_same() {
        let mut lens = Lens::new(LensRow::three_lenses());
        lens.margin = 1.5;
        let text = serde_json::to_string(&lens).unwrap();
        assert_eq!(serde_json::from_str::<Lens>(&text).unwrap(), lens);
        let next = Lens::piece_of(FeatureId(7), 2);
        let text = serde_json::to_string(&next).unwrap();
        assert_eq!(serde_json::from_str::<Lens>(&text).unwrap(), next);
    }
}

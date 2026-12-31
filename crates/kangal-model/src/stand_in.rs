// SPDX-License-Identifier: AGPL-3.0-or-later
//! A stand-in for a product (docs/design/large-products.md, "Stand-in"): one
//! mesh of what can be seen of it from outside, for a product around it or a
//! study of the air about it. Which triangles those are says
//! `kangal_voxel::skin`.

use crate::import::mesh::MeshData;
use glam::DVec3;
use kangal_mesh::{levels, MeshBody};
use kangal_voxel::skin::Skin;
use std::collections::HashMap;

/// What it is made of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    /// The triangles of the parts that can be seen, as they are: no body.
    #[default]
    Faces,
    /// A closed body that fills what cannot be reached.
    Body,
}

/// How it is made.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub kind: Kind,
    /// The side of the cubes the outside is found with, mm.
    pub cell: f64,
    /// Holes and gaps narrower than this count as shut, mm.
    pub shut: f64,
}

/// What the dialog leaves for the workspace (`Live::stand_in`).
#[derive(Clone, Debug, PartialEq)]
pub struct StandIn {
    pub mesh: MeshData,
}

/// The stand-in of the parts with these triangles, which face outwards. The
/// error is a text id.
pub fn made(triangles: &[[DVec3; 3]], s: &Settings) -> Result<MeshData, &'static str> {
    let sound = |v: f64| v.is_finite();
    if !(sound(s.cell) && s.cell > 0.0 && sound(s.shut) && s.shut >= 0.0) {
        return Err("err_stand_in_number");
    }
    if triangles.is_empty() {
        return Err("err_stand_in_nothing");
    }
    let shut = 0.5 * s.shut;
    let skin = Skin::new(triangles, s.cell, shut).map_err(|_| "err_stand_in_cells")?;
    let body = match s.kind {
        Kind::Faces => joined(triangles.iter().filter(|t| skin.shows(t, shut))),
        Kind::Body => {
            let (positions, triangles) = skin.border();
            let whole = MeshBody {
                positions,
                triangles,
            };
            // The steps of the cubes say nothing below half of one.
            let fewer = levels::coarser(&whole, &[], 0.5 * s.cell);
            fewer.map_or(whole, |(mesh, ..)| mesh)
        }
    };
    if body.triangles.is_empty() {
        return Err("err_stand_in_nothing");
    }
    Ok(MeshData {
        vertices: body.positions,
        triangles: body.triangles,
    })
}

/// Triangles with their common corners shared.
fn joined<'a>(triangles: impl Iterator<Item = &'a [DVec3; 3]>) -> MeshBody {
    let mut places: HashMap<[u64; 3], u32> = HashMap::new();
    let mut out = MeshBody::default();
    for t in triangles {
        let corners = t.map(|p| {
            let key = (p + DVec3::ZERO).to_array().map(f64::to_bits);
            *places.entry(key).or_insert_with(|| {
                out.positions.push(p);
                out.positions.len() as u32 - 1
            })
        });
        out.triangles.push(corners);
    }
    out
}

/// A side for the cubes of a box this long: some 150 along it, a number with
/// one digit.
pub fn cell_for(longest: f64) -> f64 {
    let fine = (longest / 150.0).max(0.01);
    let step = 10f64.powf(fine.log10().floor());
    (fine / step - 1e-9).ceil() * step
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube(lo: f64, hi: f64) -> Vec<[DVec3; 3]> {
        let mut out = Vec::new();
        for axis in 0..3 {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            for up in [false, true] {
                let at = |a: f64, b: f64| {
                    let mut p = [if up { hi } else { lo }; 3];
                    (p[u], p[v]) = (a, b);
                    DVec3::from(p)
                };
                let [a, b, c, d] = [at(lo, lo), at(hi, lo), at(hi, hi), at(lo, hi)];
                match up {
                    true => out.extend([[a, b, c], [a, c, d]]),
                    false => out.extend([[a, c, b], [a, d, c]]),
                }
            }
        }
        out
    }

    fn settings(kind: Kind) -> Settings {
        Settings {
            kind,
            cell: 1.0,
            shut: 0.0,
        }
    }

    #[test]
    fn what_is_inside_is_left_out() {
        let mut all = cube(0.0, 20.0);
        all.extend(cube(8.0, 12.0));
        let faces = made(&all, &settings(Kind::Faces)).unwrap();
        assert_eq!((faces.triangles.len(), faces.vertices.len()), (12, 8));
        let volume = faces.properties(1.0).volume.unwrap();
        assert!((volume - 8000.0).abs() < 1e-9);
    }

    #[test]
    fn a_body_is_closed_and_has_few_triangles() {
        let body = made(&cube(0.0, 20.0), &settings(Kind::Body)).unwrap();
        assert!(body.is_closed());
        // 400 squares on each side, that is 4800 triangles, were there.
        assert!(body.triangles.len() < 480, "{}", body.triangles.len());
        let volume = body.properties(1.0).volume.unwrap();
        assert!((volume / 8000.0 - 1.0).abs() < 0.05, "{volume}");
    }

    #[test]
    fn what_cannot_be_made_is_refused() {
        let all = cube(0.0, 20.0);
        let with = |cell, shut| {
            let kind = Kind::Faces;
            made(&all, &Settings { kind, cell, shut })
        };
        assert_eq!(with(0.0, 0.0), Err("err_stand_in_number"));
        assert_eq!(with(1.0, -1.0), Err("err_stand_in_number"));
        assert_eq!(with(0.001, 0.0), Err("err_stand_in_cells"));
        let nothing = made(&[], &settings(Kind::Faces));
        assert_eq!(nothing, Err("err_stand_in_nothing"));
    }

    #[test]
    fn the_side_of_a_cube_is_a_round_number() {
        assert!((cell_for(300.0) - 2.0).abs() < 1e-9);
        assert!((cell_for(1000.0) - 7.0).abs() < 1e-9);
        assert!((cell_for(0.1) - 0.01).abs() < 1e-9);
    }
}

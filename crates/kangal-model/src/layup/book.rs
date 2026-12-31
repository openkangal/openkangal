// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the workshop needs of every ply: its flat pattern, how much cloth,
//! how far it shears, and whether it fits on the roll.

use super::after::After;
use super::build::{Laid, CLOSE};
use glam::DVec3;
use kangal_layup::flat::Pattern;
use kangal_layup::{lap, ClothPiece, LayupError};

/// One line of the ply book. A ply that cannot be laid says why, and has no
/// pattern that could be cut.
#[derive(Clone, Debug, PartialEq)]
pub struct BookRow {
    /// The number of the ply, and which of its pieces.
    pub ply: usize,
    pub piece: usize,
    /// Of the ply, with the number of the piece when there are several.
    pub name: String,
    pub material: String,
    /// Degrees from the direction of the layup.
    pub angle: f64,
    pub laid: Result<Cut, LayupError>,
}

/// A ply or a piece of one, cut from the roll. The fibres of the pattern run along x.
#[derive(Clone, Debug, PartialEq)]
pub struct Cut {
    /// With its border, and with what it takes at its joints.
    pub pattern: Pattern,
    /// Of the cloth on the part, without borders and overlaps, mm².
    pub area: f64,
    /// kg.
    pub mass: f64,
    pub centre: DVec3,
    /// Money for that cloth, without waste; `None` when the material has no
    /// price.
    pub cost: Option<f64>,
    /// The largest shear in degrees and where it is.
    pub shear: f64,
    pub shear_at: DVec3,
    /// The shear passes the warning and the limit of the material.
    pub warned: bool,
    pub over: bool,
    /// The pattern is not wider than the roll; `None` when the width of the
    /// roll is not known.
    pub fits: Option<bool>,
    /// What later features leave of it; `None`: there are none.
    pub left: Option<Left>,
}

/// The cloth that stays on the finished part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Left {
    /// mm².
    pub area: f64,
    /// kg.
    pub mass: f64,
    /// Of the cloth as it was laid when nothing is left.
    pub centre: DVec3,
}

/// All plies laid from the same place with this mesh, piece by piece.
pub fn book(laid: &Laid, seed: DVec3, mesh: f64) -> Vec<BookRow> {
    book_after(laid, seed, mesh, None)
}

/// [`book`] with what the features after the layup leave of each.
pub fn book_after(laid: &Laid, seed: DVec3, mesh: f64, after: Option<&After>) -> Vec<BookRow> {
    let mut out = Vec::new();
    let cloths = laid.drape_all(seed, mesh);
    for ((n, name), cloth) in laid.names.iter().enumerate().zip(cloths) {
        let several = laid.pieces[n].len() > 1;
        let mut add = |piece: usize, laid_down| {
            out.push(BookRow {
                ply: n,
                piece,
                name: match several {
                    true => format!("{name}-{}", piece + 1),
                    false => name.clone(),
                },
                material: laid.materials[laid.plies[n].layer.material].name.clone(),
                angle: laid.plies[n].layer.angle,
                laid: laid_down,
            });
        };
        match cloth {
            Ok(cloth) => {
                for (k, piece) in cloth.pieces.iter().enumerate() {
                    let own = cut(laid, n, piece, after);
                    add(k, own.map_err(|e| laid.told(e, &[&piece.area], mesh)));
                }
            }
            Err(e) => add(0, Err(e)),
        }
    }
    out
}

fn cut(
    laid: &Laid,
    n: usize,
    piece: &ClothPiece,
    after: Option<&After>,
) -> Result<Cut, LayupError> {
    let ply = &laid.plies[n];
    let material = &laid.materials[ply.layer.material];
    let ClothPiece { area, net } = piece;
    let pattern = net.pattern(area)?.to_cut()?;
    let cloth = net.cloth(&pattern)?;
    let (shear, shear_at) = net.largest_shear(area).unwrap_or((0.0, net.seed()));
    let thickness = ply.layer.thickness.unwrap_or(material.thickness);
    let left = match after {
        Some(a) => {
            let own = a.cloth(laid, n, net, &pattern)?;
            Some(Left {
                area: own.map_or(0.0, |c| c.area),
                mass: own.map_or(0.0, |c| c.area) * thickness * material.density,
                centre: own.map_or(cloth.centre, |c| c.centre),
            })
        }
        None => None,
    };
    let joints = lap::joints(&laid.skin, &ply.area, area, CLOSE);
    let pattern = pattern.with(&joints, &laid.allowance)?;
    let [warning, limit] = material.shear_limits;
    Ok(Cut {
        area: cloth.area,
        mass: cloth.area * thickness * material.density,
        centre: cloth.centre,
        cost: material.cost.map(|c| c * cloth.area),
        shear,
        shear_at,
        warned: shear > warning,
        over: shear > limit,
        fits: material.widths().last().map(|w| pattern.fits(w + CLOSE)),
        pattern,
        left,
    })
}

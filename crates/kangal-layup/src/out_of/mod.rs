// SPDX-License-Identifier: AGPL-3.0-or-later
//! Plies out of a solid (docs/design/composites.md, "Out of a solid").
//!
//! The solid is the shape that is wanted; the plies are laid on a skin it begins
//! on. A ray along the normal says how high the solid stands over each place,
//! and a ply covers the places where that is enough for it. The ends of the
//! plies are level lines of the height, found on the solid itself.

mod cored;
mod cover;
mod grid;
mod heights;
mod line;
mod rim;
mod strip;
#[cfg(test)]
mod tests;

pub use cored::body as core_body;

use crate::area::Area;
use crate::error::LayupError;
use crate::skin::Skin;
use crate::zones::LaidPly;
use cover::{Band, Cover, Ground};
use grid::Grid;
use heights::Heights;
use kangal_composite::{Layer, PlyMaterial};
use kangal_kernel::brep::Solid;
use kangal_kernel::measure::solid_properties;
use kangal_kernel::solid_distance::SolidDistance;

/// Widest net over the skin, mm.
const NET: f64 = 2.0;

/// The finest net, mm.
const FINEST: f64 = 0.25;

/// How near the points of the rim follow its curves, mm.
const RIM_CLOSE: f64 = 0.01;

/// Pieces narrower than this are none, whatever is asked for, mm.
const NONE: f64 = 0.1;

/// The first ply of a solid that is filled does not reach where there is none,
/// mm.
const SOME: f64 = 1e-4;

/// A solid as high as a ply ends holds it, mm.
const FULL: f64 = 1e-6;

/// Heights that differ by less are the same one for plies squeezed to fit, mm.
const EVEN: f64 = 0.01;

/// More plies than this are refused.
const MOST: usize = 2000;

/// A core in the middle, where the solid is high enough for one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cored {
    /// Plies between the skin and the core.
    pub under: usize,
    /// It ends where it would be thinner, mm.
    pub least: f64,
}

/// How a solid is filled.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rule {
    /// How much of its thickness has to lie inside for a ply to reach a place:
    /// 1 all of it, a half its middle, 0 none, so that the solid is filled.
    pub inside: f64,
    /// Pieces of plies narrower than this are left out, mm.
    pub smallest: f64,
    /// Thickness on the far side that is laid from there, mm.
    pub left: f64,
    /// Plies that reach farther lie over the ones that end sooner.
    pub covered: bool,
    /// How much the thickness of a ply may change to make them come out even,
    /// as a share; 0: not at all.
    pub squeeze: f64,
    pub core: Option<Cored>,
}

impl Default for Rule {
    fn default() -> Rule {
        Rule {
            inside: 0.5,
            smallest: 10.0,
            left: 0.0,
            covered: false,
            squeeze: 0.0,
            core: None,
        }
    }
}

/// What became of the plies that were to be squeezed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Squeezed {
    #[default]
    NotAsked,
    /// Every ply is this times as thick as its material says.
    By(f64),
    /// It would take this factor, more than is allowed.
    TooMuch(f64),
    /// The solid is not as high everywhere.
    Uneven,
}

/// The core of a filled solid.
#[derive(Clone, Debug, PartialEq)]
pub struct Core {
    /// Where it lies, seen on the skin.
    pub areas: Vec<Area>,
    /// mm³.
    pub volume: f64,
    /// Thickness of the plies under it, mm.
    pub under: f64,
    /// The greatest height of the solid over it, mm.
    pub top: f64,
}

/// What is to be known of the plies.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Told {
    /// Of the solid, mm³.
    pub solid: f64,
    /// Of the plies, mm³.
    pub plies: f64,
    /// Pieces that are too small, and their volume.
    pub lost: (usize, f64),
    /// Material above a hollow, mm³: no ply reaches it.
    pub beyond: f64,
    /// Length over height where ends of plies follow each other closest, where
    /// the solid does not end with a wall.
    pub slope: Option<f64>,
    pub squeezed: Squeezed,
    pub core: Option<Core>,
}

/// The plies of a solid.
#[derive(Clone, Debug, PartialEq)]
pub struct Filled {
    pub plies: Vec<LaidPly>,
    /// What each of them is made of: pieces that do not hang together.
    pub pieces: Vec<Vec<Area>>,
    pub told: Told,
}

fn sound(rule: &Rule) -> Result<(), LayupError> {
    let share = (0.0..=1.0).contains(&rule.inside) && (0.0..1.0).contains(&rule.squeeze);
    let length = |v: f64| v.is_finite() && v >= 0.0;
    let core = rule
        .core
        .is_none_or(|c| c.least.is_finite() && c.least > 0.0);
    match share && length(rule.smallest) && length(rule.left) && core {
        true => Ok(()),
        false => Err(LayupError::Value(
            "a value of the filling is out of its range",
        )),
    }
}

/// The order of layers over and over.
struct Order<'a> {
    layers: &'a [Layer],
    thick: Vec<f64>,
}

impl<'a> Order<'a> {
    fn new(layers: &'a [Layer], materials: &[PlyMaterial]) -> Result<Order<'a>, LayupError> {
        let of = |l: &Layer| {
            let own = l
                .thickness
                .or(materials.get(l.material).map(|m| m.thickness));
            own.filter(|t| t.is_finite() && *t > 0.0)
        };
        let thick: Option<Vec<f64>> = layers.iter().map(of).collect();
        let thick = thick.filter(|t| !t.is_empty());
        let thick = thick.ok_or(LayupError::Value("a layer has no thickness"))?;
        Ok(Order { layers, thick })
    }

    fn thickness(&self, n: usize) -> f64 {
        self.thick[n % self.thick.len()]
    }

    /// Of the first `n` layers.
    fn sum(&self, n: usize) -> f64 {
        (0..n).map(|n| self.thickness(n)).sum()
    }

    /// The factor that makes a whole number of layers `height` thick: the number
    /// nearest to what fits, the smaller one right between two.
    fn even(&self, height: f64) -> f64 {
        let (mut n, mut below, mut sum) = (0, 0.0, 0.0);
        while sum < height && n < MOST {
            below = sum;
            sum += self.thickness(n);
            n += 1;
        }
        // Sums of thicknesses are not exact: half a layer over is right between.
        match below > 0.0 && height - below <= sum - height + 1e-9 {
            true => height / below,
            false => height / sum,
        }
    }
}

/// Fills `solid` with plies from the skin on: `layers` in their order over and
/// over, as often as they fit.
pub fn fill(
    skin: &Skin,
    solid: &Solid,
    layers: &[Layer],
    materials: &[PlyMaterial],
    rule: &Rule,
) -> Result<Filled, LayupError> {
    sound(rule)?;
    let order = Order::new(layers, materials)?;
    let asked = SolidDistance::new(solid).map_err(|e| LayupError::Body(e.to_string()))?;
    let heights = Heights {
        solid: &asked,
        skin,
    };
    let whole = Area::whole(skin, RIM_CLOSE)?;
    let least = rule.smallest.max(NONE);
    let net = match rule.smallest > 0.0 {
        true => NET.min(0.25 * least).max(FINEST),
        false => NET,
    };
    let grid = Grid::new(&heights, &whole, net)?;
    let highest = grid.highest() - rule.left;
    if !(highest > SOME) {
        return Err(LayupError::Value(
            "the solid does not stand on the surface: turn the layup over, or take a surface the solid begins on",
        ));
    }
    let ground = Ground {
        heights,
        grid,
        whole,
    };
    let mut told = Told {
        solid: solid_properties(solid).map_or(0.0, |p| p.volume),
        ..Told::default()
    };
    let factor = squeeze(&ground, &order, rule, &mut told);
    let top = highest + rule.left;
    // Above this height of the solid there is a core.
    let under = rule.core.map(|c| factor * order.sum(c.under));
    let from = match (rule.core, under) {
        (Some(c), Some(under)) => under + rule.left + c.least,
        _ => f64::INFINITY,
    };
    let (mut plies, mut pieces) = (Vec::new(), Vec::new());
    let mut z = 0.0;
    for n in 0.. {
        let t = factor * order.thickness(n);
        let low = (z + rule.inside * t - FULL).max(SOME) + rule.left;
        let high = match rule.core {
            Some(c) if n >= c.under => from,
            _ => f64::INFINITY,
        };
        if low >= top.min(high) {
            break;
        }
        if n == MOST {
            return Err(LayupError::Value(
                "more than 2000 plies: are they as thin as that?",
            ));
        }
        let cover = ground.cover(&Band { low, high })?;
        told.slope = match (told.slope, cover.slope) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        let kept = kept(cover, [z, z + t], least, &mut told)?;
        z += t;
        if kept.is_empty() {
            continue;
        }
        let layer = order.layers[n % order.layers.len()];
        plies.push(Layer {
            thickness: match told.squeezed {
                Squeezed::By(_) => Some(t),
                _ => layer.thickness,
            },
            ..layer
        });
        pieces.push(kept);
    }
    if plies.is_empty() {
        return Err(LayupError::Value(
            "no ply fits into the solid: thinner layers, or a smaller smallest ply",
        ));
    }
    if rule.covered && rule.core.is_none() {
        pieces.reverse();
    }
    told.beyond = beyond(&ground);
    if let Some(under) = under {
        let band = Band {
            low: from,
            high: f64::INFINITY,
        };
        told.core = cored::found(&ground, &band, [under, rule.left], least)?;
    }
    let area = |own: &Vec<Area>| match &own[..] {
        [one] => one.clone(),
        _ => Area::turned(own.iter().flat_map(|a| a.loops.clone()).collect(), false),
    };
    let plies = plies.into_iter().zip(&pieces);
    let plies = plies.map(|(layer, own)| LaidPly {
        layer,
        area: area(own),
    });
    Ok(Filled {
        plies: plies.collect(),
        pieces,
        told,
    })
}

/// The pieces of a ply that are large enough; what they weigh, and what the
/// others would, goes into `told`.
fn kept(
    cover: Cover,
    [low, high]: [f64; 2],
    least: f64,
    told: &mut Told,
) -> Result<Vec<Area>, LayupError> {
    let mut out = Vec::new();
    for part in cover.parts {
        let volume = part.size_at(0.5 * (low + high), high)? * (high - low);
        if part.width() < least - EVEN {
            told.lost.0 += 1;
            told.lost.1 += volume;
            continue;
        }
        told.plies += volume;
        out.push(part.area);
    }
    Ok(out)
}

/// The factor on the thickness of the plies.
fn squeeze(ground: &Ground, order: &Order, rule: &Rule, told: &mut Told) -> f64 {
    if rule.squeeze == 0.0 {
        return 1.0;
    }
    let heights = ground.grid.nodes.iter().map(|n| n.reach.height - rule.left);
    let own: Vec<f64> = heights.filter(|h| *h > SOME).collect();
    let low = own.iter().copied().fold(f64::INFINITY, f64::min);
    let high = own.iter().copied().fold(0.0, f64::max);
    if high - low > EVEN {
        told.squeezed = Squeezed::Uneven;
        return 1.0;
    }
    let factor = order.even(0.5 * (low + high));
    // The limit itself is allowed.
    if (factor - 1.0).abs() > rule.squeeze + 1e-9 {
        told.squeezed = Squeezed::TooMuch(factor);
        return 1.0;
    }
    told.squeezed = Squeezed::By(factor);
    factor
}

/// Material above hollows, by the heights at the points of the net.
fn beyond(ground: &Ground) -> f64 {
    let nodes = &ground.grid.nodes;
    let over = |t: &[usize; 3]| {
        let [a, b, c] = t.map(|n| nodes[n].spot.point);
        let mean = t.iter().map(|n| nodes[*n].reach.beyond).sum::<f64>() / 3.0;
        0.5 * (b - a).cross(c - a).length() * mean
    };
    ground.grid.tris.iter().map(over).sum()
}

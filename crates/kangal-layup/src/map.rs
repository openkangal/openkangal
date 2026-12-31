// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where which plies lie: the patches of a layup with the same laminate all
//! over, with their areas.

use crate::area::Area;
use crate::error::LayupError;
use crate::layered::{is_free_form, Layered, Part};
use crate::sample::Laid;
use crate::solid::{common, distinct, regions_of};
use glam::DVec3;
use kangal_kernel::body::extract_faces;
use kangal_kernel::brep::Solid;
use kangal_kernel::measure::sheet_properties;

/// The same plies all over.
#[derive(Clone, Debug)]
pub struct Patch {
    /// Their numbers from the skin up, from 0.
    pub plies: Vec<usize>,
    pub thickness: f64,
    /// On the skin, mm², together where it lies in several places.
    pub area: f64,
    /// A place in it, to stand a word on.
    pub at: DVec3,
    /// Where these plies lie; patches with more plies may lie in it.
    pub over: Solid,
}

fn area_of(sheet: &Solid) -> Result<f64, LayupError> {
    let known = sheet_properties(sheet);
    let known = known.map(|p| p.area);
    known.ok_or_else(|| LayupError::Body("a patch of plies has no area".into()))
}

/// The plies that have one of the areas `over`.
fn over_there(laid: &Laid, areas: &[&Area], over: &[usize]) -> Vec<usize> {
    let own = |n: &usize| {
        let at = areas.iter().position(|a| **a == laid.plies[*n].area);
        at.is_some_and(|at| over.contains(&at))
    };
    (0..laid.plies.len()).filter(own).collect()
}

/// The patches of a skin that is parted already. `None` where one of them is no
/// sheet on its own, as two cells that touch in a corner are.
fn parted(laid: &Laid, areas: &[&Area], own: &Layered) -> Option<Vec<Patch>> {
    let with_plies = own.parts.iter().filter(|p| !p.over.is_empty());
    let patch = |p: &Part| {
        let over = extract_faces(&own.sheet, &p.faces).ok()?.sheet;
        Some(Patch {
            plies: over_there(laid, areas, &p.over),
            thickness: p.height,
            area: area_of(&over).ok()?,
            at: p.at,
            over,
        })
    };
    let mut out = with_plies.map(patch).collect::<Option<Vec<_>>>()?;
    out.sort_by(|a, b| b.thickness.total_cmp(&a.thickness));
    Some(out)
}

/// All patches, the thickest first. Their areas times their thicknesses sum
/// up to the volume of the plies.
pub fn patches(laid: &Laid) -> Result<Vec<Patch>, LayupError> {
    let areas = distinct(laid);
    if areas.len() > 1 && is_free_form(laid.skin) {
        if let Some(own) = Layered::new(laid, &areas)
            .ok()
            .and_then(|l| parted(laid, &areas, &l))
        {
            return Ok(own);
        }
    }
    let mut regions = regions_of(laid, &areas)?;
    regions.sort_by_key(|r| std::cmp::Reverse(r.over.len()));
    // Largest sets of areas first: what lies under a smaller set holds them.
    let mut out: Vec<(Vec<usize>, Patch)> = Vec::new();
    for region in regions {
        let over = common(laid, &areas, &region.over)?;
        let more = |other: &&(Vec<usize>, Patch)| region.over.iter().all(|n| other.0.contains(n));
        let within: f64 = out.iter().filter(more).map(|o| o.1.area).sum();
        let area = (area_of(&over)? - within).max(0.0);
        let patch = Patch {
            plies: over_there(laid, &areas, &region.over),
            thickness: region.height,
            area,
            at: region.at,
            over,
        };
        out.push((region.over, patch));
    }
    let mut out: Vec<Patch> = out.into_iter().map(|o| o.1).collect();
    out.sort_by(|a, b| b.thickness.total_cmp(&a.thickness));
    Ok(out)
}

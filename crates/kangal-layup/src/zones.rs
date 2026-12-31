// SPDX-License-Identifier: AGPL-3.0-or-later
//! Plies from zones on a skin, running out one after another.

use crate::area::Area;
use crate::border::{borders, outline, Border};
use crate::error::LayupError;
use crate::moved::moved;
use crate::skin::Skin;
use crate::strip::{Part, Strip};
use kangal_composite::zones::{plies_from_zones, steps_in, Ending, ZonePly};
use kangal_composite::{Layer, PlyMaterial, Stack};
use serde::{Deserialize, Serialize};

/// A zone: where, and its laminate from the skin up.
#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    pub area: Area,
    pub stack: Stack,
}

/// How plies end between two zones.
#[derive(Clone, Debug, PartialEq)]
pub struct RunOut {
    /// Length over height: 20 for 1:20; 0 lets all of them end at the border.
    pub slope: f64,
    /// From one end to the next, mm, in place of the slope; the last one
    /// counts for all that follow. Empty: the slope.
    pub lengths: Vec<f64>,
    pub order: Ending,
    /// Plies equally far from the middle end together, as symmetric laminates
    /// want it.
    pub paired: bool,
    /// Sides of zones that run this close to each other are one border.
    pub close: f64,
}

impl Default for RunOut {
    fn default() -> RunOut {
        RunOut {
            slope: 20.0,
            lengths: Vec::new(),
            order: Ending::Inner,
            paired: true,
            close: 0.05,
        }
    }
}

/// A ply with its shape.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LaidPly {
    pub layer: Layer,
    pub area: Area,
}

fn thickness(layer: &Layer, materials: &[PlyMaterial]) -> Result<f64, LayupError> {
    let unknown = LayupError::Value("a layer names a material that is not there");
    let material = materials.get(layer.material).ok_or(unknown)?;
    Ok(layer.thickness.unwrap_or(material.thickness))
}

impl RunOut {
    fn check(&self) -> Result<(), LayupError> {
        let sound = |v: &f64| *v >= 0.0 && v.is_finite();
        if !(sound(&self.slope) && self.close > 0.0) {
            return Err(LayupError::Value("the slope is a length over a height"));
        }
        if !self.lengths.iter().all(sound) {
            return Err(LayupError::Value(
                "the length from one end of a ply to the next is 0 or more",
            ));
        }
        Ok(())
    }
}

/// How far beyond the border each ply runs that ends between two zones: the
/// height already lost there times the slope, or the lengths given.
fn run_out(
    plies: &[ZonePly],
    thick: usize,
    thin: usize,
    rule: &RunOut,
    heights: &[f64],
) -> Vec<f64> {
    let steps = steps_in(plies, thick, thin, rule.order, rule.paired);
    if let Some(last) = rule.lengths.last() {
        let length = |n: usize| rule.lengths.get(n).unwrap_or(last);
        let to = |s: usize| -> f64 { (0..s).map(length).sum() };
        return steps.iter().map(|s| s.map_or(0.0, to)).collect();
    }
    let lost = |step: usize| -> f64 {
        let before = steps.iter().zip(heights);
        before
            .filter(|(s, _)| s.is_some_and(|s| s < step))
            .map(|(_, h)| h)
            .sum()
    };
    steps
        .iter()
        .map(|s| s.map_or(0.0, |s| rule.slope * lost(s)))
        .collect()
}

/// The plies of the zones from the skin up. Inside its border every zone has
/// its whole laminate; the plies it has more than its neighbour run out over
/// that one.
pub fn plies(
    skin: &Skin,
    zones: &[Zone],
    materials: &[PlyMaterial],
    rule: &RunOut,
) -> Result<Vec<LaidPly>, LayupError> {
    rule.check()?;
    let stacks: Vec<Stack> = zones.iter().map(|z| z.stack.clone()).collect();
    let areas: Vec<&Area> = zones.iter().map(|z| &z.area).collect();
    let over = Over {
        areas: &areas,
        plies: &plies_from_zones(&stacks),
        materials,
        rule: &|_, _| rule.clone(),
        strips: &[],
    };
    Ok(over.lay(skin)?.0)
}

/// Plies told by the zones they lie in, from the skin up.
pub struct Over<'a> {
    pub areas: &'a [&'a Area],
    pub plies: &'a [ZonePly],
    pub materials: &'a [PlyMaterial],
    /// How plies end from one zone into another.
    pub rule: &'a dyn Fn(usize, usize) -> RunOut,
    /// Areas that are strips between two zones, each with the share of its
    /// width that is left free of ends at both borders. No ply names them.
    pub strips: &'a [(usize, f64)],
}

/// The plies that end within a strip.
struct Spread {
    /// Its number among the areas.
    zone: usize,
    strip: Strip,
    /// For each ply that ends in it from which zone it comes and at what share
    /// of the way it ends.
    ends: Vec<Option<(usize, f64)>>,
}

/// Plies that end in one place.
#[derive(Clone, Debug, PartialEq)]
pub struct End {
    /// Their numbers from the skin up, from 0.
    pub plies: Vec<usize>,
    /// How far beyond the border, mm.
    pub at: f64,
    /// What the laminate loses there, mm.
    pub height: f64,
}

/// What ends from one zone into its neighbour.
#[derive(Clone, Debug, PartialEq)]
pub struct Ends {
    pub thick: usize,
    pub thin: usize,
    pub ends: Vec<End>,
    /// One of them is the first or the last ply of the thicker zone, which
    /// should run through.
    pub outermost: bool,
    /// The last one runs beyond the thinner zone.
    pub too_narrow: bool,
}

impl Ends {
    /// Length over height, the steepest of all steps; `None` with one step.
    pub fn slope(&self) -> Option<f64> {
        let steps = self.ends.windows(2);
        let each = steps.map(|w| (w[1].at - w[0].at) / w[0].height);
        each.min_by(f64::total_cmp)
    }

    /// The most plies that end in one place.
    pub fn most(&self) -> usize {
        let each = self.ends.iter().map(|e| e.plies.len());
        each.max().unwrap_or(0)
    }
}

impl Over<'_> {
    /// Which plies run through each strip, which end in it, and where.
    fn spread(
        &self,
        borders: &[Border],
        plies: &mut [ZonePly],
        heights: &[f64],
        told: &mut Vec<Ends>,
    ) -> Result<Vec<Spread>, LayupError> {
        let mut out = Vec::new();
        for &(zone, margin) in self.strips {
            if !(0.0..0.5).contains(&margin) {
                let why = "the free share of a strip is 0 or more and less than a half";
                return Err(LayupError::Value(why));
            }
            let strip = Strip::new(zone, self.areas, borders)?;
            let (zones, width) = (strip.zones, strip.width());
            if self.strips.iter().any(|s| zones.contains(&s.0)) {
                return Err(LayupError::Value("two strips lie beside each other"));
            }
            let mut ends_at = vec![None; plies.len()];
            for [thick, thin] in [zones, [zones[1], zones[0]]] {
                let rule = (self.rule)(thick, thin);
                let steps = steps_in(plies, thick, thin, rule.order, rule.paired);
                let last = steps.iter().flatten().max().copied().unwrap_or(0);
                let share = |step: usize| match last {
                    0 => 0.5,
                    n => margin + (1.0 - 2.0 * margin) * step as f64 / n as f64,
                };
                for (n, step) in steps.iter().enumerate() {
                    if let Some(step) = step {
                        ends_at[n] = Some((thick, share(*step)));
                    }
                }
                let at = |s: &Option<usize>| s.map_or(0.0, |s| width * share(s));
                let runs: Vec<f64> = steps.iter().map(at).collect();
                told.push(ends(plies, [thick, thin], &runs, heights, false));
            }
            out.push(Spread {
                zone,
                strip,
                ends: ends_at,
            });
        }
        // Afterwards, so that no strip stands among the zones above.
        for s in &out {
            for ply in plies.iter_mut() {
                if s.strip.zones.iter().all(|z| ply.zones.contains(z)) {
                    ply.zones.push(s.zone);
                    ply.zones.sort_unstable();
                }
            }
        }
        Ok(out)
    }

    /// The plies with their shapes, and what ends at each border.
    pub fn lay(&self, skin: &Skin) -> Result<(Vec<LaidPly>, Vec<Ends>), LayupError> {
        let areas = self.areas;
        let mut plies = self.plies.to_vec();
        let heights = plies
            .iter()
            .map(|p| thickness(&p.layer, self.materials))
            .collect::<Result<Vec<_>, _>>()?;
        let close = RunOut::default().close;
        let borders = borders(areas, close);
        let mut told: Vec<Ends> = Vec::new();
        let spread = self.spread(&borders, &mut plies, &heights, &mut told)?;
        let is_strip = |zone: usize| spread.iter().any(|s| s.zone == zone);
        // How far each ply runs over the border from one zone to another.
        let mut runs: Vec<([usize; 2], Vec<f64>)> = Vec::new();
        for b in &borders {
            let Some(thin) = b.neighbour else { continue };
            let pair = [b.area, thin];
            // What ends there does so along the lines of the strip.
            if pair.iter().any(|z| is_strip(*z)) {
                continue;
            }
            if runs.iter().all(|r| r.0 != pair) {
                let rule = (self.rule)(pair[0], pair[1]);
                rule.check()?;
                runs.push((pair, run_out(&plies, pair[0], pair[1], &rule, &heights)));
            }
            let own = &runs[runs.iter().position(|r| r.0 == pair).unwrap_or(0)].1;
            let far = own.iter().copied().fold(0.0, f64::max);
            let narrow = runs_beyond(skin, b, far, areas[thin]);
            match told.iter_mut().find(|t| [t.thick, t.thin] == pair) {
                Some(known) => known.too_narrow |= narrow,
                None => told.push(ends(&plies, pair, own, &heights, narrow)),
            }
        }
        told.retain(|t| !t.ends.is_empty());
        let mut out = Vec::new();
        for (n, ply) in plies.iter().enumerate() {
            if ply.zones.is_empty() {
                return Err(LayupError::Value("a ply lies in no zone"));
            }
            // The part of each strip that this ply reaches over.
            let mut zones = ply.zones.clone();
            let mut parts: Vec<(usize, Area)> = Vec::new();
            for s in &spread {
                let Some((from, share)) = s.ends[n] else {
                    continue;
                };
                match s.strip.part(skin, from, share, 0.2 * close)? {
                    Part::Nothing => continue,
                    Part::Whole => {}
                    Part::Some(own) => parts.push((s.zone, own)),
                }
                zones.push(s.zone);
            }
            zones.sort_unstable();
            let part = |k: usize| parts.iter().find(|p| p.0 == k).map(|p| &p.1);
            let own: Vec<&Area> = (areas.iter().enumerate())
                .map(|(k, a)| part(k).unwrap_or(a))
                .collect();
            let cut = (!parts.is_empty()).then(|| crate::border::borders(&own, close));
            let borders = cut.as_ref().unwrap_or(&borders);
            let rings = outline(borders, &zones, close)?;
            let distance = |b: &Border| {
                let pair = b.neighbour.map(|thin| [b.area, thin]);
                let own = runs.iter().find(|r| Some(r.0) == pair);
                own.map_or(0.0, |r| r.1[n])
            };
            out.push(LaidPly {
                layer: ply.layer,
                area: moved(skin, &own, &rings, distance, close)?,
            });
        }
        Ok((out, told))
    }
}

/// Does what runs `far` over a border leave the zone behind it?
fn runs_beyond(skin: &Skin, border: &Border, far: f64, thin: &Area) -> bool {
    let p = &border.side.points;
    far > 0.0
        && p.windows(2).any(|w| {
            let from = skin.at(w[0].lerp(w[1], 0.5), None);
            let out = (w[1] - w[0]).cross(from.normal);
            let (to, _) = skin.walk(from, out, far);
            !thin.contains(to.point, to.normal)
        })
}

fn ends(
    plies: &[ZonePly],
    [thick, thin]: [usize; 2],
    runs: &[f64],
    heights: &[f64],
    too_narrow: bool,
) -> Ends {
    let has = |n: &usize, zone: usize| plies[*n].zones.contains(&zone);
    let inside: Vec<usize> = (0..plies.len()).filter(|n| has(n, thick)).collect();
    let ending: Vec<usize> = inside.iter().copied().filter(|n| !has(n, thin)).collect();
    let mut ends: Vec<End> = Vec::new();
    for n in &ending {
        match ends.iter_mut().find(|e| (e.at - runs[*n]).abs() < 1e-9) {
            Some(e) => {
                e.plies.push(*n);
                e.height += heights[*n];
            }
            None => ends.push(End {
                plies: vec![*n],
                at: runs[*n],
                height: heights[*n],
            }),
        }
    }
    ends.sort_by(|a, b| a.at.total_cmp(&b.at));
    let outer = [inside.first(), inside.last()];
    let outermost = outer.into_iter().flatten().any(|n| ending.contains(n));
    Ends {
        thick,
        thin,
        ends,
        outermost,
        too_narrow,
    }
}

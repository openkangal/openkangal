// SPDX-License-Identifier: AGPL-3.0-or-later
//! The labels of a picture: its largest and smallest value and its largest
//! local peaks.

use super::scene::{Mark, Moving, Scene};
use super::surface::Surface;
use super::values::Values;
use super::Words;
use crate::analysis::{Picture, StressPeaks};
use crate::analysis_fields::{Skin, Step};
use crate::i18n::tr;
use glam::DVec3;

/// Peaks are at least this part of the part's diagonal from each other.
const APART: f64 = 0.04;
/// Places nearer than this part of it are the same.
const SAME: f64 = 0.01;

/// Where the labels of a picture can stand.
pub(super) struct Places<'a> {
    pub(super) skin: &'a Skin,
    pub(super) step: &'a Step,
    /// The value of every node, when the whole part is shown.
    pub(super) nodes: Option<&'a Vec<f64>>,
    pub(super) surface: &'a Surface,
    /// Where the stress is highest, of a picture of what follows from it.
    pub(super) high: Option<&'a StressPeaks>,
}

impl Places<'_> {
    /// Is the peak at `at` one that belongs to the model and not to the part?
    fn is_false(&self, at: DVec3) -> bool {
        let (low, high) = self.skin.bounds();
        let near = SAME * low.distance(high);
        let mut all = self.high.iter().flat_map(|h| &h.highest);
        all.any(|p| p.is_false() && at.distance(DVec3::from(p.at)) <= near)
    }

    /// Every place that has a value, with it.
    fn all(&self) -> Vec<(Moving, f64)> {
        let place = |(at, by): (&DVec3, &DVec3)| Moving { at: *at, by: *by };
        let s = self.surface;
        let on_surface = s.at.iter().zip(&s.moves).map(place);
        let mut out: Vec<_> = on_surface.zip(s.values.iter().copied()).collect();
        if let Some(values) = self.nodes {
            let nodes = self.skin.nodes.iter().zip(&self.step.displacement);
            out.extend(nodes.map(place).zip(values.iter().copied()));
        }
        out.retain(|(_, v)| v.is_finite());
        out
    }
}

/// Adds the labels `picture` asks for.
pub(super) fn add(
    scene: &mut Scene,
    places: &Places,
    picture: &Picture,
    values: &Values,
    words: &Words,
) {
    let text = |v: f64| words.format.result(values.what, v);
    let doubt = |at: DVec3| match places.is_false(at) {
        true => tr(words.lang, "ana_mark_false"),
        false => "",
    };
    if picture.extremes {
        let all = places.all();
        let order = |a: &&(Moving, f64), b: &&(Moving, f64)| a.1.total_cmp(&b.1);
        let found = [
            ("ana_largest", all.iter().max_by(order)),
            ("ana_smallest", all.iter().min_by(order)),
        ];
        for (key, place) in found {
            scene.marks.extend(place.map(|(place, v)| Mark {
                place: *place,
                text: format!("{} {}{}", tr(words.lang, key), text(*v), doubt(place.at)),
            }));
        }
    }
    let peaks = peaks_on(places.surface, picture.peaks as usize, values.small_is_bad);
    for (i, peak) in peaks.iter().enumerate() {
        scene.marks.push(Mark {
            place: peak.place,
            text: format!("{}: {}{}", i + 1, text(peak.value), doubt(peak.place.at)),
        });
    }
}

/// A place where the value is larger than all around it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Peak {
    pub(crate) place: Moving,
    pub(crate) value: f64,
}

/// The `count` largest peaks of `values` on the skin; the smallest ones when
/// `small_is_bad`.
pub(crate) fn peaks_of(skin: &Skin, step: &Step, values: &Values, count: usize) -> Vec<Peak> {
    let surface = Surface::of_skin(skin, step, Some(values));
    peaks_on(&surface, count, values.small_is_bad)
}

fn peaks_on(surface: &Surface, count: usize, small: bool) -> Vec<Peak> {
    if count == 0 || surface.values.is_empty() {
        return Vec::new();
    }
    let high = |n: u32| {
        let v = surface.values[n as usize];
        if small {
            -v
        } else {
            v
        }
    };
    // A corner lower than one beside it is no peak.
    let mut top = vec![false; surface.at.len()];
    for t in &surface.triangles {
        t.iter().for_each(|n| top[*n as usize] = true);
    }
    for t in &surface.triangles {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            if high(a) < high(b) {
                top[a as usize] = false;
            } else if high(b) < high(a) {
                top[b as usize] = false;
            }
        }
    }
    let mut found: Vec<u32> = (0..surface.at.len() as u32)
        .filter(|n| top[*n as usize] && surface.values[*n as usize].is_finite())
        .collect();
    found.sort_by(|a, b| high(*b).total_cmp(&high(*a)));
    let first = surface.at.first().copied().unwrap_or(DVec3::ZERO);
    let bounds = (surface.at.iter()).fold((first, first), |(l, h), p| (l.min(*p), h.max(*p)));
    let apart = APART * bounds.0.distance(bounds.1);
    let mut out: Vec<Peak> = Vec::new();
    for n in found {
        if out.len() == count {
            break;
        }
        let at = surface.at[n as usize];
        if out.iter().all(|p| p.place.at.distance(at) >= apart) {
            out.push(Peak {
                place: Moving {
                    at,
                    by: surface.moves[n as usize],
                },
                value: surface.values[n as usize],
            });
        }
    }
    out
}

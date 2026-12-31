// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the drill does to each part of the stack: which are drilled, how wide,
//! where the head sits and where the thread is.

use crate::product::{ComponentId, Placement};
use crate::product_cuts::{met_by, CutTarget, PartHere, ProductCut};
use crate::screw_holes::{Fit, ScrewSize, SCREWS};
use crate::thread;
use glam::DVec3;

/// Less material than this in the drill's way: the rim only grazes the part.
const GRAZED: f64 = 0.5;

/// A part of the stack.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Line {
    pub(super) path: Vec<ComponentId>,
    pub(super) name: String,
    pub(super) at: Placement,
    pub(super) on: bool,
    /// The user said whether it is drilled.
    pub(super) said: bool,
    /// A diameter typed for it.
    pub(super) own: Option<f64>,
    /// Where the first hole goes through it; none: not met any more.
    pub(super) span: Option<[f64; 2]>,
    pub(super) grazed: bool,
}

/// The sizes asked for.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Sizes {
    pub(super) screw: Option<usize>,
    pub(super) fit: Fit,
    /// Without a screw.
    pub(super) diameter: f64,
    pub(super) tapped: bool,
    pub(super) head: bool,
    /// How deep into the last part; none: through.
    pub(super) depth: Option<f64>,
}

impl Default for Sizes {
    fn default() -> Sizes {
        Sizes {
            screw: None,
            fit: Fit::Normal,
            diameter: 8.0,
            tapped: false,
            head: false,
            depth: None,
        }
    }
}

impl Sizes {
    pub(super) fn screw(&self) -> Option<&'static ScrewSize> {
        SCREWS.get(self.screw?)
    }

    /// The hole for the thread of the screw.
    pub(super) fn tapping(&self) -> Option<f64> {
        let name = self.screw()?.name;
        let sizes = thread::table(crate::doc::ThreadStandard::MetricCoarse);
        let size = sizes.iter().find(|t| t.name == name)?;
        Some(size.tap_drill())
    }

    /// The hole a part gets that the screw passes through.
    pub(super) fn clear(&self) -> f64 {
        self.screw()
            .map_or(self.diameter, |s| s.clearance[self.fit as usize])
    }

    /// The diameter of the hole in the `k`-th of `n` parts drilled.
    pub(super) fn of(&self, k: usize, n: usize) -> f64 {
        let tapped = self.tapped && n > 1 && k + 1 == n;
        let thread = tapped.then(|| self.tapping()).flatten();
        thread.unwrap_or_else(|| self.clear())
    }

    /// The seat of the head in the first part.
    pub(super) fn seat(&self) -> Option<[f64; 2]> {
        self.screw()
            .filter(|_| self.head)
            .and_then(|s| s.counterbore)
    }
}

/// The parts met at `points`, with what was said of them before.
pub(super) fn lines(
    here: &[PartHere],
    points: &[DVec3],
    dir: DVec3,
    diameter: f64,
    before: &[Line],
) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    for p in points {
        for m in met_by(here, *p, dir, diameter) {
            let part = &here[m.index];
            let grazed = m.filled < GRAZED;
            if let Some(l) = out.iter_mut().find(|l| l.path == part.path) {
                if l.grazed && !grazed {
                    l.grazed = false;
                    l.on |= !l.said && !part.hidden;
                }
                continue;
            }
            let was = before.iter().find(|l| l.path == part.path);
            let said = was.is_some_and(|l| l.said);
            out.push(Line {
                path: part.path.clone(),
                name: part.name.clone(),
                at: Placement::from_transform(&part.at),
                on: match was {
                    Some(l) if said => l.on,
                    _ => !grazed && !part.hidden,
                },
                said,
                own: was.and_then(|l| l.own),
                span: Some(m.span),
                grazed,
            });
        }
    }
    let first = |l: &Line| l.span.map_or(f64::INFINITY, |s| s[0]);
    out.sort_by(|a, b| first(a).total_cmp(&first(b)));
    // A part that was asked for stays, even when the drill misses it now.
    for l in before.iter().filter(|l| l.said && l.on) {
        if !out.iter().any(|o| o.path == l.path) {
            out.push(Line {
                span: None,
                ..l.clone()
            });
        }
    }
    out
}

/// What each drilled line becomes.
pub(super) fn targets(lines: &[Line], sizes: &Sizes) -> Vec<CutTarget> {
    let on: Vec<&Line> = lines.iter().filter(|l| l.on).collect();
    let n = on.len();
    (on.iter().enumerate())
        .map(|(k, l)| CutTarget {
            path: l.path.clone(),
            diameter: l.own.unwrap_or_else(|| sizes.of(k, n)),
            depth: sizes.depth.filter(|_| k + 1 == n),
            head: sizes.seat().filter(|_| k == 0),
            at: l.at,
        })
        .collect()
}

/// The sizes and lines a cut was made from.
pub(super) fn read(cut: &ProductCut, here: &[PartHere]) -> (Sizes, Vec<Line>) {
    let (first, last) = (cut.targets.first(), cut.targets.last());
    let mut sizes = Sizes {
        screw: cut
            .screw
            .as_ref()
            .and_then(|name| SCREWS.iter().position(|s| s.name == name)),
        tapped: cut.tapped,
        diameter: first.map_or(8.0, |t| t.diameter),
        head: first.is_some_and(|t| t.head.is_some()),
        depth: last.and_then(|t| t.depth),
        ..Sizes::default()
    };
    if let (Some(s), Some(t)) = (sizes.screw(), first) {
        let same = |f: &Fit| (s.clearance[*f as usize] - t.diameter).abs() < 1e-9;
        sizes.fit = Fit::ALL.into_iter().find(same).unwrap_or(Fit::Normal);
    }
    let n = cut.targets.len();
    let line = |(k, t): (usize, &CutTarget)| {
        let part = here.iter().find(|h| h.path == t.path);
        Line {
            path: t.path.clone(),
            name: part.map_or(String::new(), |h| h.name.clone()),
            at: part.map_or(t.at, |h| Placement::from_transform(&h.at)),
            on: true,
            said: true,
            own: Some(t.diameter).filter(|d| (d - sizes.of(k, n)).abs() > 1e-9),
            span: None,
            grazed: false,
        }
    };
    let lines = cut.targets.iter().enumerate().map(line).collect();
    (sizes, lines)
}

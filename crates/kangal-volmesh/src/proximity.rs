// SPDX-License-Identifier: AGPL-3.0-or-later
//! Proximity sizing: at least `n` elements across thin walls, and elements
//! no longer than an `n`-th of a narrow gap on both of its faces.
//!
//! The thickness measured by [`crate::thickness`] becomes sources of the
//! size field: a thin piece of a face, the same piece moved to the opposite
//! face and, through a wall, copies between them, so that the size does not
//! grow back inside the wall. Between sources the growth rate of the size
//! field smooths the sizes.
//!
//! Design: `docs/design/proximity-sizing.md`.

use crate::thickness::{keep_thinnest, Hit, Plan, Probe, Space, Thickness};
use glam::DVec3;
use kangal_geom::brep::Solid;
use kangal_geom::geom::Mesh;
use std::collections::BTreeMap;

/// A skin edge is split when it is longer than this many times the size.
const EDGE_OVER_SIZE: f64 = 1.3;

/// Where two faces meet at a small angle no size makes `n` elements fit;
/// sizes there stop at this part of the global size.
const SHARP_FLOOR: f64 = 0.1;

/// What the sizes are worked out from.
#[derive(Clone, Copy, Debug)]
pub struct ProximitySpec {
    /// Elements wanted across, at least 1.
    pub elements: u32,
    /// Global size of the mesh.
    pub size: f64,
    /// Smallest size of the mesh.
    pub min_size: f64,
    /// Growth rate of the size field.
    pub growth: f64,
}

/// A triangle with its own size, for the size field.
#[derive(Clone, Copy, Debug)]
pub struct SizeSource {
    pub tri: [DVec3; 3],
    pub size: f64,
}

/// A pair of faces between which the wanted elements do not fit.
#[derive(Clone, Copy, Debug)]
pub struct Unmet {
    /// The thinnest place.
    pub thinnest: Thickness,
    pub wanted: u32,
    /// Elements to expect there with the smallest size allowed.
    pub expected: u32,
    /// The faces meet at a small angle: the thickness runs out to zero and
    /// a smaller size would not help.
    pub sharp: bool,
}

/// What proximity sizing did.
#[derive(Clone, Debug, Default)]
pub struct ProximityReport {
    /// Elements wanted across.
    pub wanted: u32,
    /// The thinnest wall or gap that made the mesh finer.
    pub thinnest: Option<Thickness>,
    /// Where the wish could not be met, thinnest first.
    pub unmet: Vec<Unmet>,
}

impl ProximitySpec {
    /// The size a wall or a gap of thickness `t` asks for.
    ///
    /// In the refined mesh a skin edge is at most 1.3 and an inner edge at
    /// most 1.6 times the size. With `t / 2(n - 1)` a chain of `n - 1` edges
    /// therefore cannot reach from face to face, also with the tenth the
    /// size grows between two sources. A gap holds no elements: its faces
    /// get the size `t / n`.
    pub fn wanted_size(&self, space: Space, t: f64) -> f64 {
        t / self.divisor(space)
    }

    fn divisor(&self, space: Space) -> f64 {
        let n = f64::from(self.elements.max(1));
        match space {
            Space::Wall => (2.0 * (n - 1.0)).max(1.0),
            Space::Gap => n,
        }
    }

    /// The smallest size that still changes the mesh: edges up to twice
    /// `min_size` are never split.
    fn floor(&self) -> f64 {
        2.0 * self.min_size / EDGE_OVER_SIZE
    }

    /// The size used for `hit`.
    fn size_at(&self, hit: &Hit) -> f64 {
        let floor = if hit.sharp {
            self.min_size.max(SHARP_FLOOR * self.size)
        } else {
            self.min_size
        };
        self.wanted_size(hit.space, hit.t).max(floor)
    }

    /// Elements across `t` with the smallest size allowed.
    fn expected(&self, space: Space, t: f64) -> u32 {
        let fit = t / self.floor();
        let n = match space {
            Space::Wall => 1.0 + (0.5 * fit * (1.0 + 1e-9)).floor(),
            Space::Gap => (fit * (1.0 + 1e-9)).floor().max(1.0),
        };
        n.min(f64::from(self.elements)) as u32
    }
}

/// The size sources of `solid`, and where they are not enough. `tess` is a
/// triangulation of the solid with outward normals. A solid whose walls and
/// gaps already hold the wanted elements at the global size gives none.
pub fn proximity_sources(
    solid: &Solid,
    tess: &Mesh,
    spec: &ProximitySpec,
) -> (Vec<SizeSource>, ProximityReport) {
    let probe = Probe::new(solid, tess);
    let plan = Plan {
        spaces: &[Space::Wall, Space::Gap],
        spacing: probe.spacing(spec.size),
        limit: |space| 0.999 * spec.size * spec.divisor(space),
        resolve: |h: &Hit| 2.0 * spec.size_at(h),
    };
    let mut sources = Vec::new();
    let mut thinnest: Option<Hit> = None;
    let mut unmet: BTreeMap<_, Hit> = BTreeMap::new();
    probe.walk(
        &plan,
        |hit| {
            if !hit.sharp && thinnest.is_none_or(|h| hit.t < h.t) {
                thinnest = Some(*hit);
            }
            if spec.expected(hit.space, hit.t) < spec.elements {
                keep_thinnest(&mut unmet, *hit);
            }
        },
        |tri, hit| {
            let size = spec.size_at(hit);
            let layers = match hit.space {
                // Between two layers the size grows by a tenth at most.
                Space::Wall => (hit.t / size * 5.0 * (spec.growth - 1.0))
                    .ceil()
                    .clamp(1.0, 64.0) as usize,
                Space::Gap => 1,
            };
            for k in 0..=layers {
                let shift = hit.dir * (hit.t * k as f64 / layers as f64);
                sources.push(SizeSource {
                    tri: tri.map(|p| p + shift),
                    size,
                });
            }
        },
    );
    let mut unmet: Vec<Unmet> = unmet
        .into_values()
        .map(|h| Unmet {
            thinnest: h.thickness(),
            wanted: spec.elements,
            expected: spec.expected(h.space, h.t),
            sharp: h.sharp,
        })
        .collect();
    unmet.sort_by(|a, b| a.thinnest.value.total_cmp(&b.thinnest.value));
    let report = ProximityReport {
        wanted: spec.elements,
        thinnest: thinnest.map(|h| h.thickness()),
        unmet,
    };
    (sources, report)
}

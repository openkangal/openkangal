// SPDX-License-Identifier: AGPL-3.0-or-later
//! The live section: planes that cut the picture of the model, not the
//! model (docs/design/view-display.md, "Live section").

use glam::DVec3;
use kangal_kernel::geom::Ray;

/// How many planes cut at once.
pub const MAX_CUTS: usize = 3;

/// One cutting plane. What lies on the side of `normal` is taken away.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut {
    pub on: bool,
    pub origin: DVec3,
    /// Unit length.
    pub normal: DVec3,
    /// The plane stands this far along `normal` from `origin`, mm.
    pub offset: f64,
    pub flip: bool,
}

impl Cut {
    /// A plane square to `normal` through `origin`; `None` for a direction
    /// without length.
    pub fn new(origin: DVec3, normal: DVec3) -> Option<Cut> {
        let normal = normal.try_normalize()?;
        Some(Cut {
            on: true,
            origin,
            normal,
            offset: 0.0,
            flip: false,
        })
    }

    /// A point of the plane, where its handle is.
    pub fn at(&self) -> DVec3 {
        self.origin + self.normal * self.offset
    }

    /// The direction towards what is kept.
    pub fn kept(&self) -> DVec3 {
        if self.flip {
            self.normal
        } else {
            -self.normal
        }
    }

    /// How far `p` is inside what the plane keeps; negative: taken away.
    pub fn depth(&self, p: DVec3) -> f64 {
        (p - self.at()).dot(self.kept())
    }
}

/// What several planes leave.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Keep {
    /// What every plane keeps: a slice, a block.
    #[default]
    Common,
    /// What any plane keeps: a corner is cut out.
    Any,
}

/// The live section of a view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Section {
    pub on: bool,
    pub cuts: [Cut; MAX_CUTS],
    pub keep: Keep,
    /// The cut material is drawn as a face; off, the view sees into it.
    pub caps: bool,
    /// The colour of the cut material; `None`: the body's own.
    pub cap: Option<[u8; 3]>,
    pub hatch: bool,
    /// The outline of the cut is drawn.
    pub outline: bool,
}

impl Default for Section {
    fn default() -> Self {
        let cut = |on, normal| Cut {
            on,
            origin: DVec3::ZERO,
            normal,
            offset: 0.0,
            flip: false,
        };
        Section {
            on: false,
            cuts: [
                cut(true, DVec3::X),
                cut(false, DVec3::Y),
                cut(false, DVec3::Z),
            ],
            keep: Keep::Common,
            caps: true,
            cap: None,
            hatch: true,
            outline: true,
        }
    }
}

impl Section {
    /// The planes that cut now.
    pub fn active(&self) -> impl Iterator<Item = &Cut> {
        self.cuts.iter().filter(|c| self.on && c.on)
    }

    /// Does the section cut anything away?
    pub fn cuts(&self) -> bool {
        self.active().next().is_some()
    }

    /// Is `p` drawn? A point within `slack` of what is kept is.
    pub fn keeps(&self, p: DVec3, slack: f64) -> bool {
        if !self.cuts() {
            return true;
        }
        let mut each = self.active().map(|c| c.depth(p) >= -slack);
        match self.keep {
            Keep::Common => each.all(|k| k),
            Keep::Any => each.any(|k| k),
        }
    }

    /// The parts of `ray` that run through what is kept, nearest first, as
    /// distances from its origin.
    pub fn spans(&self, ray: &Ray) -> Vec<[f64; 2]> {
        let whole = [0.0, f64::INFINITY];
        if !self.cuts() {
            return vec![whole];
        }
        // The part of the ray one plane keeps (`side` 1) or takes (-1).
        let part = |c: &Cut, side: f64| {
            let (d, v) = (side * c.depth(ray.origin), side * c.kept().dot(ray.dir));
            if v.abs() < 1e-12 {
                return if d >= 0.0 { whole } else { [0.0, -1.0] };
            }
            let t = -d / v;
            if v > 0.0 {
                [t.max(0.0), f64::INFINITY]
            } else {
                [0.0, t]
            }
        };
        let meet = |side: f64| {
            self.active().fold(whole, |[a, b], c| {
                let [lo, hi] = part(c, side);
                [a.max(lo), b.min(hi)]
            })
        };
        let spans = match self.keep {
            Keep::Common => vec![meet(1.0)],
            // All but what every plane takes away.
            Keep::Any => {
                let [a, b] = meet(-1.0);
                if a < b {
                    vec![[0.0, a], [b, f64::INFINITY]]
                } else {
                    vec![whole]
                }
            }
        };
        spans.into_iter().filter(|[a, b]| a < b).collect()
    }
}

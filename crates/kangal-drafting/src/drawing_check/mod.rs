// SPDX-License-Identifier: AGPL-3.0-or-later
//! Whether a drawing says each size once (docs/design/shop-notes.md, "What
//! has no size"): places no dimension fixes, sizes given twice, chains that
//! close, typed values that hide the true ones, dimensions on lines that are
//! not seen, and what changed since it was last confirmed.

mod gather;
mod levels;

use crate::drawing::{CachedKind, Drawing, ItemId, View};
use crate::drawing_annot::AnnotKind;
use crate::drawing_dim::{datum_letters, frame_faults, Attach, Dimension, GdtNote};
use crate::drawing_source::Sources;
use crate::drawing_true::slanted;
use serde::{Deserialize, Serialize};

/// Two places or sizes closer than this (mm) are the same.
pub(crate) const SAME: f64 = 1e-4;

/// A size the shop knows from elsewhere: a note, a standard part.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Given {
    /// The document it is a size of, as the views' `source`.
    pub source: String,
    pub what: GivenSize,
}

/// Which size it is.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum GivenSize {
    /// The place `at` (mm) along the unit direction `along` of the model.
    Place { along: [f64; 3], at: f64 },
    /// All rounds of this radius, mm.
    Radius(f64),
}

impl Given {
    fn is(&self, source: &str, what: &GivenSize) -> bool {
        let near = |a: f64, b: f64| (a - b).abs() <= SAME;
        self.source == source
            && match (self.what, what) {
                (GivenSize::Radius(a), GivenSize::Radius(b)) => near(a, *b),
                (GivenSize::Place { along: d, at: a }, GivenSize::Place { along: e, at: b }) => {
                    d.iter().zip(e).all(|(x, y)| (x - y).abs() < 1e-6) && near(a, *b)
                }
                _ => false,
            }
    }
}

/// Something of a drawing to look at.
#[derive(Clone, Debug, PartialEq)]
pub enum Finding {
    /// A dimension or note whose edge is gone.
    Lost { item: ItemId },
    /// A dimension or note that says something new since the model changed.
    Changed {
        item: ItemId,
        was: String,
        now: String,
    },
    /// A typed text stands for another value than the one measured.
    Typed {
        item: ItemId,
        text: String,
        measured: Option<f64>,
    },
    /// No size says where this is.
    NoPlace {
        /// The view it is seen in, and the ends of its line there (the same
        /// point twice for a centre), view plane.
        view: ItemId,
        mark: [[f64; 2]; 2],
        /// How far it is from the place the others are measured from, mm.
        from: f64,
        given: Given,
    },
    /// Rounds without a size.
    NoSize {
        view: ItemId,
        /// The centre of one, view plane.
        at: [f64; 2],
        radius: f64,
        count: usize,
        given: Given,
    },
    /// These sizes follow from each other: one of them is too many. `off`: by
    /// how much they disagree, mm.
    Twice { items: Vec<ItemId>, off: f64 },
    /// It hangs on a line that is hidden, or that is no edge.
    Unseen { item: ItemId },
    /// A tolerance frame that says something it cannot.
    Frame {
        item: ItemId,
        wrong: Vec<kangal_notes::frame_check::Wrong>,
    },
    /// It measures between parts the view shows moved apart: no size of the
    /// product.
    Apart { item: ItemId },
}

impl Finding {
    /// The things of the drawing it is about.
    pub fn items(&self) -> Vec<ItemId> {
        match self {
            Finding::Lost { item }
            | Finding::Changed { item, .. }
            | Finding::Typed { item, .. }
            | Finding::Unseen { item }
            | Finding::Frame { item, .. }
            | Finding::Apart { item } => vec![*item],
            Finding::Twice { items, .. } => items.clone(),
            Finding::NoPlace { .. } | Finding::NoSize { .. } => Vec::new(),
        }
    }

    /// What to tick when it is given elsewhere.
    pub fn given(&self) -> Option<&Given> {
        match self {
            Finding::NoPlace { given, .. } | Finding::NoSize { given, .. } => Some(given),
            _ => None,
        }
    }
}

/// Does dimension `d` of `v` hang on a line that is only drawn dashed, or on
/// one between faces that run into each other?
fn unseen(v: &View, d: &Dimension) -> bool {
    d.refs.iter().any(|r| {
        let mut pieces = v.cache.edges.iter().filter(|e| e.source == Some(r.edge));
        let mut any = false;
        let seen = pieces.any(|e| {
            any = true;
            e.visible && e.kind != CachedKind::Smooth
        });
        any && !seen
    })
}

/// What dimension `d` of `v` itself gives to look at.
fn of_dimension(v: &View, d: &Dimension, out: &mut Vec<Finding>) {
    let words = v.words();
    if d.lost {
        out.push(Finding::Lost { item: d.id });
        return;
    }
    if let Some(was) = &d.was {
        out.push(Finding::Changed {
            item: d.id,
            was: was.clone(),
            now: d.label_with(words),
        });
    }
    if d.hides_measure(&words) {
        out.push(Finding::Typed {
            item: d.id,
            text: d.value.clone().unwrap_or_default(),
            measured: d.measured(),
        });
    }
    if d.is_apart(&v.cache) {
        out.push(Finding::Apart { item: d.id });
    }
    if unseen(v, d) {
        out.push(Finding::Unseen { item: d.id });
    }
}

/// What there is to look at in `d`: lost things first, then what changed and
/// what hides a measure, then sizes that are missing or too many. The sizes
/// are counted over all views of a document that show it square.
pub fn check(d: &Drawing, sources: &Sources) -> Vec<Finding> {
    let mut out = Vec::new();
    let letters = datum_letters(d.views());
    for v in d.views() {
        for x in &v.dimensions {
            of_dimension(v, x, &mut out);
        }
        for n in v.gdt.iter().filter(|n| n.lost) {
            out.push(Finding::Lost { item: n.id });
        }
        // Those of the part are looked at there, with its datums.
        let own = |n: &&GdtNote| !n.lost && !matches!(n.attach, Attach::Part { .. });
        for n in v.gdt.iter().filter(own) {
            let wrong = frame_faults(&n.kind, &letters, None);
            if !wrong.is_empty() {
                out.push(Finding::Frame { item: n.id, wrong });
            }
        }
        for a in &v.annotations {
            if a.lost {
                out.push(Finding::Lost { item: a.id });
            } else if let AnnotKind::HoleNote { was: Some(was), .. } = &a.kind {
                out.push(Finding::Changed {
                    item: a.id,
                    was: was.replace('\n', " / "),
                    now: a.label(),
                });
            }
        }
    }
    let rank = |f: &Finding| match f {
        Finding::Lost { .. } => 0,
        Finding::Changed { .. } => 1,
        Finding::Typed { .. } | Finding::Apart { .. } => 2,
        _ => 3,
    };
    out.sort_by_key(rank);
    let mut shown: Vec<&str> = Vec::new();
    for v in d.views() {
        let Some(id) = v.source.as_deref().filter(|id| !shown.contains(id)) else {
            continue;
        };
        shown.push(id);
        let of = |v: &&View| {
            v.source.as_deref() == Some(id) && !v.look.unfolded && !slanted(d, v, sources)
        };
        let views: Vec<&View> = d.views().filter(of).collect();
        let holes = sources.get(id).map(|s| s.holes.clone()).unwrap_or_default();
        out.extend(gather::sizes(d, id, &views, &holes));
    }
    out
}

/// How many dimensions of `d` have a typed text that hides what they measure.
pub fn typed_count(d: &Drawing) -> usize {
    let typed = |v: &View| {
        let words = v.words();
        let hides = v.dimensions.iter().filter(|x| x.hides_measure(&words));
        hides.count()
    };
    d.views().map(typed).sum()
}

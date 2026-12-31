// SPDX-License-Identifier: AGPL-3.0-or-later
//! The analysed solids in the simpler shape the analysis asks for
//! (docs/design/small-detail.md, "For an analysis alone"): without small
//! detail, or as plain boxes and bars that weigh the same. The solids of a
//! [`Source`] are replaced before anything reads them, so meshes, stamps,
//! pictures and every study follow by themselves; those of the part stay.

use crate::analysis::{Simpler, StandIn};
use crate::analysis_source::Source;
use crate::body::Body;
use crate::build::{Form, Shape, ShapeData};
use crate::detail::{again, stand_in, StandIn as Plain};
use crate::doc::FeatureId;
use crate::i18n::{tr, Lang};
use crate::material::Material;
use crate::measure::solid_properties;
use kangal_kernel::tess::tessellate;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::sync::OnceLock;

/// What became of the wish of an analysis for simpler solids.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct MadeSimpler {
    /// [`crate::analysis::Analysis::simpler`] as it was when they were made.
    pub wanted: Vec<Simpler>,
    made: Vec<Made>,
    /// The solids of `made` as they are drawn. They do not go to another
    /// process: only the dialog reads them.
    #[serde(skip)]
    drawn: Vec<Shape>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Made {
    /// The id the solid is shown under.
    shown: FeatureId,
    /// Its volume over that of the drawn one.
    volume: f64,
    /// A plain body stands in its place.
    is_plain: bool,
    /// Not all that was to go could go.
    is_partly: bool,
}

/// The names and the solid of `shape`.
#[doc(hidden)]
pub fn body_of(shape: &Shape) -> Body {
    Body {
        solid: shape.solid.clone(),
        faces: shape.faces.clone(),
        merged: shape.merged.clone(),
        lone: shape.lone.clone(),
    }
}

/// `body` in place of `shape`, where that one is.
fn in_place(shape: &Shape, body: Body) -> Shape {
    let mesh = tessellate(&body.solid);
    let form = Form::new(mesh, &body.solid.vertices);
    Shape::new(ShapeData {
        feature: shape.feature,
        solid: body.solid,
        mesh: form.mesh(),
        faces: body.faces,
        merged: body.merged,
        lone: body.lone,
        moved: shape.moved,
        index: form.index(),
        from: None,
    })
}

fn plain(kind: StandIn) -> Plain {
    match kind {
        StandIn::Box => Plain::Box,
        StandIn::Cylinder => Plain::Cylinder,
    }
}

/// `shape` as `how` asks for it, and whether that was not wholly possible.
fn simpler(shape: &Shape, how: &Simpler) -> (Shape, bool) {
    let body = body_of(shape);
    if let Some(kind) = how.stand_in {
        // Named after the body in its part, as the faces that are drawn.
        return match stand_in(&body, &shape.mesh, plain(kind), how.body) {
            Some(own) => (in_place(shape, own), false),
            None => (shape.clone(), true),
        };
    }
    let (left, why) = again(&body, &how.away);
    (in_place(shape, left), why.is_some())
}

impl Source {
    /// This document with the solids `wanted` in a simpler shape. Those it does
    /// not have are passed over.
    pub(crate) fn made_simpler(mut self, wanted: &[Simpler]) -> Source {
        let mut out = MadeSimpler {
            wanted: wanted.to_vec(),
            ..MadeSimpler::default()
        };
        for how in wanted {
            let shown = how.shown();
            let Some(at) = self.shapes.iter().position(|s| s.feature == shown) else {
                continue;
            };
            let drawn = self.shapes[at].clone();
            let (made, is_partly) = simpler(&drawn, how);
            let volume = |s: &Shape| solid_properties(&s.solid).map(|p| p.volume);
            let ratio = volume(&made).zip(volume(&drawn)).map(|(m, d)| m / d);
            let Some(volume) = ratio.filter(|r| r.is_finite() && *r > 0.0) else {
                continue;
            };
            // What the shape is made from now decides the stamps too.
            let asked = serde_json::to_string(&(&how.away, how.stand_in)).unwrap_or_default();
            let with = |print: &str| crate::drawing::fingerprint(&format!("{print} {asked}"));
            self.fingerprint = with(&format!("{} {}", self.fingerprint, shown.0));
            if let Some(p) = self.placed.iter_mut().find(|p| p.shown == shown) {
                p.fingerprint = with(&p.fingerprint);
            }
            self.shapes[at] = made;
            out.made.push(Made {
                shown,
                volume,
                is_plain: how.stand_in.is_some(),
                is_partly,
            });
            out.drawn.push(drawn);
        }
        self.volumes = OnceLock::new();
        self.simpler = out.into();
        self
    }

    /// The solid shown under `shown` as it is drawn in its part.
    pub fn as_drawn(&self, shown: FeatureId) -> Option<&Shape> {
        let drawn = self.simpler.drawn.iter().find(|s| s.feature == shown);
        drawn.or_else(|| self.solid(Some(shown)))
    }

    /// The material `m` of the solid shown under `shown`, denser or lighter
    /// where a plain body stands in its place, so that this weighs the same.
    pub(crate) fn with_its_mass<'m>(
        &self,
        shown: FeatureId,
        m: Cow<'m, Material>,
    ) -> Cow<'m, Material> {
        let plain = self.simpler.made.iter().find(|x| x.shown == shown);
        match plain.filter(|x| x.is_plain) {
            Some(x) => Cow::Owned(m.heavier(1.0 / x.volume)),
            None => m,
        }
    }

    /// What a solution has to say of the simpler solids among `shown`.
    pub fn simpler_notes(&self, shown: &[FeatureId], lang: Lang) -> Vec<String> {
        let made = self.simpler.made.iter();
        made.filter(|x| shown.contains(&x.shown))
            .map(|x| {
                let key = match (x.is_plain, x.is_partly) {
                    (true, false) => "ana_note_plain",
                    (true, true) => "ana_note_no_plain",
                    (false, false) => "ana_note_simpler",
                    (false, true) => "ana_note_partly_simpler",
                };
                let percent = format!("{:.2}", 100.0 * x.volume);
                let text = tr(lang, key).replacen("{}", &self.name(x.shown), 1);
                text.replacen("{}", &percent, 1)
            })
            .collect()
    }
}

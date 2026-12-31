// SPDX-License-Identifier: AGPL-3.0-or-later
//! A cut through the plies along a curve, for the Core Sample: a chart of the
//! real heights, and the plies drawn on the part with their thickness made
//! larger (docs/design/composites.md, "Section").

use crate::body::{Detail, Failure};
use crate::command::{Axis, Chart, Cx, Series};
use crate::doc::{FeatureId, Reference};
use crate::i18n::{tr, Lang};
use crate::layup::Laid;
use crate::table::head;
use crate::units::{NumberFormat, Quantity as Q};
use glam::DVec3;
use kangal_layup::divide::chains;
use kangal_layup::section::{section, Band};

const CLOSE: f64 = 0.01;
/// The laminate is drawn as high as this share of the length of the cut.
const HIGH: f64 = 0.1;

#[derive(Default)]
pub(super) struct Section {
    bands: Vec<Band>,
    names: Vec<String>,
    /// How many times larger the thickness is drawn on the part.
    pub times: f64,
}

/// `times`: as asked for; 0: what suits the length.
pub(super) fn read(
    cx: &Cx,
    laid: &Laid,
    curve: &Reference,
    times: f64,
) -> Result<Section, Failure> {
    let body_of = |f: FeatureId| cx.build.body(cx.build.home(f));
    let mut geo = crate::wireframe::Geo::default();
    crate::wireframe::gather(&cx.doc, &cx.build, &body_of, curve, &mut geo)?;
    let said = |e: kangal_layup::LayupError| Failure {
        key: "err_layup",
        detail: Some(Detail::raw(e.to_string())),
    };
    let lines = chains(&laid.skin, &geo.curves, CLOSE).map_err(said)?;
    let [line] = &lines[..] else {
        return Err("err_cmp_section_curve".into());
    };
    let bands = section(&laid.with(&[]), line).map_err(said)?;
    let tops = bands.iter().flat_map(|b| &b.along).map(|p| p.z[1]);
    let high = tops.fold(0.0, f64::max);
    let own = match high > 0.0 {
        true => (HIGH * line.length() / high).max(1.0),
        false => 1.0,
    };
    Ok(Section {
        bands,
        names: laid.names.clone(),
        times: if times > 0.0 { times } else { own },
    })
}

impl Section {
    pub fn is_empty(&self) -> bool {
        self.bands.is_empty()
    }

    /// Length along the curve against height above the surface.
    pub fn chart(&self, f: &NumberFormat, lang: Lang) -> Chart {
        let axis = |key: &str| Axis {
            title: head(tr(lang, key), f, Q::Length),
            logarithmic: false,
        };
        let mut series: Vec<Series> = Vec::new();
        for b in &self.bands {
            let low = b.along.iter().map(|p| [p.at, p.z[0]]);
            let high = b.along.iter().rev().map(|p| [p.at, p.z[1]]);
            let mut points: Vec<[f64; 2]> = low.chain(high).collect();
            points.push(points[0]);
            let name = &self.names[b.ply];
            match series.iter_mut().find(|s| s.name == *name) {
                // Another stretch of the same ply.
                Some(s) => {
                    s.points.push([f64::NAN; 2]);
                    s.points.extend(points);
                }
                None => series.push(Series {
                    name: name.clone(),
                    points,
                }),
            }
        }
        Chart {
            x: axis("cmp_axis_along"),
            y: axis("cmp_axis_height"),
            series,
        }
    }

    /// The outlines of the plies on the part.
    pub fn lines(&self) -> Vec<[DVec3; 2]> {
        let mut out = Vec::new();
        for b in &self.bands {
            let sides: Vec<[DVec3; 2]> = b.along.iter().map(|p| p.sides(self.times)).collect();
            for side in [0, 1] {
                out.extend(sides.windows(2).map(|w| [w[0][side], w[1][side]]));
            }
            out.extend(sides.first());
            out.extend(sides.last());
        }
        out
    }
}

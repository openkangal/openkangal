// SPDX-License-Identifier: AGPL-3.0-or-later
//! The curvature comb (View > Curvature Comb, docs/design/freeform-core.md
//! §4): on every selected curve, sketch element and edge, a tooth at each
//! sample, as long as the curvature there and pointing to the outside of the
//! bend, with a line through the tips (the envelope).
//!
//! The front end only gathers what is selected and draws lines: the samples
//! and the lines come from the kernel (`kernel::comb`), from the exact
//! derivatives of the curves. The lines are kept between frames
//! ([`CombCache`]) until the model, the selection, the scale or a combed
//! sketch element changes, or the zoom asks for a finer or coarser envelope
//! (docs/design/view-display.md §7).

use kangal_core::command::SelItem;
use kangal_core::kernel::bspline::CombLine;
use kangal_core::kernel::comb::{edge_comb_lines, sketch_comb_lines};
use kangal_core::kernel::curve::Curve;
use kangal_core::kernel::geom::Plane;
use kangal_core::kernel::profile::Curve2;
use kangal_core::naming::SubRef;
use kangal_core::session::Session;
use std::sync::{Arc, Mutex};

/// Samples per curve (the kernel adds the end: `SAMPLES + 1` teeth).
const SAMPLES: usize = 96;

/// The sketch elements to comb: their plane and curve. Part of the cache key,
/// since a sketch being edited changes (a drag) without a new generation.
type SketchInputs = Vec<(Plane, Curve2)>;

/// What the comb lines were computed from.
#[derive(Clone, Debug, PartialEq)]
struct CombKey {
    generation: u64,
    selection: Vec<SelItem>,
    scale_bits: u64,
    /// How far the envelope may stand off the exact one ([`step`]).
    sag_bits: u64,
    sketches: SketchInputs,
}

/// The comb lines of the last frame and what they came from.
#[derive(Default)]
pub(super) struct CombCache {
    last: Mutex<Option<(CombKey, Arc<Vec<CombLine>>)>>,
}

impl CombCache {
    /// The comb lines of the selection, computed again only when what they
    /// depend on changed. `sag` is how far (mm) the envelope may stand off
    /// the exact one.
    pub(super) fn lines(
        &self,
        session: &Session,
        scale_percent: f64,
        sag: f64,
    ) -> Arc<Vec<CombLine>> {
        let sag = step(sag);
        let key = CombKey {
            generation: session.generation,
            selection: session.cx.selection.clone(),
            scale_bits: scale_percent.to_bits(),
            sag_bits: sag.to_bits(),
            sketches: sketch_inputs(session),
        };
        let mut last = self.last.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((k, lines)) = last.as_ref() {
            if *k == key {
                return lines.clone();
            }
        }
        let lines = Arc::new(
            edge_combs(session, scale_percent, sag)
                .into_iter()
                .chain(sketch_combs(&key.sketches, scale_percent, sag))
                .collect::<Vec<_>>(),
        );
        *last = Some((key, lines.clone()));
        lines
    }
}

/// `sag` in steps of four, the next below: turning the wheel by a notch
/// computes nothing.
fn step(sag: f64) -> f64 {
    match sag.is_finite() && sag > 0.0 {
        true => 4f64.powf(sag.log(4.0).floor()),
        false => sag,
    }
}

/// The selected sketch elements of the shown sketches that have a
/// curvature, with their plane.
fn sketch_inputs(session: &Session) -> SketchInputs {
    let shown = session.visible();
    let mut out = Vec::new();
    for sketch in &shown.sketches {
        let picked = session.cx.selected_elements(sketch.id);
        let sheet_selected = session.cx.is_selected(sketch.id);
        for element in &sketch.sketch.elements {
            if is_curved(&element.curve) && (sheet_selected || picked.contains(&element.id)) {
                out.push((sketch.plane, element.curve.clone()));
            }
        }
    }
    out
}

/// Every kind is named, so that a new one is decided here too.
fn is_curved(curve: &Curve2) -> bool {
    match curve {
        Curve2::Circle { .. }
        | Curve2::Arc { .. }
        | Curve2::Ellipse { .. }
        | Curve2::Spline { .. } => true,
        Curve2::Line { .. } | Curve2::Point { .. } => false,
    }
}

fn sketch_combs(inputs: &SketchInputs, scale_percent: f64, sag: f64) -> Vec<CombLine> {
    inputs
        .iter()
        .filter_map(|(plane, curve)| {
            sketch_comb_lines(curve, plane, SAMPLES, scale_percent, sag).ok()
        })
        .flatten()
        .collect()
}

/// The combs of the selected edges of the shown solids (a whole wire when
/// its body is selected).
fn edge_combs(session: &Session, scale_percent: f64, sag: f64) -> Vec<CombLine> {
    let shown = session.visible();
    let mut out = Vec::new();
    for shape in &shown.solids {
        let whole = matches!(
            shape.solid.kind(),
            Some(kangal_core::kernel::brep::BodyKind::Wire)
        ) && session.cx.is_selected(shape.feature);
        let mut edges: Vec<usize> = if whole {
            (0..shape.solid.edges.len()).collect()
        } else {
            session
                .cx
                .selected_on(shape)
                .into_iter()
                .filter_map(|s| match s {
                    SubRef::Edge(e) => Some(e),
                    _ => None,
                })
                .collect()
        };
        edges.sort_unstable();
        edges.dedup();
        for e in edges {
            let Some(edge) = shape.solid.edges.get(e).filter(|e| !e.seam) else {
                continue;
            };
            if matches!(edge.curve, Curve::Line(_)) {
                continue;
            }
            if let Ok(lines) =
                edge_comb_lines(&edge.curve, edge.t0, edge.t1, SAMPLES, scale_percent, sag)
            {
                out.extend(lines);
            }
        }
    }
    out
}

/// The combs of everything selected that has a curvature, computed afresh
/// (tests; the view goes through [`CombCache`]).
#[cfg(test)]
fn selection_combs(session: &Session, scale_percent: f64) -> Vec<CombLine> {
    let sag = f64::INFINITY;
    let mut out = edge_combs(session, scale_percent, sag);
    out.extend(sketch_combs(&sketch_inputs(session), scale_percent, sag));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_core::DVec2;

    fn sketch_session(curves: &[Curve2]) -> (Session, Vec<kangal_core::sketch::ElementId>) {
        let mut s = Session::new();
        s.run("sketch");
        let xy = s.cx.doc.state.features[0].id;
        s.click(xy, false);
        let id = s.cx.active_sketch.unwrap();
        let sketch = s.cx.doc.sketch_mut(id).unwrap();
        let ids = curves.iter().map(|c| sketch.add(c.clone())).collect();
        s.click_empty();
        (s, ids)
    }

    #[test]
    fn selected_sketch_elements_get_combs_and_others_do_not() {
        let curves = [
            Curve2::Circle {
                center: DVec2::new(0.0, 0.0),
                radius: 10.0,
            },
            Curve2::Spline {
                points: vec![
                    DVec2::new(30.0, 0.0),
                    DVec2::new(40.0, 10.0),
                    DVec2::new(50.0, -10.0),
                    DVec2::new(60.0, 0.0),
                ],
                closed: false,
                start_tangent: None,
                end_tangent: None,
                shape: Default::default(),
            },
            Curve2::Line {
                a: DVec2::new(0.0, 30.0),
                b: DVec2::new(20.0, 30.0),
            },
        ];
        let (mut s, ids) = sketch_session(&curves);
        let sketch = s.cx.active_sketch.unwrap();
        assert!(selection_combs(&s, 100.0).is_empty(), "nothing is selected");
        s.click_sketch_element(sketch, ids[0], false);
        let circle = selection_combs(&s, 100.0);
        assert_eq!(circle.iter().filter(|l| !l.envelope).count(), SAMPLES + 1);
        // The teeth of a circle of radius 10 are a quarter of it, outward.
        for l in circle.iter().filter(|l| !l.envelope) {
            assert!(((l.to - l.from).length() - 2.5).abs() < 0.05);
            assert!(l.to.length() > l.from.length());
        }
        s.click_sketch_element(sketch, ids[1], false);
        let spline = selection_combs(&s, 100.0);
        assert!(spline.len() > 50);
        // Both sides of the S: teeth above and below the curve.
        let up = spline
            .iter()
            .filter(|l| !l.envelope && l.to.y > l.from.y + 1e-9)
            .count();
        let down = spline
            .iter()
            .filter(|l| !l.envelope && l.to.y < l.from.y - 1e-9)
            .count();
        assert!(up > 3 && down > 3, "{up} {down}");
        s.click_sketch_element(sketch, ids[2], false);
        assert!(selection_combs(&s, 100.0).is_empty(), "a line has no comb");
        // A bigger scale, longer teeth; all of it finite.
        s.click_sketch_element(sketch, ids[0], false);
        let big = selection_combs(&s, 400.0);
        assert!(big.iter().all(|l| l.from.is_finite() && l.to.is_finite()));
        assert!(((big[0].to - big[0].from).length() - 10.0).abs() < 0.2);
    }

    #[test]
    fn a_selected_edge_of_a_solid_gets_a_comb() {
        let (mut s, ids) = sketch_session(&[Curve2::Circle {
            center: DVec2::new(0.0, 0.0),
            radius: 8.0,
        }]);
        let _ = ids;
        s.run("exit_sketch");
        s.run("pad");
        s.set_field("f_length", kangal_core::command::FieldValue::Length(12.0));
        s.ok();
        s.click_empty();
        let (feature, edge) = {
            let shown = s.visible();
            let shape = shown.solids[0];
            let e = shape
                .solid
                .edges
                .iter()
                .position(|e| !e.seam && !matches!(e.curve, Curve::Line(_)))
                .expect("a circular edge");
            (shape.feature, e)
        };
        assert!(selection_combs(&s, 100.0).is_empty());
        s.click_sub(feature, SubRef::Edge(edge), false);
        let lines = selection_combs(&s, 100.0);
        let teeth = lines.iter().filter(|l| !l.envelope).count();
        assert_eq!(teeth, SAMPLES + 1);
        assert!(lines.iter().all(|l| l.to.is_finite()));
    }

    /// The lines are kept while nothing they depend on changes, and
    /// computed again for a new selection, a new scale and a moved sketch
    /// element (a drag in the Sketcher does not bump the generation).
    #[test]
    fn the_cache_follows_selection_scale_and_sketch_changes() {
        let (mut s, ids) = sketch_session(&[Curve2::Circle {
            center: DVec2::new(0.0, 0.0),
            radius: 10.0,
        }]);
        let sketch = s.cx.active_sketch.unwrap();
        let cache = CombCache::default();
        assert!(cache.lines(&s, 100.0, 0.02).is_empty());
        s.click_sketch_element(sketch, ids[0], false);
        let first = cache.lines(&s, 100.0, 0.02);
        assert_eq!(first.iter().filter(|l| !l.envelope).count(), SAMPLES + 1);
        // Same inputs: the same lines, not a new computation.
        assert!(Arc::ptr_eq(&first, &cache.lines(&s, 100.0, 0.02)));
        // Zoomed in, a rounder envelope with the same teeth; a notch of the
        // wheel is nothing new.
        assert!(Arc::ptr_eq(&first, &cache.lines(&s, 100.0, 0.018)));
        let closer = cache.lines(&s, 100.0, 1e-5);
        assert!(closer.len() > first.len());
        let teeth = |lines: &[CombLine]| lines.iter().filter(|l| !l.envelope).count();
        assert_eq!(teeth(&closer), teeth(&first));
        // A new scale: longer teeth.
        let doubled = cache.lines(&s, 200.0, 0.02);
        let tooth = |l: &CombLine| (l.to - l.from).length();
        let t1 = first.iter().find(|l| !l.envelope).map(tooth).unwrap();
        let t2 = doubled.iter().find(|l| !l.envelope).map(tooth).unwrap();
        assert!((t2 - 2.0 * t1).abs() < 1e-9, "{t1} {t2}");
        // The circle grows without a new generation: the comb follows.
        if let Some(Curve2::Circle { radius, .. }) =
            s.cx.doc
                .sketch_mut(sketch)
                .and_then(|k| k.elements.iter_mut().find(|e| e.id == ids[0]))
                .map(|e| &mut e.curve)
        {
            *radius = 20.0;
        }
        let grown = cache.lines(&s, 200.0, 0.02);
        let far = grown
            .iter()
            .filter(|l| !l.envelope)
            .map(|l| l.from.length())
            .fold(0.0, f64::max);
        assert!((far - 20.0).abs() < 1e-9, "{far}");
        assert!(grown.iter().all(|l| l.to.is_finite()));
        // Nothing selected: no comb.
        s.click_empty();
        assert!(cache.lines(&s, 200.0, 0.02).is_empty());
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shape into Part (docs/design/optimise-shape.md): the body an Optimise
//! Shape or an Even Out Stress or Improve Shape case worked out becomes a feature of the part
//! it was made for. The faces of the body it started from stay exact.

use super::analysis_cases::{Cases, KEY as CASES};
use super::into_part;
use crate::analysis::{FormValues, Study, Values, IMPROVE};
use crate::analysis_bodies::{is_structure, taking};
use crate::analysis_state::{status, Status};
use crate::command::{Command, Cx, Field, Flow, ListRow, Request};
use crate::doc::{FeatureId, FeatureKind};
use crate::i18n::Lang;
use crate::implicit::{GridKind, ImplicitBody, StoredGrid};
use crate::workspace::given_feature::GivenFeature;

/// The body `study` worked out.
fn made(study: &Study) -> Option<&StoredGrid> {
    match &study.solution.as_ref()?.values {
        Values::Form(FormValues { body, .. }) => body.as_ref(),
        _ => None,
    }
}

fn has_body(study: &Study) -> bool {
    made(study).is_some()
}

/// The kept surface within the body it was made from, whose faces are exact.
const WITHIN: &str = r#"{"format":"kangal-implicit","version":1,"root":2,"nodes":[
{"op":"leaf@1","name":"grid0"},
{"op":"leaf@1","name":"in0"},
{"op":"intersection@1","a":0,"b":1}]}"#;

/// The body with what its faces moved, a field that is 0 where they stay. No
/// place is farther out than `room`: that says where the body ends.
fn moved(room: f64) -> String {
    format!(
        r#"{{"format":"kangal-implicit","version":1,"root":4,"nodes":[
{{"op":"leaf@1","name":"grid0"}},
{{"op":"leaf@1","name":"in0"}},
{{"op":"add@1","a":1,"b":0}},
{{"op":"offset@1","a":1,"distance":{room}}},
{{"op":"intersection@1","a":2,"b":3}}]}}"#
    )
}

/// A number of the solution of `study`.
fn number(study: &Study, id: &str) -> Option<f64> {
    match &study.solution.as_ref()?.values {
        Values::Form(v) => v.numbers.get(id)?.first().copied(),
        _ => None,
    }
}

/// The name of a body whose faces moved.
fn base_of(study: &Study) -> &'static str {
    let form = study.kind.form().map(|f| f.of.id);
    match form == Some(IMPROVE.id) {
        true => "Improved Shape",
        false => "Evened Shape",
    }
}

/// The side of the voxels it was computed on, mm.
fn voxel(study: &Study) -> Option<f64> {
    number(study, "voxel")
}

#[derive(Default)]
pub struct ShapeToPart {
    cases: Cases,
}

impl ShapeToPart {
    /// The feature and the part it goes to.
    fn given(&self, cx: &Cx) -> Result<GivenFeature, &'static str> {
        let a = cx.doc.analysis().ok_or("err_ana_only")?;
        let study = self.cases.chosen().and_then(|id| a.study(id));
        let study = study.ok_or("err_ana_shape_none")?;
        let grid = made(study).ok_or("err_ana_shape_none")?;
        if status(a, study, &cx.analysis) != Status::UpToDate {
            return Err("err_ana_shape_old");
        }
        let source = into_part::part(cx)?;
        let body: Option<FeatureId> = match is_structure(a) {
            true => taking(a, source).first().map(|t| t.entry.body),
            false => source.solid(a.mesh_of(study).body).map(|s| s.feature),
        };
        let cell = voxel(study).unwrap_or(0.0);
        let (base, graph) = match grid.kind {
            GridKind::Distance => ("Optimised Shape", WITHIN.to_owned()),
            GridKind::Field => {
                let way = number(study, "moved").unwrap_or(0.0);
                (base_of(study), moved(way + 2.0 * cell))
            }
        };
        let mut own = ImplicitBody::from_grids(
            Some(graph),
            vec![body.ok_or("err_ana_design_closed")?],
            Vec::new(),
            vec![grid.clone()],
            Some(into_part::origin(cx, study)),
        );
        // The preview is as fine as the voxels were.
        own.cell = cell;
        Ok(GivenFeature {
            document: source.link.id.clone(),
            base,
            kind: FeatureKind::Implicit(own),
            beside: Vec::new(),
        })
    }
}

impl Command for ShapeToPart {
    fn id(&self) -> &'static str {
        "ana_shape_to_part"
    }

    fn prompt(&self) -> &'static str {
        "prompt_ana_shape_to_part"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.analysis().ok_or("err_ana_only")?;
        self.cases = Cases::of(cx, has_body);
        self.cases.chosen().ok_or("err_ana_shape_none")?;
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = Vec::new();
        self.cases.push_field(&mut out);
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            CASES => self.cases.rows(),
            _ => Vec::new(),
        }
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == CASES {
            self.cases.select(row);
        }
    }

    fn text(&self, _key: &str, _lang: Lang) -> String {
        String::new()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.analysis.given_feature = Some(self.given(cx)?);
        Ok(Flow::Finish)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::implicit::{grid_leaf_name, leaf_name};
    use glam::DVec3;
    use kangal_implicit::{DistanceLeaf, Graph, GridLeaf, Tape};
    use kangal_voxel::{Dense, Frame};
    use std::sync::Arc;

    /// What the faces moved is added, and the body still has an end.
    #[test]
    fn the_moved_faces_are_added_to_the_exact_ones() {
        let frame = Frame::around(DVec3::splat(-5.0), DVec3::splat(5.0), 0.5, 0).unwrap();
        // Half a millimetre more on one side.
        let more = |p: DVec3| if p.x > 0.0 { -0.5 } else { 0.0 };
        let ball = |p: DVec3| p.length() as f32 - 3.0;
        let leaves: [Arc<dyn DistanceLeaf>; 2] = [
            Arc::new(GridLeaf::field(
                grid_leaf_name(0),
                Dense::of(frame, more).unwrap(),
            )),
            Arc::new(GridLeaf::whole_distance(
                leaf_name(0),
                Dense::of(frame, ball).unwrap(),
            )),
        ];
        let find = |name: &str| leaves.iter().find(|l| l.name() == name).cloned();
        let (graph, root) = Graph::from_json(&moved(1.0), &find).unwrap();
        assert!(graph.bounds(root).is_some());
        let tape = Tape::new(&graph, root).unwrap();
        assert!(tape.eval(DVec3::X * 3.3) < 0.0 && tape.eval(DVec3::X * 3.7) > 0.0);
        assert!(tape.eval(DVec3::X * -2.7) < 0.0 && tape.eval(DVec3::X * -3.3) > 0.0);
    }

    /// The expression reads the kept grid and the body, and is within both.
    #[test]
    fn the_expression_lies_within_both() {
        let frame = Frame::around(DVec3::splat(-5.0), DVec3::splat(5.0), 0.5, 0).unwrap();
        let ball = |name: String, x: f64| -> Arc<dyn DistanceLeaf> {
            let away = |p: DVec3| p.distance(DVec3::X * x) as f32 - 3.0;
            Arc::new(GridLeaf::whole_distance(
                name,
                Dense::of(frame, away).unwrap(),
            ))
        };
        let leaves = [ball(grid_leaf_name(0), -1.0), ball(leaf_name(0), 1.0)];
        let find = |name: &str| leaves.iter().find(|l| l.name() == name).cloned();
        let (graph, root) = Graph::from_json(WITHIN, &find).unwrap();
        let tape = Tape::new(&graph, root).unwrap();
        assert!(tape.eval(DVec3::ZERO) < 0.0);
        assert!(tape.eval(DVec3::X * 3.0) > 0.0 && tape.eval(DVec3::X * -3.0) > 0.0);
    }
}

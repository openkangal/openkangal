// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bend Against Warping (docs/design/additive.md, "Bent the other way"): the
//! skin of a printed part, each point moved against the way it warps, goes
//! into the part as a mesh, or as its own faces in a cage whose points are
//! moved. Printed so, it warps into the wanted shape. The same for a part that
//! is drawn under its loads: the shape before them; and for a mould and press
//! tools (against_tool.rs).

use super::against_tool::{blank, is_mould, is_press, sheet};
use super::analysis_cases::{Cases, KEY as CASES};
use crate::analysis::{FieldId, Study, StudyKind, FREE_SHAPE, PRINTING, PRINT_BEND};
use crate::analysis_bodies::{is_structure, taking};
use crate::analysis_fields::Fields;
use crate::analysis_state::stamp;
use crate::body::bounds;
use crate::build::Shape;
use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request, Unit};
use crate::doc::{FeatureKind, Reference};
use crate::i18n::Lang;
use crate::import::mesh::MeshData;
use crate::import::MeshBody;
use crate::naming::{SubName, SubRef};
use crate::shaping::{Deform, DeformKind};
use crate::workspace::given_feature::GivenFeature;
use glam::DVec3;
use kangal_additive::{fit_box, BoxFit};
use std::sync::Arc;

const TIMES: &str = "f_ana_against_times";
const MOST: &str = "f_ana_against_most";
const ROUNDS: &str = "f_ana_against_rounds";
const AS: &str = "f_ana_against_as";
const REST: &str = "f_ana_against_rest";
const FORMS: &[&str] = &["ana_against_mesh", "ana_against_faces"];
const UNKNOWN: &str = "err_ana_against_no_result";

/// The cage follows the shape until no point is off by more than this part of
/// the largest way, and by no less than so many mm.
const CLOSE: f64 = 0.02;
const FINE: f64 = 1e-3;

/// The faces of a body in a cage.
struct Caged {
    fit: BoxFit,
    /// A face of the body: it stands for its whole skin.
    face: SubName,
}

pub struct AgainstWarp {
    cases: Cases,
    /// So many times the warping.
    times: f64,
    /// The largest way of a point, mm; none: there is no result.
    most: Option<f64>,
    /// The shape was found in rounds.
    in_rounds: bool,
    /// The faces of the part bent, not the mesh.
    as_faces: bool,
    /// The cage for that, or why there is none.
    caged: Option<Result<Caged, &'static str>>,
    /// The chosen study is one of press tools.
    is_press: bool,
    /// The room of a mould is that of one body.
    refused: Option<&'static str>,
}

impl Default for AgainstWarp {
    fn default() -> AgainstWarp {
        AgainstWarp {
            cases: Cases::default(),
            times: 1.0,
            most: None,
            in_rounds: false,
            as_faces: false,
            caged: None,
            is_press: false,
            refused: None,
        }
    }
}

/// Does `s` give a shape to make that is not the drawn one?
fn gives_shape(s: &Study) -> bool {
    is_drawn_loaded(s)
        || is_mould(s)
        || is_press(s)
        || s.kind.form().is_some_and(|f| f.of.id == PRINTING.id)
}

fn is_drawn_loaded(s: &Study) -> bool {
    matches!(s.kind, StudyKind::Nonlinear(l) if l.drawn.is_some())
}

/// How each node goes to the shape to print: as the rounds of the study found
/// it, else against its way in the last picture, the part cut off its plate.
/// And whether it is from rounds.
fn ways(fields: &Fields) -> Option<(Vec<DVec3>, bool)> {
    let last = fields.steps.last()?;
    let known = [&PRINT_BEND, &FREE_SHAPE].map(FieldId);
    let found = last.forms.iter().find(|f| known.contains(&f.of));
    Some(match found {
        Some(f) => (f.along.clone(), true),
        None => (last.displacement.iter().map(|d| -*d).collect(), false),
    })
}

/// The skin of `fields` with every node moved by `times` its way to the shape
/// to print.
fn bent(fields: &Fields, times: f64) -> Option<MeshData> {
    let (moved, _) = ways(fields)?;
    let mut place = vec![None; fields.skin.nodes.len()];
    let mut out = MeshData::default();
    for t in &fields.skin.triangles {
        let mut own = [0; 3];
        for (own, n) in own.iter_mut().zip(t) {
            let n = *n as usize;
            let at: DVec3 = *fields.skin.nodes.get(n)? + *moved.get(n)? * times;
            *own = *place[n].get_or_insert_with(|| {
                out.vertices.push(at);
                out.vertices.len() as u32 - 1
            });
        }
        out.triangles.push(own);
    }
    Some(out)
}

/// The area round each node, a third of every triangle it is in, mm².
fn areas(fields: &Fields) -> Vec<f64> {
    let nodes = &fields.skin.nodes;
    let mut out = vec![0.0; nodes.len()];
    for t in &fields.skin.triangles {
        let [a, b, c] = t.map(|n| nodes[n as usize]);
        let own = (b - a).cross(c - a).length() / 6.0;
        for n in t {
            out[*n as usize] += own;
        }
    }
    out
}

/// The cage round `solid` that takes its skin where `fields` want it.
fn caged(fields: &Fields, solid: &Shape) -> Result<Caged, &'static str> {
    let (moved, _) = ways(fields).ok_or(UNKNOWN)?;
    let (lo, hi) = bounds(&solid.solid).ok_or(UNKNOWN)?;
    let most = moved
        .iter()
        .map(|m| m.length())
        .fold(0.0, kangal_field::larger);
    let limit = (CLOSE * most).max(FINE);
    let nodes = &fields.skin.nodes;
    let fit = fit_box([lo, hi], nodes, &areas(fields), &moved, limit);
    Ok(Caged {
        fit: fit.ok_or(UNKNOWN)?,
        face: solid.name_of(SubRef::Face(0)),
    })
}

impl Caged {
    fn feature(&self, times: f64) -> FeatureKind {
        let mut own = Deform {
            element: Some(Reference::Sub(self.face.clone())),
            skin: true,
            kind: DeformKind::Cage,
            cage_sides: self.fit.sides,
            ..Deform::default()
        };
        for (n, by) in self.fit.by.iter().enumerate() {
            own.set_cage(n, (*by * times).to_array());
        }
        FeatureKind::Deform(own)
    }
}

impl AgainstWarp {
    fn study<'c>(&self, cx: &'c Cx) -> Option<&'c Study> {
        cx.doc.analysis()?.study(self.cases.chosen()?)
    }

    /// The fields of the chosen case, when they are up to date.
    fn fields(&self, cx: &Cx) -> Option<Arc<Fields>> {
        let study = self.study(cx)?;
        let source = cx.analysis.source.as_ref()?;
        let now = stamp(cx.doc.analysis()?, study, source);
        let own = cx.analysis.fields(study.id, &now)?;
        if !is_press(study) {
            return Some(own);
        }
        let at = blank(cx.doc.analysis()?, study, source)?.at;
        sheet(&own, &at).map(Arc::new)
    }

    /// The one body of the chosen study.
    fn solid<'c>(&self, cx: &'c Cx) -> Result<&'c Shape, &'static str> {
        let a = cx.doc.analysis().ok_or(UNKNOWN)?;
        let source = cx.analysis.source.as_ref().ok_or(UNKNOWN)?;
        if is_structure(a) {
            return match taking(a, source)[..] {
                [one] => Ok(one.solid),
                _ => Err("err_ana_against_one_body"),
            };
        }
        let study = self.study(cx).ok_or(UNKNOWN)?;
        source.solid(a.mesh_of(study).body).ok_or(UNKNOWN)
    }

    fn read(&mut self, cx: &Cx) {
        let fields = self.fields(cx);
        self.is_press = self.study(cx).is_some_and(is_press);
        let is_mould = self.study(cx).is_some_and(is_mould);
        self.refused = (is_mould && self.solid(cx).is_err()).then_some("err_ana_against_one_mould");
        self.caged = match &fields {
            Some(f) if self.as_faces && !self.is_press => {
                Some(self.solid(cx).and_then(|s| caged(f, s)))
            }
            _ => None,
        };
        let own = fields.and_then(|f| ways(&f));
        self.in_rounds = own.as_ref().is_some_and(|own| own.1);
        let longest = |all: Vec<DVec3>| all.iter().map(|d| d.length()).reduce(f64::max);
        self.most = own.and_then(|own| longest(own.0));
    }
}

impl Command for AgainstWarp {
    fn id(&self) -> &'static str {
        "ana_against_warp"
    }

    fn prompt(&self) -> &'static str {
        "prompt_ana_against_warp"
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
        self.cases = Cases::of(cx, gives_shape);
        self.cases.chosen().ok_or("err_ana_against_no_case")?;
        self.read(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.cases.follow(cx, gives_shape);
        self.read(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = Vec::new();
        self.cases.push_field(&mut out);
        out.push(Field {
            key: TIMES,
            value: FieldValue::Number(self.times),
        });
        if !self.is_press {
            out.push(Field {
                key: AS,
                value: FieldValue::Choice {
                    options: FORMS,
                    selected: usize::from(self.as_faces),
                },
            });
        }
        if self.in_rounds {
            out.push(Field {
                key: ROUNDS,
                value: FieldValue::Info("ana_against_found"),
            });
        }
        if let Some(most) = self.most {
            out.push(Field {
                key: MOST,
                value: FieldValue::Reading {
                    value: most * self.times.abs(),
                    unit: Unit::Length,
                    approx: false,
                },
            });
        }
        if let Some(Ok(caged)) = &self.caged {
            out.push(Field {
                key: REST,
                value: FieldValue::Reading {
                    value: caged.fit.rest * self.times.abs(),
                    unit: Unit::Length,
                    approx: false,
                },
            });
        }
        out
    }

    fn rows(&self, _key: &str) -> Vec<ListRow> {
        self.cases.rows()
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == CASES {
            self.cases.select(row);
            self.read(cx);
        }
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        match (key, value) {
            (TIMES, FieldValue::Number(v)) if v.is_finite() && v.abs() <= 10.0 => self.times = v,
            (AS, FieldValue::Choice { selected, .. }) => {
                self.as_faces = selected == 1;
                self.read(cx);
            }
            _ => {}
        }
    }

    fn text(&self, _key: &str, _lang: Lang) -> String {
        String::new()
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        let faces = match &self.caged {
            Some(Err(why)) => Err(*why),
            _ => self.refused.map_or(Ok(()), Err),
        };
        Some(self.most.map(|_| ()).ok_or(UNKNOWN).and(faces))
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let fields = self.fields(cx).ok_or(UNKNOWN)?;
        if let Some(why) = self.refused {
            return Err(why);
        }
        let source = cx.analysis.source.as_ref().ok_or(UNKNOWN)?;
        let study = self.study(cx);
        let part = match study.zip(cx.doc.analysis()).filter(|_| self.is_press) {
            Some((s, a)) => blank(a, s, source).map(|b| &b.part),
            None => {
                let part = source.designs.first().filter(|d| d.is_part());
                part.map(|d| &d.meta.id)
            }
        };
        let document = part.ok_or("err_ana_against_part")?.clone();
        let name = study.map_or("", |s| s.name.as_str());
        let what = match study {
            Some(s) if is_drawn_loaded(s) => "the shape before its loads",
            Some(s) if is_press(s) => "the sheet between its corrected tools",
            _ => "bent against its warping",
        };
        let (base, kind) = match &self.caged {
            Some(caged) => {
                let own = caged.as_ref().map_err(|why| *why)?;
                ("Deform", own.feature(self.times))
            }
            None => {
                let own = MeshBody {
                    unit: Default::default(),
                    source: format!("{name}, {what}"),
                    mesh: bent(&fields, self.times).ok_or(UNKNOWN)?.into(),
                };
                ("Mesh", FeatureKind::Mesh(own))
            }
        };
        cx.analysis.given_feature = Some(GivenFeature {
            document,
            base,
            kind,
            beside: Vec::new(),
        });
        Ok(Flow::Finish)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::FieldValues;
    use crate::analysis_fields::{Skin, Step};

    #[test]
    fn a_node_goes_against_its_way_and_unused_ones_stay_out() {
        let corner = |x: f64, y: f64| DVec3::new(x, y, 0.0);
        let nodes = vec![
            corner(9.0, 9.0),
            corner(0.0, 0.0),
            corner(1.0, 0.0),
            corner(0.0, 1.0),
        ];
        let fields = Fields {
            skin: Arc::new(Skin {
                nodes,
                triangles: vec![[1, 2, 3], [3, 2, 1]],
                parabolic: false,
                faces: Vec::new(),
            }),
            steps: vec![Step {
                displacement: vec![DVec3::Z; 4],
                ..Step::default()
            }],
        };
        let made = bent(&fields, 0.5).unwrap();
        assert_eq!(made.vertices.len(), 3);
        assert_eq!(made.triangles, [[0, 1, 2], [2, 1, 0]]);
        assert!(made.vertices.iter().all(|p| p.z == -0.5));
        // What rounds found counts more than the way it warps.
        let mut found = fields.clone();
        let own = FieldValues::directed(&PRINT_BEND, vec![DVec3::Z * 0.25; 4]);
        found.steps[0].forms.push(own);
        let made = bent(&found, 1.0).unwrap();
        assert!(made.vertices.iter().all(|p| p.z == 0.25));
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! Half Model (docs/design/analysis-options.md, "Half and quarter models"):
//! the flat faces a part was cut at get what the other half would do to them,
//! in every study that can take it, one restraint for each plane.

use super::analysis_setup::{write, NO_ANALYSIS};
use crate::analysis::{Analysis, Item, Restraint, Study, StudyKind, Support, SupportAxes};
use crate::analysis_bodies::face_of_source;
use crate::analysis_session::{item_of_support, pick_of_support, support_of};
use crate::analysis_source::Source;
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::i18n::{tr, Lang};
use glam::DVec3;
use kangal_kernel::surface::Surface;

const FACES: &str = "f_ana_faces";
const LOADS: &str = "f_ana_half_loads";
const LOADS_KEYS: &[&str] = &["ana_half_alike", "ana_half_opposite"];
const INTO: &str = "f_ana_half_into";
const NOTE: &str = "f_ana_half_note";

#[derive(Default)]
pub struct HalfModel {
    faces: Vec<Support>,
    /// The loads of the other half are the mirror image turned round.
    opposite: bool,
    /// The studies that get it, and what is to be said about them.
    into: String,
    note: String,
    problem: Option<&'static str>,
}

/// The faces of `all` that lie on one plane with each other, plane by plane;
/// `None`: one of them is not flat.
fn by_plane(source: &Source, all: &[Support]) -> Option<Vec<Vec<Support>>> {
    let mut planes: Vec<((DVec3, DVec3), Vec<Support>)> = Vec::new();
    for s in all.iter() {
        let (solid, face) = face_of_source(source, s)?;
        let Surface::Plane(f) = &solid.solid.faces[face].surface else {
            return None;
        };
        let (o, n) = (f.origin, f.x.cross(f.y));
        let same =
            |p: &(DVec3, DVec3)| p.1.cross(n).length() < 1e-6 && (o - p.0).dot(p.1).abs() < 1e-3;
        match planes.iter_mut().find(|p| same(&p.0)) {
            Some(own) => own.1.push(s.clone()),
            None => planes.push(((o, n), vec![s.clone()])),
        }
    }
    Some(planes.into_iter().map(|p| p.1).collect())
}

impl HalfModel {
    /// What a cut face has to do. Alike: no point leaves the plane. Opposite:
    /// none moves along it.
    fn restraint(&self) -> Restraint {
        match self.opposite {
            false => Restraint::SurfaceSlider,
            true => Restraint::Directions {
                axes: SupportAxes::Face,
                values: [Some(0.0), Some(0.0), None],
            },
        }
    }

    fn takes(&self, study: &Study) -> bool {
        study.needs_bodies() && study.takes_restraint(&self.restraint())
    }

    fn read(&mut self, cx: &Cx) {
        let Some(a) = cx.doc.analysis() else { return };
        let into: Vec<&Study> = a.studies.iter().filter(|s| self.takes(s)).collect();
        let names: Vec<&str> = into.iter().map(|s| s.name.as_str()).collect();
        self.into = names.join(", ");
        // Of motions and of buckling a half model has only those of its sort.
        let own_motions = |s: &&Study| {
            matches!(
                s.kind,
                StudyKind::Frequency { .. } | StudyKind::Buckling { .. }
            ) || s.kind.shaking().is_some()
        };
        let key = match into.iter().any(own_motions) {
            true => "ana_half_misses",
            false => "ana_half_forces",
        };
        self.note = tr(cx.options.language, key).to_owned();
        let source = cx.analysis.source.as_ref();
        let planes = source.and_then(|s| by_plane(s, &self.faces));
        self.problem = match planes {
            _ if into.is_empty() => Some("err_ana_no_static"),
            None => Some("err_ana_half_flat"),
            Some(planes) if planes.is_empty() => Some("prompt_ana_faces"),
            Some(_) => None,
        };
    }

    fn put(&self, a: &mut Analysis, planes: &[Vec<Support>]) {
        let ids: Vec<_> = (a.studies.iter().filter(|s| self.takes(s)))
            .map(|s| s.id)
            .collect();
        for study in ids {
            for faces in planes {
                let (id, name) = a.name_new("Half Model");
                let Some(study) = a.study_mut(study) else {
                    continue;
                };
                study.restraints.push(Item {
                    id,
                    name,
                    supports: faces.clone(),
                    groups: Vec::new(),
                    what: self.restraint(),
                    over_time: Vec::new(),
                    rows: Vec::new(),
                    varies: None,
                });
            }
        }
    }
}

impl Command for HalfModel {
    fn id(&self) -> &'static str {
        "ana_half_model"
    }

    fn prompt(&self) -> &'static str {
        match self.faces.is_empty() {
            true => "prompt_ana_half",
            false => "prompt_ana_ok",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Face),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.analysis().ok_or(NO_ANALYSIS)?;
        self.read(cx);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let filled = match self.faces.as_slice() {
            [] => None,
            [one] => Some(pick_of_support(one)),
            more => Some(Pick::Several(more.len())),
        };
        let row = |key, value| Field { key, value };
        vec![
            row(
                FACES,
                FieldValue::Slot {
                    filled,
                    active: true,
                },
            ),
            row(
                LOADS,
                FieldValue::Choice {
                    options: LOADS_KEYS,
                    selected: usize::from(self.opposite),
                },
            ),
            row(INTO, FieldValue::Text),
            row(NOTE, FieldValue::Text),
        ]
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match key {
            INTO => self.into.clone(),
            NOTE => self.note.clone(),
            _ => String::new(),
        }
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        match (key, value) {
            (FACES, FieldValue::Slot { filled: None, .. }) => self.faces.clear(),
            (LOADS, FieldValue::Choice { selected, .. }) => self.opposite = selected == 1,
            _ => return,
        }
        self.read(cx);
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let Some(support) = support_of(cx, item) {
            match self.faces.iter().position(|s| s.is_same(&support)) {
                Some(i) => {
                    self.faces.remove(i);
                }
                None => self.faces.push(support),
            }
            self.read(cx);
        }
        Flow::Continue
    }

    fn held(&self) -> Vec<SelItem> {
        self.faces.iter().map(item_of_support).collect()
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.problem.map_or(Ok(()), Err))
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.read(cx);
        self.problem.map_or(Ok(()), Err)?;
        let source = cx.analysis.source.as_ref().ok_or("err_ana_no_part")?;
        let planes = by_plane(source, &self.faces).ok_or("err_ana_half_flat")?;
        let mut next = cx.doc.analysis().ok_or(NO_ANALYSIS)?.clone();
        self.put(&mut next, &planes);
        write(cx, next);
        Ok(Flow::Finish)
    }
}

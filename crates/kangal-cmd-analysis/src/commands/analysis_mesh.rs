// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mesh (docs/design/analysis-options.md, "Mesh"): the body, how fine the
//! mesh is as a whole, the element size, sag and order, and under More how
//! the mesh follows curves and thin walls and how fast it grows. It tells
//! about how many elements that makes before a mesh is made, and proposes
//! sizes from the smallest things of the part, or what suits the study.

use super::analysis_setup::{write, NO_ANALYSIS};
use super::mesh_details::{Details, LIST as DETAILS, LOOK as LOOK_AT_DETAILS};
use crate::analysis::{ElementOrder, Filling, Fineness, ItemId, MeshDetail, MeshPart};
use crate::analysis_bodies::{is_structure, material_of_body, mesh_with_groups};
use crate::analysis_body_meshes::{estimated, plan, solids_with};
use crate::analysis_case::{mesh_spec, proposed_size};
use crate::analysis_state::{current, current_mesh, current_or_blank, material, mesh_to_edit};
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, ListRow, Overlay, Pick, Request, SelFilter,
    SelItem, ViewRequest,
};
use crate::doc::FeatureId;
use crate::i18n::{tr, Lang};
use crate::material::Material;
use crate::mesh_for_study::{for_study, Wall};
use crate::told_before::mesh_text;
use crate::units::Quantity;
use crate::worked_out;
use glam::DVec3;
use kangal_analysis::Proposal;
use kangal_kernel::interrupt;
use std::borrow::Cow;

/// Mesh: the body and how finely it is meshed.
#[derive(Default)]
pub struct MeshSetup {
    /// The mesh that is set up: the one selected in the tree, else that of
    /// the current study.
    mesh: ItemId,
    /// It is that of the current study.
    of_study: bool,
    body: Option<FeatureId>,
    /// The user clicked the box of the body to pick another one.
    choosing: bool,
    /// The settings are for several bodies.
    several: bool,
    /// The size typed; `None` keeps the proposed one.
    size: Option<f64>,
    sag: Option<f64>,
    /// What was typed for one of them is no size.
    bad_size: bool,
    order: usize,
    detail: MeshDetail,
    /// The size proposed for the body.
    proposed: f64,
    /// About how many elements that makes, in words, and the settings that
    /// was worked out for (within: `None` without a mesh to set up).
    estimate: String,
    counted: Option<Option<MeshPart>>,
    /// What making that mesh will take, in words.
    told: String,
    /// The settings changed, and the elements are to be counted.
    to_count: bool,
    /// What the sizes were proposed from, in words.
    found: Option<String>,
    /// There is a study whose needs can be followed.
    studied: bool,
    /// What the mesh will leave out, once it is asked for.
    details: Details,
}

impl MeshSetup {
    fn propose(&mut self, cx: &Cx) {
        let source = cx.analysis.source.as_ref();
        let solid = source.and_then(|s| s.solid(self.body));
        self.body = solid.map(|s| s.feature);
        self.proposed = solid.map_or(0.0, proposed_size);
        self.values_changed();
    }

    /// Other values: what was worked out for the old ones holds no more.
    ///
    /// Decision: the elements are counted in `sync`, not here. On a part with
    /// blades the count takes seconds; there the window has it done beside
    /// itself, and the next value typed stops it.
    fn values_changed(&mut self) {
        self.details.forget();
        self.to_count = true;
    }

    /// The mesh `old` with the settings of the dialog.
    fn set_up(&self, old: &MeshPart) -> MeshPart {
        MeshPart {
            body: self.body,
            size: self.size,
            sag: self.sag,
            order: ElementOrder::ALL[self.order],
            detail: self.detail,
            ..old.clone()
        }
    }

    /// Finds what the mesh with these settings will leave out.
    fn look_at_details(&mut self, cx: &Cx) -> Result<(), &'static str> {
        let mut a = cx.doc.analysis().ok_or(NO_ANALYSIS)?.clone();
        let source = cx.analysis.source.as_ref().ok_or("ana_missing_solid")?;
        let mesh = a.mesh_mut(self.mesh).ok_or(NO_ANALYSIS)?;
        *mesh = self.set_up(mesh);
        let own = mesh.clone();
        if self.several {
            let study = current_or_blank(&a, &cx.analysis);
            let solids = solids_with(&a, &study, source, self.mesh);
            let plan = plan(&a, &study, source).map_err(|_| "ana_estimate_none")?;
            let of = |p: crate::analysis_body_meshes::Planned| {
                let solid = solids.iter().find(|s| s.feature == p.shown)?;
                Some((*solid, p.spec))
            };
            let on: Vec<_> = plan.into_iter().filter_map(of).collect();
            self.details.look(cx, source, &on);
            return Ok(());
        }
        let solid = source.solid(self.body).ok_or("ana_missing_solid")?;
        let spec = mesh_spec(&mesh_with_groups(&a, &own), solid, source);
        self.details.look(cx, source, &[(solid, spec)]);
        Ok(())
    }

    /// Works out about how many elements the settings make.
    fn count(&mut self, cx: &Cx) {
        let a = cx.doc.analysis();
        let old = a.and_then(|a| a.meshes.iter().find(|m| m.id == self.mesh));
        let now = old.map(|old| self.set_up(old));
        if self.counted.as_ref() == Some(&now) {
            self.to_count = false;
        }
        if !self.to_count || interrupt::stopped() {
            return;
        }
        let of = || {
            let a = cx.doc.analysis()?;
            let source = cx.analysis.source.as_ref()?;
            let old = a.meshes.iter().find(|m| m.id == self.mesh)?;
            let own = self.set_up(old);
            if self.several {
                let mut a = a.clone();
                *a.mesh_mut(self.mesh)? = own;
                let study = current_or_blank(&a, &cx.analysis);
                return estimated(&a, &study, source, self.mesh);
            }
            let solid = source.solid(self.body)?;
            let spec = mesh_spec(&own, solid, source);
            worked_out::elements(solid, &spec)
        };
        let lang = cx.options.language;
        let found = of();
        // One cut short says nothing.
        if interrupt::stopped() {
            return;
        }
        (self.counted, self.to_count) = (Some(now), false);
        let source = cx.analysis.source.as_ref();
        self.told = found.zip(source).map_or_else(String::new, |(n, source)| {
            mesh_text(&cx.runs.list().past, &source.link.id, n, lang)
        });
        self.estimate = match found {
            None => tr(lang, "ana_estimate_none").to_owned(),
            Some(n) if kangal_analysis::is_too_many(n) => {
                tr(lang, "ana_estimate_many").replace("{}", &rounded(n))
            }
            Some(n) => format!("~{}", rounded(n)),
        };
    }

    /// Sizes from the smallest things of the body, or of all that have
    /// these settings.
    fn proposal(&self, cx: &Cx) -> Result<Proposal, &'static str> {
        let a = cx.doc.analysis().ok_or(NO_ANALYSIS)?;
        let source = cx.analysis.source.as_ref().ok_or("ana_missing_solid")?;
        let solids = match self.several {
            true => {
                let study = current_or_blank(a, &cx.analysis);
                solids_with(a, &study, source, self.mesh)
            }
            false => source.solid(self.body).into_iter().collect(),
        };
        let mut least: Option<Proposal> = None;
        for solid in solids {
            let own = kangal_analysis::propose(&solid.solid).map_err(|_| "err_ana_no_proposal")?;
            least = Some(least.map_or(own, |p| p.finer(own)));
        }
        least.ok_or("ana_missing_solid")
    }

    /// Takes the sizes made from the thinnest wall and the smallest radius.
    fn follow_features(&mut self, cx: &Cx) -> Result<(), &'static str> {
        let p = self.proposal(cx)?;
        (self.size, self.sag) = (Some(p.size), None);
        self.detail = MeshDetail {
            min_size: Some(p.min_size),
            per_circle: Some(12),
            across: p.across,
            filling: self.detail.filling,
            ..MeshDetail::default()
        };
        let f = cx.options.reading_format();
        let lang = cx.options.language;
        let of = [("ana_found_wall", p.wall), ("ana_found_radius", p.radius)];
        let found = of.into_iter().filter_map(|(key, v)| {
            let v = f.result(Quantity::Length, v?);
            Some(tr(lang, key).replace("{}", &v))
        });
        self.found = Some(found.collect::<Vec<_>>().join(", ")).filter(|s| !s.is_empty());
        Ok(())
    }

    /// Takes the settings that suit the current study.
    fn follow_study(&mut self, cx: &Cx) -> Result<(), &'static str> {
        let a = cx.doc.analysis().ok_or(NO_ANALYSIS)?;
        let study = current(a, &cx.analysis).ok_or("err_ana_no_study_to_suit")?;
        let source = cx.analysis.source.as_ref().ok_or("ana_missing_solid")?;
        let solids = match self.several {
            true => solids_with(a, study, source, self.mesh),
            false => source.solid(self.body).into_iter().collect(),
        };
        let mut found: Vec<(Option<Cow<Material>>, f64)> = Vec::new();
        for s in solids {
            let own = match a.body_shown(s.feature).filter(|_| self.several) {
                Some(b) => material_of_body(a, study, source, b),
                None => material(a, study, source),
            };
            let (lo, hi) = s.mesh.bounds().unwrap_or_default();
            let wall = kangal_analysis::propose(&s.solid).ok().and_then(|p| p.wall);
            found.push((own, wall.unwrap_or((hi - lo).min_element())));
        }
        let walls: Vec<Wall> = found.iter().map(|(m, t)| (m.as_deref(), *t)).collect();
        let f = cx.options.reading_format();
        let p = for_study(study, self.proposed, &walls, cx.options.language, &f);
        (self.size, self.sag) = (p.size, None);
        self.detail = MeshDetail {
            leave_out: self.detail.leave_out,
            join_slivers: self.detail.join_slivers,
            in_any_case: self.detail.in_any_case,
            close_gaps: self.detail.close_gaps,
            ..p.detail
        };
        self.order = ElementOrder::ALL
            .iter()
            .position(|o| *o == p.order)
            .unwrap_or(0);
        self.found = Some(p.why);
        Ok(())
    }

    fn size(&self) -> f64 {
        let fine = self.detail.fineness.size();
        self.size.unwrap_or(self.proposed * fine)
    }

    /// The finer settings.
    fn push_more(&self, out: &mut Vec<Field>) {
        let d = &self.detail;
        let least = d.min_size.unwrap_or(MeshDetail::MIN_OF_SIZE * self.size());
        let whole = |value: u32, min: u32, max: u32| FieldValue::Integer {
            value: value.into(),
            min: min.into(),
            max: max.into(),
        };
        let [few, many] = MeshDetail::CIRCLE_LIMITS;
        let around = d.around();
        let across = d.across.unwrap_or(0);
        let rows = [
            ("f_ana_min_size", FieldValue::Length(least)),
            ("f_ana_per_circle", whole(around, few, many)),
            ("f_ana_growth", FieldValue::Number(d.grows_by())),
            ("f_ana_across", whole(across, 0, MeshDetail::MOST_ACROSS)),
            (
                "f_ana_leave_out",
                FieldValue::Length(d.leave_out.unwrap_or(0.0)),
            ),
        ];
        out.extend(rows.map(|(key, value)| Field { key, value }));
        out.push(Field {
            key: "f_ana_join_slivers",
            value: FieldValue::Bool(d.join_slivers),
        });
        self.details.push_fields(self.body.is_some(), out);
        out.push(Field {
            key: "f_ana_in_any_case",
            value: FieldValue::Bool(d.in_any_case),
        });
        if d.in_any_case {
            out.push(Field {
                key: "f_ana_close_gaps",
                value: FieldValue::Length(d.close_gaps.unwrap_or(0.0)),
            });
        }
        if least > self.size() {
            out.push(Field {
                key: "f_ana_note",
                value: FieldValue::Info("ana_note_min_size"),
            });
        }
    }
}

/// `n` to two digits, in groups of three: an estimate is no better.
pub(crate) fn rounded(n: usize) -> String {
    let digits = n.max(1).ilog10();
    let step = 10usize.pow(digits.saturating_sub(1));
    let text = ((n + step / 2) / step * step).to_string();
    let groups = text.as_bytes().rchunks(3).rev();
    let groups: Vec<_> = groups.map(String::from_utf8_lossy).collect();
    groups.join(" ")
}

impl Command for MeshSetup {
    fn id(&self) -> &'static str {
        "ana_mesh"
    }

    fn prompt(&self) -> &'static str {
        "prompt_ana_mesh"
    }

    fn request(&self) -> Request {
        Request {
            pick: (!self.several).then_some(SelFilter::Body),
            point: false,
            dialog: true,
        }
    }

    /// Its body is filled in: it stands over the study map.
    fn needs_view(&self) -> bool {
        self.details.is_shown() || (self.choosing && !self.several)
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let a = cx.doc.analysis().ok_or(NO_ANALYSIS)?;
        let edited = cx.analysis.edit.take();
        let mesh = a.meshes.iter().find(|m| Some(m.id) == edited);
        self.of_study = mesh.is_none();
        let mesh = mesh.unwrap_or_else(|| current_mesh(a, &cx.analysis));
        (self.mesh, self.body) = (mesh.id, mesh.body);
        (self.size, self.sag) = (mesh.size, mesh.sag);
        self.order = ElementOrder::ALL
            .iter()
            .position(|o| *o == mesh.order)
            .unwrap_or(0);
        self.detail = mesh.detail;
        self.found = None;
        self.several = is_structure(a);
        self.studied = current(a, &cx.analysis).is_some();
        self.propose(cx);
        Ok(Flow::Continue)
    }

    fn refined(&self) -> bool {
        !self.detail.is_usual()
    }

    fn fields(&self) -> Vec<Field> {
        let sag = self
            .sag
            .unwrap_or(kangal_analysis::SAG_OF_SIZE * self.size());
        let mut out = Vec::new();
        if !self.several {
            out.push(Field {
                key: "f_ana_body",
                value: FieldValue::Slot {
                    filled: self.body.map(Pick::Feature),
                    active: true,
                },
            });
        }
        out.extend([
            Field {
                key: "f_ana_fineness",
                value: FieldValue::Choice {
                    options: Fineness::KEYS,
                    selected: self.detail.fineness as usize,
                },
            },
            Field {
                key: "f_ana_size",
                value: FieldValue::Length(self.size()),
            },
            Field {
                key: "f_ana_sag",
                value: FieldValue::Length(sag),
            },
            Field {
                key: "f_ana_filling",
                value: FieldValue::Choice {
                    options: Filling::KEYS,
                    selected: self.detail.filling as usize,
                },
            },
            Field {
                key: "f_ana_order",
                value: FieldValue::Choice {
                    options: ElementOrder::KEYS,
                    selected: self.order,
                },
            },
        ]);
        if self.order == 1 {
            out.push(Field {
                key: "f_ana_note",
                value: FieldValue::Info("ana_warn_linear"),
            });
        }
        out.push(Field {
            key: "f_ana_propose",
            value: FieldValue::Button {
                enabled: self.size.is_some() || self.sag.is_some() || !self.detail.is_usual(),
            },
        });
        let has_body = FieldValue::Button {
            enabled: self.body.is_some(),
        };
        out.push(Field {
            key: "f_ana_by_features",
            value: has_body,
        });
        out.push(Field {
            key: "f_ana_by_study",
            value: FieldValue::Button {
                enabled: self.studied && self.body.is_some(),
            },
        });
        if self.found.is_some() {
            out.push(Field {
                key: "f_ana_found",
                value: FieldValue::Text,
            });
        }
        out.push(Field {
            key: "f_ana_estimate",
            value: FieldValue::Text,
        });
        if self.to_count || !self.told.is_empty() {
            out.push(Field {
                key: "f_ana_mesh_told",
                value: FieldValue::Text,
            });
        }
        out.push(Field {
            key: "f_ana_make_mesh",
            value: has_body,
        });
        out.push(more_heading());
        self.push_more(&mut out);
        out
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            "f_ana_estimate" | "f_ana_mesh_told" if self.to_count => {
                tr(lang, "ana_estimate_counting").to_owned()
            }
            "f_ana_estimate" => self.estimate.clone(),
            "f_ana_mesh_told" => self.told.clone(),
            "f_ana_found" => self.found.clone().unwrap_or_default(),
            _ => self.details.text(key).unwrap_or_default(),
        }
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            DETAILS => self.details.rows(),
            _ => Vec::new(),
        }
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        if key != DETAILS {
            return;
        }
        if let Some(at) = self.details.mark(row) {
            let half = DVec3::splat(2.0 * self.size());
            cx.request_view(ViewRequest::ShowBox {
                lo: at - half,
                hi: at + half,
            });
        }
    }

    fn overlay(&self) -> Overlay {
        let mut out = Overlay::default();
        self.details.draw(&mut out);
        out
    }

    fn set_field_in(&mut self, _cx: &mut Cx, key: &str, value: FieldValue) {
        self.set_field(key, value);
        self.values_changed();
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.count(cx);
    }

    fn acts_without_sync(&self) -> bool {
        true
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_ana_body", FieldValue::Slot { .. }) => self.choosing = true,
            // It sets the usual values together: typed ones give way.
            ("f_ana_fineness", FieldValue::Choice { selected, .. }) => {
                if let Some(fineness) = Fineness::ALL.get(selected) {
                    (self.size, self.sag, self.found) = (None, None, None);
                    self.detail = MeshDetail {
                        fineness: *fineness,
                        across: self.detail.across,
                        leave_out: self.detail.leave_out,
                        join_slivers: self.detail.join_slivers,
                        filling: self.detail.filling,
                        in_any_case: self.detail.in_any_case,
                        close_gaps: self.detail.close_gaps,
                        ..MeshDetail::default()
                    };
                }
            }
            ("f_ana_size" | "f_ana_sag", FieldValue::Length(v)) => {
                self.bad_size = !(v > 0.0 && v.is_finite());
                match key {
                    _ if self.bad_size => {}
                    "f_ana_size" => self.size = Some(v),
                    _ => self.sag = Some(v),
                }
            }
            ("f_ana_order", FieldValue::Choice { selected, .. })
                if selected < ElementOrder::ALL.len() =>
            {
                self.order = selected;
            }
            ("f_ana_filling", FieldValue::Choice { selected, .. }) => {
                self.detail.filling = Filling::ALL.get(selected).copied().unwrap_or_default();
            }
            ("f_ana_min_size", FieldValue::Length(v)) if v > 0.0 => {
                self.detail.min_size = Some(v);
            }
            ("f_ana_leave_out", FieldValue::Length(v)) if v.is_finite() => {
                self.detail.leave_out = (v > 0.0).then_some(v);
            }
            ("f_ana_join_slivers", FieldValue::Bool(on)) => self.detail.join_slivers = on,
            ("f_ana_in_any_case", FieldValue::Bool(on)) => self.detail.in_any_case = on,
            ("f_ana_close_gaps", FieldValue::Length(v)) if v.is_finite() => {
                self.detail.close_gaps = (v > 0.0).then_some(v);
            }
            ("f_ana_per_circle", FieldValue::Integer { value, .. }) => {
                let [least, most] = MeshDetail::CIRCLE_LIMITS;
                let n = value.clamp(least.into(), most.into()) as u32;
                self.detail.per_circle = (n != self.detail.fineness.per_circle()).then_some(n);
            }
            ("f_ana_growth", FieldValue::Number(v)) if v.is_finite() => {
                let [least, most] = MeshDetail::GROWTH_LIMITS;
                let v = v.clamp(least, most);
                self.detail.growth = (v != self.detail.fineness.growth()).then_some(v);
            }
            ("f_ana_across", FieldValue::Integer { value, .. }) => {
                let n = value.clamp(0, MeshDetail::MOST_ACROSS.into()) as u32;
                self.detail.across = (n > 0).then_some(n);
            }
            _ => {}
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == "f_ana_make_mesh" {
            // As OK, and then the mesh.
            self.ok(cx)?;
            cx.follow_up = Some("ana_make_mesh");
            return Ok(Flow::Finish);
        }
        if key == LOOK_AT_DETAILS {
            self.look_at_details(cx)?;
            return Ok(Flow::Continue);
        }
        match key {
            "f_ana_propose" => {
                (self.size, self.sag, self.found) = (None, None, None);
                self.detail = MeshDetail::default();
            }
            "f_ana_by_features" => self.follow_features(cx)?,
            "f_ana_by_study" => self.follow_study(cx)?,
            _ => {}
        }
        self.values_changed();
        Ok(Flow::Continue)
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let SelItem::Feature(f) = item {
            self.body = cx.build.shape(*f).map(|s| s.feature);
            self.propose(cx);
        }
        Flow::Continue
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(match self.body {
            None => Err("ana_missing_solid"),
            Some(_) if self.bad_size => Err("err_ana_mesh_size"),
            Some(_) => Ok(()),
        })
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.bad_size {
            return Err("err_ana_mesh_size");
        }
        let mut next = cx.doc.analysis().ok_or(NO_ANALYSIS)?.clone();
        // The first solid stays the default while the part has only one.
        let source = cx.analysis.source.as_ref();
        let first = source.and_then(|s| s.solid(None)).map(|s| s.feature);
        // A study without a mesh is given it.
        let id = match self.of_study {
            true => mesh_to_edit(&mut next, &cx.analysis)?,
            false => self.mesh,
        };
        let mesh = next.mesh_mut(id).ok_or(NO_ANALYSIS)?;
        *mesh = self.set_up(mesh);
        mesh.body = self.body.filter(|b| Some(*b) != first);
        write(cx, next);
        Ok(Flow::Finish)
    }
}

#[cfg(test)]
mod tests {
    use super::rounded;

    #[test]
    fn an_estimate_is_told_in_two_digits() {
        let told = [0, 7, 94, 1234, 25_499, 1_250_000].map(rounded);
        assert_eq!(told, ["0", "7", "94", "1 200", "25 000", "1 300 000"]);
    }
}

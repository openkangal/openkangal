// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of the analysis tree that come with several bodies
//! (docs/design/analysis-bodies.md, "The tree"): the bodies with their
//! materials, the connections with alike ones together, and the groups of
//! faces.

use crate::analysis::{self, Analysis, Connection, ItemId};
use crate::analysis_bodies::{is_structure, material_of_body, replaced_by_bolts};
use crate::analysis_rules::changes;
use crate::analysis_state::{self as state, Missing, Warning};
use crate::analysis_tree::{row, AnalysisRow, RowMark};
use crate::i18n::tr;
use crate::session::Session;

impl Session {
    pub(crate) fn structure_rows(&self, a: &Analysis, rows: &mut Vec<AnalysisRow>) {
        let t = |key: &str| tr(self.lang, key).to_owned();
        if !a.simpler.is_empty() {
            let text = t("ana_tree_simpler").replacen("{}", &a.simpler.len().to_string(), 1);
            rows.push(row(1, text, "ana_small_detail"));
        }
        if is_structure(a) {
            rows.push(row(1, t("ana_tree_bodies"), "ana_bodies"));
            self.body_rows(a, rows);
        }
        if a.bodies.len() > 1 || !a.connections.is_empty() {
            rows.push(row(1, t("ana_tree_connections"), "ana_connection"));
            self.connection_rows(a, rows);
        }
        if !a.groups.is_empty() {
            rows.push(row(1, t("ana_tree_groups"), "ana_face_group"));
        }
        let source = self.cx.analysis.source.as_ref();
        let changes = source.map_or_else(Vec::new, |s| changes(a, s));
        for g in &a.groups {
            let changed = changes.iter().find(|c| c.group == g.id);
            let changed = changed.map_or_else(String::new, |c| match &c.now {
                Ok(_) => {
                    let text = tr(self.lang, "ana_group_changed");
                    let text = text.replacen("{}", &c.new.len().to_string(), 1);
                    format!(" ({})", text.replacen("{}", &c.gone.to_string(), 1))
                }
                Err(_) => format!(" ({})", tr(self.lang, "ana_group_lost")),
            });
            rows.push(AnalysisRow {
                item: Some(analysis::item(g.id)),
                ..row(
                    2,
                    format!("{} : {}{changed}", g.name, g.faces().count()),
                    "ana_face_group",
                )
            });
        }
    }

    fn body_rows(&self, a: &Analysis, rows: &mut Vec<AnalysisRow>) {
        let sources = &self.cx.analysis;
        let study = state::current(a, sources);
        let missing = study.map_or_else(Vec::new, |s| state::missing(a, s, sources));
        let shown = state::current_or_blank(a, sources);
        let beams = replaced_by_bolts(a);
        for b in &a.bodies {
            let source = sources.source.as_ref();
            let material = source.and_then(|s| material_of_body(a, &shown, s, b));
            let what = match material.as_deref() {
                _ if !b.on => tr(self.lang, "ana_left_out"),
                _ if beams.contains(&b.shown()) => tr(self.lang, "ana_as_beam"),
                Some(m) => m.name.as_str(),
                None => tr(self.lang, "ana_no_material"),
            };
            let own = AnalysisRow {
                item: Some(analysis::item(b.id)),
                ..row(2, format!("{} : {what}", b.name), "ana_bodies")
            };
            rows.push(self.about(
                own,
                &missing,
                |m| matches!(m, Missing::MaterialOf(n) | Missing::Body(n) if *n == b.name),
            ));
        }
    }

    fn connection_rows(&self, a: &Analysis, rows: &mut Vec<AnalysisRow>) {
        let sources = &self.cx.analysis;
        let study = state::current(a, sources);
        let missing = study.map_or_else(Vec::new, |s| state::missing(a, s, sources));
        let doubts = (study.zip(sources.source.as_ref())).map_or_else(Vec::new, |(study, s)| {
            state::structure_warnings(a, study, s)
        });
        let mut done: Vec<ItemId> = Vec::new();
        for c in &a.connections {
            if done.contains(&c.id) {
                continue;
            }
            let family = a.alike_to(c.id);
            let depth = match family.len() {
                1 => 2,
                n => {
                    let text = tr(self.lang, "ana_tree_alike")
                        .replacen("{}", &n.to_string(), 1)
                        .replacen("{}", &c.name, 1);
                    rows.push(row(2, text, "ana_connection"));
                    3
                }
            };
            for c in family.iter().filter_map(|id| a.connection(*id)) {
                let own = self.connection_row(depth, c, &doubts);
                rows.push(self.about(own, &missing, |m| match m {
                    Missing::Face { item, .. } | Missing::Unsure { item, .. } => *item == c.name,
                    Missing::BoltMoved(n) | Missing::MaterialOf(n) => *n == c.name,
                    _ => false,
                }));
            }
            done.extend(family);
        }
    }

    fn connection_row(&self, depth: usize, c: &Connection, doubts: &[Warning]) -> AnalysisRow {
        let what = match c.on {
            true => tr(self.lang, c.behaviour.said()),
            false => tr(self.lang, "ana_off"),
        };
        let doubt = doubts.iter().find(|w| match w {
            Warning::Apart(n, _) | Warning::JoinsNothing(n) => *n == c.name,
            _ => false,
        });
        let reason = (!c.reason.is_empty()).then(|| c.reason.clone());
        AnalysisRow {
            item: Some(analysis::item(c.id)),
            mark: match doubt {
                Some(_) => RowMark::Incomplete,
                None => RowMark::None,
            },
            note: doubt.map(|w| w.text(self.lang)).or(reason),
            ..row(depth, format!("{} : {what}", c.name), "ana_connection")
        }
    }
}

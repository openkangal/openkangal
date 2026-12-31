// SPDX-License-Identifier: AGPL-3.0-or-later
//! A session holding an analysis (docs/design/analysis-document.md): which
//! study its commands work on, which of them run, the names its selection
//! boxes show, Delete and Definition. The tree is in analysis_tree.rs.

use crate::analysis::{self, item_of, Analysis, Basis, ItemId, Study, StudyKind, Support};
use crate::analysis_made_of::status_text;
use crate::analysis_picks::renewed;
use crate::analysis_source::Sources;
use crate::analysis_state::{self as state, Status};
use crate::analysis_tree::command_of;
use crate::command::{Pick, SelItem};
use crate::naming::SubName;
use crate::session::Session;
use crate::toolbar_custom::is_own;
use crate::workbench::Toolbar;

/// Does command `id` of the workbench make sense before there is a study?
fn works_without_study(id: &str) -> bool {
    let of_model = [
        "ana_part",
        "ana_map",
        "ana_edit",
        "ana_mesh",
        "ana_size_region",
        "ana_bodies",
        "ana_small_detail",
        "ana_find",
        "ana_connection",
        "ana_face_group",
        "ana_all_items",
    ];
    let adds = |k: StudyKind| k.command() == id && k.about().basis != Basis::Solutions;
    of_model.contains(&id) || StudyKind::all_new().any(adds)
}

/// Bring the block diagram of a study into the canvas and out of it.
pub(crate) const DRAW: &str = "ana_draw_blocks";
pub(crate) const LEAVE: &str = "ana_leave_blocks";

impl Session {
    /// `status` of `study` in words, with what changed since it was
    /// computed.
    pub(crate) fn study_status_text(&self, a: &Analysis, study: &Study, status: &Status) -> String {
        // One of the run list is told as it stands there.
        let document = &self.cx.doc.meta.id;
        if let Some(text) = self.cx.runs.text_of(document, study.id, self.lang) {
            return text;
        }
        let f = self.cx.options.reading_format();
        status_text(a, study, &self.cx.analysis, status, self.lang, &f)
    }

    /// Is this an analysis document?
    pub fn is_analysis(&self) -> bool {
        self.cx.doc.is_analysis()
    }

    /// The part and the last result of an analysis session (what the
    /// workspace keeps in `Cx::analysis`); a session without a workspace
    /// fills it itself, then calls [`Session::analysis_source_changed`].
    pub fn analysis_sources_mut(&mut self) -> &mut Sources {
        &mut self.cx.analysis
    }

    /// The part of the analysis changed: its solids are shown and picked
    /// from now on.
    pub fn analysis_source_changed(&mut self) {
        self.rebuild();
        self.refresh();
    }

    /// Where the solution of the current study stands; `None` without a
    /// study.
    pub fn analysis_status(&self) -> Option<Status> {
        let a = self.cx.doc.analysis()?;
        let sources = &self.cx.analysis;
        Some(state::status(a, state::current(a, sources)?, sources))
    }

    /// The study the commands of the analysis work on.
    pub fn current_study(&self) -> Option<ItemId> {
        let a = self.cx.doc.analysis()?;
        state::current(a, &self.cx.analysis).map(|s| s.id)
    }

    /// Does the ribbon set `group` aside, into its menu of further groups?
    /// So it does with a group for a kind of study the current one is not;
    /// the user's own groups always stay.
    ///
    /// Decisions: a group belongs to the kinds of study that take one of its
    /// loads or restraints. A tool among them that is neither (a table of a
    /// board, a test strip) goes with them and does not keep the group in
    /// the ribbon; a group of such tools alone serves every study and stays.
    /// While there is no study the ribbon is that of a static one, the
    /// commonest: with all the groups in it, none would keep its buttons.
    pub fn ribbon_sets_aside(&self, group: &Toolbar) -> bool {
        let Some(a) = self.cx.doc.analysis() else {
            return false;
        };
        let study = state::current_or_blank(a, &self.cx.analysis);
        // The two of the block diagram stand in no study, they draw one.
        let takes = |id: &str| match id {
            DRAW | LEAVE => Some(study.kind.is_drawn()),
            _ => study.works_with(id),
        };
        let answers: Vec<bool> = group.commands.iter().filter_map(|id| takes(id)).collect();
        !is_own(group.name) && !answers.is_empty() && !answers.contains(&true)
    }

    /// The study the selected rows belong to.
    fn selected_study(&self) -> Option<ItemId> {
        let a = self.cx.doc.analysis()?;
        self.cx.selection.iter().rev().find_map(|s| match s {
            SelItem::Feature(f) => analysis::owner_of(a, *f),
            _ => None,
        })
    }

    /// The study of the selected row becomes the one the commands work on.
    pub(crate) fn follow_selected_study(&mut self) {
        let study = self.selected_study();
        self.cx.analysis.followed = study;
        if study.is_some() {
            self.cx.analysis.current = study;
        }
    }

    /// The same after a change of the document, but only when the selection
    /// is of another study now: a row still selected from before does not
    /// take the place of the study a command has just made.
    pub(crate) fn follow_newly_selected_study(&mut self) {
        if self.selected_study() != self.cx.analysis.followed {
            self.follow_selected_study();
        }
    }

    /// Definition of what is selected in the tree: the dialog that made
    /// it, with what it holds. False when nothing selected has one.
    pub(crate) fn edit_analysis_item(&mut self) -> bool {
        let found = self.cx.selection.iter().find_map(|s| match s {
            SelItem::Feature(f) => {
                let a = self.cx.doc.analysis()?;
                command_of(a, *f).map(|c| (c, item_of(*f)))
            }
            _ => None,
        });
        let Some((command, id)) = found else {
            return false;
        };
        let a = self.cx.doc.analysis();
        let all = (self.cx.selected_features())
            .filter(|f| a.is_some_and(|a| command_of(a, *f) == Some(command)))
            .filter_map(item_of)
            .collect();
        self.follow_selected_study();
        self.cx.selection.clear();
        self.cx.analysis.edit = id;
        self.cx.analysis.edit_all = all;
        let done = self.run(command);
        self.cx.analysis.edit = None;
        self.cx.analysis.edit_all.clear();
        done
    }

    fn selected_analysis_items(&self) -> Vec<ItemId> {
        let Some(a) = self.cx.doc.analysis() else {
            return Vec::new();
        };
        self.cx
            .selection
            .iter()
            .filter_map(|s| match s {
                SelItem::Feature(f) if analysis::has_item(a, *f) => item_of(*f),
                _ => None,
            })
            .collect()
    }

    /// The selected items Delete takes: restraints, loads, local sizes,
    /// sensors, bodies, connections, groups nothing uses, and studies no
    /// other needs.
    fn deletable_analysis_items(&self) -> Vec<ItemId> {
        let Some(a) = self.cx.doc.analysis() else {
            return Vec::new();
        };
        let mut ids = self.selected_analysis_items();
        ids.retain(|id| {
            let mut left = a.clone();
            left.remove(&[*id])
        });
        ids
    }

    /// Delete in an analysis. False when nothing went.
    pub(crate) fn delete_in_analysis(&mut self) -> bool {
        let ids = self.deletable_analysis_items();
        if ids.is_empty() {
            return false;
        }
        self.cx.doc.checkpoint();
        let done = self.cx.doc.analysis_mut().is_some_and(|a| a.remove(&ids));
        self.cx.selection.clear();
        done
    }

    /// Switches the selected restraints and loads off, or on when all of them
    /// are off. False when none is selected.
    pub(crate) fn switch_analysis_items(&mut self) -> bool {
        let mut ids = self.selected_analysis_items();
        let Some(a) = self.cx.doc.analysis() else {
            return false;
        };
        ids.retain(|id| a.is_switched_off(*id).is_some());
        let on = ids.iter().all(|id| a.is_switched_off(*id) == Some(true));
        if ids.is_empty() {
            return false;
        }
        self.cx.doc.checkpoint();
        (self.cx.doc.analysis_mut()).is_some_and(|a| a.switch(&ids, on))
    }

    /// Whether `id` can run on an analysis; `None` leaves it to the
    /// command's own rule. Its own commands wait for a part.
    pub(crate) fn analysis_enabled(&self, id: &str, of_workbench: bool) -> Option<bool> {
        let a = self.cx.doc.analysis()?;
        match id {
            "ana_part" | "materials" => None,
            "ana_map" => Some(!self.shows_study_map()),
            DRAW => Some(self.has_diagram() && self.open_diagram().is_none()),
            LEAVE => Some(self.open_diagram().is_some()),
            "ana_edit" => Some(self.cx.selection.iter().any(|s| match s {
                SelItem::Feature(f) => command_of(a, *f).is_some(),
                _ => false,
            })),
            "ana_switch" => {
                let items = self.selected_analysis_items().into_iter();
                let mut switches = items.filter_map(|id| a.is_switched_off(id));
                Some(switches.next().is_some())
            }
            "ana_results" => Some(state::solved(a, &self.cx.analysis).is_some()),
            _ if of_workbench => {
                let has_study = !a.studies.is_empty() || works_without_study(id);
                Some(has_study && self.cx.analysis.source.is_some())
            }
            "delete" => Some(!self.deletable_analysis_items().is_empty()),
            _ if crate::drawing_session::is_general(id) => None,
            _ => Some(false),
        }
    }

    /// Why command `id` has nothing to work on in this analysis, a text key.
    pub(crate) fn analysis_no_use(&self, id: &str) -> Option<&'static str> {
        let a = self.cx.doc.analysis()?;
        let of_study = id.starts_with("ana_") && !works_without_study(id);
        match a.studies.is_empty() && of_study {
            true => Some("err_ana_no_study"),
            false => a.no_use_for(id),
        }
    }

    /// What a selection box of an analysis command shows for `pick`: the
    /// names are the part's.
    pub(crate) fn analysis_pick_name(&self, pick: &Pick) -> Option<String> {
        let a = self.cx.doc.analysis()?;
        let source = self.cx.analysis.source.as_ref();
        match pick {
            Pick::Face(face) => {
                // The picked face says which solid of several it is on.
                let held = self.active.as_ref().map(|c| c.held()).unwrap_or_default();
                let on = held.iter().find_map(|i| match i {
                    SelItem::Sub { feature, name } if *name == SubName::Face(*face) => {
                        Some(*feature)
                    }
                    _ => None,
                });
                let on = self.cx.build.home(on.unwrap_or(face.feature));
                Some(source?.label(self.lang, on, face))
            }
            Pick::FaceOn(on, face) => Some(source?.label(self.lang, self.cx.build.home(*on), face)),
            Pick::Feature(f) => match item_of(*f) {
                Some(id) => a.name_of(id).map(str::to_owned),
                None => Some(source?.name(*f)),
            },
            _ => None,
        }
    }
}

/// The part's names in the running analysis command: the support a picked
/// face or edge stands for.
#[doc(hidden)]
pub fn support_of(cx: &crate::command::Cx, item: &SelItem) -> Option<Support> {
    let SelItem::Sub { feature, name } = item else {
        return None;
    };
    let source = cx.analysis.source.as_ref()?;
    let solid = source.placed_as(cx.build.shape(*feature)?.feature)?;
    let label = |face| source.label(cx.options.language, solid.shown, face);
    // With what it is now, where its name rests on a number.
    let now = renewed(cx.build.shape(*feature)?, name);
    let name = now.as_ref().unwrap_or(name);
    let (face, label, edge) = match name {
        SubName::Face(face) => (*face, label(face), None),
        // A corner of two faces would pass for their edge.
        SubName::Vertex(corner) if corner.faces.len() < 3 => return None,
        SubName::Edge(edge) | SubName::Vertex(edge) => {
            let both: Vec<String> = edge.faces.iter().map(label).collect();
            (*edge.faces.first()?, both.join(" / "), Some(edge.clone()))
        }
    };
    Some(Support {
        component: solid.component.clone(),
        body: solid.body,
        face,
        label,
        edge,
    })
}

/// What a dialog that opens takes over: `supports` with the numbers and
/// descriptions their faces and edges have now, so that OK confirms what it
/// shows.
#[doc(hidden)]
pub fn supports_now(cx: &crate::command::Cx, supports: &[Support]) -> Vec<Support> {
    let shown = |s: &Support| {
        let source = cx.analysis.source.as_ref()?;
        let solid = source.solid(Some(s.shown()))?;
        let name = renewed(solid, &name_of_support(s))?;
        let item = SelItem::Sub {
            feature: solid.feature,
            name,
        };
        support_of(cx, &item)
    };
    let mut out = supports.to_vec();
    for s in &mut out {
        if let Some(now) = shown(s) {
            *s = now;
        }
    }
    out
}

/// The name of the face, edge or corner a support stands on.
pub(crate) fn name_of_support(s: &Support) -> SubName {
    match &s.edge {
        Some(corner) if s.is_corner() => SubName::Vertex(corner.clone()),
        Some(edge) => SubName::Edge(edge.clone()),
        None => SubName::Face(s.face),
    }
}

/// What a selection box shows for the face `s` stands on.
#[doc(hidden)]
pub fn pick_of_support(s: &Support) -> Pick {
    match item_of_support(s) {
        SelItem::Sub { feature, .. } => Pick::FaceOn(feature, s.face),
        _ => Pick::Face(s.face),
    }
}

/// The selected element a support stands for.
#[doc(hidden)]
pub fn item_of_support(s: &Support) -> SelItem {
    SelItem::Sub {
        // In a part a face belongs to the feature that made it; below
        // components it stands for its solid.
        feature: match s.component.is_empty() {
            true => s.face.feature,
            false => s.shown(),
        },
        name: name_of_support(s),
    }
}

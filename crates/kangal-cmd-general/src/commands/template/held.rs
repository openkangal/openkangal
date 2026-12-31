// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the windows of inserted templates share: the group they are about.

use crate::command::Cx;
use crate::doc::FeatureId;
use crate::template::TemplateSource;

/// The group whose features are selected, or the one a selected feature is
/// in.
pub(super) fn selected_group(cx: &Cx) -> Option<u32> {
    let selected: Vec<FeatureId> = cx.selected_features().collect();
    let organisation = &cx.doc.state.organisation;
    let groups = selected.iter().map(|&f| organisation.group_of(f));
    let mut ids = groups.map(|g| g.map(|g| g.id));
    let first = ids.next()??;
    ids.all(|id| id == Some(first)).then_some(first)
}

/// Every template at hand: those of this part, then those of the other parts
/// and of the folder.
pub(super) fn at_hand(cx: &Cx) -> Vec<TemplateSource> {
    let mut all = TemplateSource::all_of(&cx.doc);
    for kept in &cx.memory.templates {
        if !all.contains(kept) {
            all.push(kept.clone());
        }
    }
    all
}

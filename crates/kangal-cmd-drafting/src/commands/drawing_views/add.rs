// SPDX-License-Identifier: AGPL-3.0-or-later
//! Views added to the sheet: projected and named, and the ones that come
//! along with a front view.

use super::super::view_limit::cut_error;
use super::super::view_set;
use super::{ViewCommand, Which};
use crate::command::Cx;
use crate::drawing::{Direction, ItemId, View};
use crate::drawing_source::Resolved;
use crate::drawing_view as dv;

impl ViewCommand {
    fn uses_letter(&self) -> bool {
        matches!(
            self.which,
            Which::Auxiliary | Which::Section | Which::Detail
        )
    }

    /// The view, projected now when its 3D is open (else Update projects
    /// it); `settle` gives it its place.
    pub(super) fn projected(&self, cx: &Cx) -> Result<(View, Option<Resolved>), &'static str> {
        let (mut view, resolved) = self.make(cx)?;
        if let Some(r) = &resolved {
            let mut cache = dv::project_source(&view, r).map_err(|e| cut_error(&e))?;
            cache.fingerprint = Some(r.print_for(&view.look));
            view.cache = cache;
        }
        Ok((view, resolved))
    }

    /// The commands that make the views that come along with front view
    /// `front`.
    pub(super) fn companions(&self, front: ItemId) -> Vec<ViewCommand> {
        let (directions, isometric) = view_set::set_of(self.others);
        let of = |which, direction| ViewCommand {
            parent: Some(front),
            direction,
            rows: self.rows.clone(),
            ..ViewCommand::new(which)
        };
        let place = |d: &Direction| Direction::ALL.iter().position(|a| a == d);
        let mut out: Vec<ViewCommand> = (directions.iter().filter_map(place))
            .map(|d| of(Which::Projection, d))
            .collect();
        if isometric {
            out.push(of(Which::Isometric, 0));
        }
        out
    }

    /// Adds `view` to the active sheet with its name and letter; its id. No
    /// undo step of its own.
    pub(super) fn add(
        &self,
        cx: &mut Cx,
        mut view: View,
        resolved: &Option<Resolved>,
    ) -> Result<ItemId, &'static str> {
        let d = cx.doc.drawing_mut().ok_or("err_drw_no_drawing")?;
        if let (Some(r), true) = (resolved, view.source.is_some()) {
            d.add_link(r.link.clone());
        }
        view.id = d.take_id();
        let letter = if self.uses_letter() {
            d.take_letter()
        } else {
            String::new()
        };
        let sheet = d.active_sheet;
        let name = self.base_name_for(&letter);
        view.name = d.free_view_name(sheet, &name);
        view.ident = letter;
        let id = view.id;
        d.active_mut().views.push(view);
        crate::hatch_looks::settle(d, id);
        Ok(id)
    }

    fn base_name_for(&self, letter: &str) -> String {
        match self.which {
            Which::Front => "Front view".into(),
            Which::Unfolded => "Unfolded view".into(),
            Which::Projection => Direction::ALL[self.direction].view_name().into(),
            Which::Isometric => "Isometric view".into(),
            Which::Auxiliary => format!("Auxiliary view {letter}"),
            Which::Section => format!("Section view {letter}-{letter}"),
            Which::Detail => format!("Detail {letter}"),
        }
    }
}

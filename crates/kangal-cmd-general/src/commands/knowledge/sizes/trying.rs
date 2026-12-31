// SPDX-License-Identifier: AGPL-3.0-or-later
//! Other sizes of a part, tried on a copy of it in a session of its own: the
//! open part never changes (docs/design/find-sizes.md).

use super::seeking::Weighed;
use crate::doc::Document;
use crate::i18n::{tr, Lang};
use crate::mass;
use crate::params::ParamRef;
use crate::session::Session;

pub struct Trial {
    base: Document,
    own: Session,
    lang: Lang,
    /// Why the last design that was refused cannot be.
    pub why: Option<String>,
    /// Some design could be made.
    pub has_made: bool,
    /// Cancel was pressed.
    pub is_stopped: bool,
}

impl Trial {
    pub fn of(doc: &Document, lang: Lang) -> Trial {
        let base = doc.without_history();
        let mut own = Session::new();
        own.load_with_snapshot(doc.without_history(), None);
        Trial {
            base,
            own,
            lang,
            why: None,
            has_made: false,
            is_stopped: false,
        }
    }

    /// The part with `values` for `targets`; `None`: it cannot be, and why.
    pub fn with(&mut self, targets: &[ParamRef], values: &[f64]) -> Option<Weighed> {
        if self.is_stopped || crate::progress::cancelled() {
            self.is_stopped = true;
            return None;
        }
        let made = self.make(targets, values);
        self.is_stopped |= self.own.cx.build.interrupted || crate::progress::cancelled();
        match made {
            Ok(w) if !self.is_stopped => {
                self.has_made = true;
                Some(w)
            }
            Ok(_) => None,
            Err(why) => {
                self.why = Some(why);
                None
            }
        }
    }

    fn make(&mut self, targets: &[ParamRef], values: &[f64]) -> Result<Weighed, String> {
        let mut next = self.base.without_history();
        for (target, value) in targets.iter().zip(values) {
            let set = next.set_param_value(target, *value);
            set.map_err(|e| e.text(self.lang))?;
        }
        if self.own.cx.doc.state != next.state {
            self.own.cx.doc.state = next.state;
            self.own.refresh();
        }
        let cx = &self.own.cx;
        // A feature that is made with a warning is made. One that failed
        // already before the search fails in every design: it has to be
        // mended first, else a part without its holes would be weighed.
        let mut told = cx.build.errors.iter().map(|e| e.0);
        if let Some(id) = told.find(|&id| cx.build.failed(id)) {
            let name = cx.doc.feature(id).map_or("", |f| f.name.as_str());
            let why = cx.build.error_text(self.lang, id).unwrap_or_default();
            return Err(format!("{name}: {why}"));
        }
        // The checks of the part are its limits: one that does not hold, or
        // cannot be told, refuses the design.
        let results = cx.doc.check_results();
        if let Some((id, _)) = results.iter().find(|r| r.1 != Ok(true)) {
            let checks = &cx.doc.state.parameters.checks;
            let name = checks.iter().find(|c| c.id == *id);
            let name = name.map_or("", |c| c.name.as_str());
            return Err(tr(self.lang, "size_check_broken").replacen("{}", name, 1));
        }
        let shown = |id| {
            let f = cx.doc.feature(id);
            f.is_some_and(|f| !f.hidden && !f.deactivated)
        };
        let sum = mass::of_part(&cx.doc, &cx.build, &[], None, shown);
        if sum.bodies == 0 {
            return Err(tr(self.lang, "mi_no_volume").to_owned());
        }
        Ok(Weighed {
            mass: sum.sum.mass,
            area: sum.sum.area,
            volume: sum.sum.volume,
        })
    }
}

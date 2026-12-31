// SPDX-License-Identifier: AGPL-3.0-or-later
//! The welds of a product in its specification tree (docs/design/welds.md).

use crate::analysis::Behaviour;
use crate::i18n::tr;
use crate::kinematics_rows::row;
use crate::product::Product;
use crate::session::Session;
use crate::welds::words::size_text;
use crate::workspace::assembly::{ProductRow, RowKind};

impl Session {
    /// Lays the welds of the product on its parts as they are shown now.
    pub(crate) fn take_seams(&mut self) {
        let live = &self.cx.constraints;
        let seams = self.cx.doc.product().map(|p| {
            let mut all = crate::welds::now(p, &self.assembly.shapes, &live.paths);
            for (now, w) in all.iter_mut().zip(&p.welds) {
                now.weighs = crate::welds::weighs(w, &live.paths, &live.weights);
            }
            all
        });
        self.cx.constraints.seams = seams.unwrap_or_default();
    }

    /// The welds with how they stand now.
    fn seams_now(&self) -> impl Iterator<Item = (&crate::welds::Seam, &crate::welds::Now)> {
        let all = self.cx.doc.product().into_iter().flat_map(|p| &p.welds);
        all.filter_map(move |w| {
            let mut now = self.cx.constraints.seams.iter();
            Some((w, now.find(|n| n.number == w.number)?))
        })
    }

    /// The metal of the welds made in this product.
    pub(crate) fn own_weld_metal(&self) -> Vec<crate::welds::Metal> {
        let all = self.seams_now();
        all.filter_map(|(w, n)| crate::welds::Metal::of(w, n))
            .collect()
    }

    /// What the symbols on a drawing say of the welds.
    pub(crate) fn weld_signs(&self) -> Vec<crate::drawing_weld::WeldSign> {
        let there = self.seams_now().filter(|(_, n)| n.runs_somewhere());
        there
            .map(|(w, n)| crate::welds::words::sign(w, n))
            .collect()
    }

    /// The welds as a study takes them, by their numbers; `None`: not one it can
    /// take.
    pub(crate) fn weld_forms(&self) -> Vec<(u32, Option<crate::analysis::WeldForm>)> {
        self.seams_now()
            .map(|(w, n)| (w.number, n.form(w)))
            .collect()
    }

    /// Takes the sizes of the welds of the product into the connections of this
    /// analysis that stand for them.
    pub(crate) fn follow_welds(&mut self) {
        let forms = match &self.cx.analysis.source {
            Some(source) if !source.welds.is_empty() => source.welds.clone(),
            _ => return,
        };
        let other = |b: &Behaviour| {
            let Behaviour::Weld(w) = b else { return None };
            let found = forms.iter().find(|f| Some(f.0) == w.seam)?.1;
            found.filter(|f| *f != w.form)
        };
        let found = |a: &crate::analysis::Analysis| {
            let mut all = a.connections.iter().enumerate();
            all.find_map(|(i, c)| Some((i, other(&c.behaviour)?)))
        };
        while let Some((i, form)) = self.cx.doc.analysis().and_then(found) {
            let c = self.cx.doc.analysis_mut();
            let c = c.and_then(|a| a.connections.get_mut(i));
            let Some(Behaviour::Weld(w)) = c.map(|c| &mut c.behaviour) else {
                return;
            };
            w.form = form;
            self.generation += 1;
        }
    }
}

pub(crate) fn tree_rows(s: &Session, p: &Product) -> Vec<ProductRow> {
    let one = |w: &crate::welds::Seam| {
        let now = s.cx.constraints.seams.iter().find(|n| n.number == w.number);
        let problem = now.and_then(|n| n.problem);
        let kind = RowKind::Kinematic {
            id: w.id,
            icon: "asm_weld",
            edit: "asm_weld",
        };
        let size = size_text(&w.bead);
        let text = match size.is_empty() {
            true => w.name.clone(),
            false => format!("{} ({size})", w.name),
        };
        row(1, kind, text, problem.map(|key| tr(s.lang, key).to_owned()))
    };
    p.welds.iter().map(one).collect()
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! What an exported file is without, and why (docs/design/step-export.md,
//! "Left out"): said in the dialog before, and in the status bar and to an
//! agent after.

use super::{Coarser, ExportCommand, PartBody};
use crate::i18n::{tr, Lang};
use kangal_kernel::brep::BodyKind;

/// How many bodies are named for one reason; the others are counted.
const NAMED: usize = 12;

/// Why a body does not go into the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Why {
    /// Curves and points: a mesh has nothing but faces.
    NoFaces,
    /// A mesh, and the format has exact surfaces only.
    OnlyTriangles,
    /// No body is picked, and hidden ones are not wanted.
    Hidden,
    /// Past the triangles a STEP file takes.
    TooLarge,
}

impl Why {
    fn text_key(self) -> &'static str {
        match self {
            Why::NoFaces => "export_left_curves",
            Why::OnlyTriangles => "export_left_mesh",
            Why::Hidden => "export_left_hidden",
            Why::TooLarge => "export_left_large",
        }
    }
}

impl ExportCommand {
    /// Whether the format cannot hold `b`.
    pub(super) fn cannot_hold(&self, b: &PartBody) -> Option<Why> {
        let format = self.set.format;
        if !format.is_brep() {
            let curves = matches!(b.solid.kind(), Some(BodyKind::Wire | BodyKind::Point));
            return (b.mesh.is_none() && curves).then_some(Why::NoFaces);
        }
        (format.step_schema().is_none() && b.mesh.is_some()).then_some(Why::OnlyTriangles)
    }

    /// The bodies that were wanted, or could have been, and are not written.
    /// One that was not picked is not wanted.
    pub(super) fn left_out(&self) -> Vec<(&PartBody, Why)> {
        let all = self.bodies.iter().chain(&self.open);
        all.filter_map(|b| {
            let hidden = match self.picked.as_slice() {
                [] => b.hidden && !self.set.hidden,
                picked if !picked.contains(&b.feature) => return None,
                _ => false,
            };
            let why = hidden.then_some(Why::Hidden);
            Some((b, why.or_else(|| self.cannot_hold(b))?))
        })
        .collect()
    }

    /// Why there is nothing to write.
    pub(super) fn nothing(&self) -> &'static str {
        let left = self.left_out();
        let all = |why| !left.is_empty() && left.iter().all(|l| l.1 == why);
        if all(Why::NoFaces) {
            "err_export_only_curves"
        } else if all(Why::OnlyTriangles) {
            "err_export_only_meshes"
        } else if all(Why::Hidden) {
            "err_export_only_hidden"
        } else {
            "err_nothing_to_export"
        }
    }

    /// What the status bar says after the file is made; `past`: the bodies the
    /// writer had no room for.
    pub(super) fn left_out_note(&self, past: &[String]) -> Option<(&'static str, String)> {
        let text = self.left_out_text(Lang::En, past);
        (!text.is_empty()).then_some(("note_export_without", text))
    }

    /// The bodies the triangle count found to be coarser than asked.
    pub(super) fn coarser(&self) -> Vec<Coarser> {
        // Counting makes the mesh, when it is not that of now.
        self.mesh();
        let known = self.meshed.borrow();
        known.as_ref().map_or_else(Vec::new, |k| k.2.clone())
    }

    /// [`Self::left_out_note`] of a mesh file, with the bodies that are
    /// coarser than asked.
    pub(super) fn mesh_note(&self, coarser: &[Coarser]) -> Option<(&'static str, String)> {
        let without = self.left_out_note(&[]);
        if coarser.is_empty() {
            return without;
        }
        let mut text = coarser_text(coarser);
        if let Some((key, left)) = without {
            text += &format!(". {}", tr(Lang::En, key).replacen("{}", &left, 1));
        }
        Some(("note_export_coarser", text))
    }

    /// `Line.1, Point.2 (curves and points have no faces); Part2 (hidden)`.
    pub(super) fn left_out_text(&self, lang: Lang, past: &[String]) -> String {
        let left = self.left_out();
        let each = left.iter().map(|(b, why)| (b.name.as_str(), *why));
        let past = past.iter().map(|name| (name.as_str(), Why::TooLarge));
        let all: Vec<(&str, Why)> = each.chain(past).collect();
        let of = |why: Why| {
            let names: Vec<&str> = all.iter().filter(|x| x.1 == why).map(|x| x.0).collect();
            let more = names.len().saturating_sub(NAMED);
            let mut text = names[..names.len() - more].join(", ");
            if more > 0 {
                text += &format!(", +{more}");
            }
            (!names.is_empty()).then(|| format!("{text} ({})", tr(lang, why.text_key())))
        };
        let reasons = [Why::NoFaces, Why::OnlyTriangles, Why::TooLarge, Why::Hidden];
        let said: Vec<String> = reasons.into_iter().filter_map(of).collect();
        said.join("; ")
    }
}

/// `Tube.1 (about 0.05 mm off), Tube.2 (about 0.04 mm off)`.
pub(super) fn coarser_text(coarser: &[Coarser]) -> String {
    let more = coarser.len().saturating_sub(NAMED);
    let named = coarser.iter().take(NAMED);
    let named: Vec<String> = named
        .map(|(name, off)| format!("{name} (about {off:.2} mm off)"))
        .collect();
    let mut text = named.join(", ");
    if more > 0 {
        text += &format!(", +{more}");
    }
    text
}

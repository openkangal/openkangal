// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bends of sheet metal as the bending left them: thinner, and harder at
//! their skins (docs/design/thin-part-case.md, "Bends as they were made").

use crate::analysis::Settings;
use crate::analysis_bends::{BentFaces, BentWall};
use crate::engines::{BodyOf, Job};
use kangal_analysis::thin::{Chosen, ColdBend, Lies, Thickness};
use kangal_base::workshop::bent;

fn is_on(asked: &Settings) -> bool {
    asked.chosen("walls") != "layup" && asked.is_on("bends")
}

/// The bends of `body` that count as they were made.
fn asked<'a>(job: &Job<'a>, body: &BodyOf, asked: &Settings) -> Vec<BentFaces<'a>> {
    match is_on(asked) {
        true => job.source.bends(body.solid),
        false => Vec::new(),
    }
}

/// The wall that is left, mm.
fn left(b: &BentWall) -> f64 {
    bent::wall(b.radius, b.thickness, b.k)
}

/// Their walls, but those the user has chosen.
pub(super) fn walls(job: &Job, body: &BodyOf, own: &Settings, chosen: &[Chosen]) -> Vec<Chosen> {
    let taken = |f: &usize| chosen.iter().any(|c| c.faces.contains(f));
    let one = |b: BentFaces| {
        let is_taken = b.inner.iter().chain(&b.outer).any(taken);
        (!is_taken).then(|| Chosen {
            thickness: Thickness::Typed(left(b.bend)),
            lies: Lies::Middle,
            faces: match b.inner.is_empty() {
                true => b.outer,
                false => b.inner,
            },
        })
    };
    let all = asked(job, body, own);
    all.into_iter().filter_map(one).collect()
}

/// What of them the metal remembers.
pub(super) fn cold(job: &Job, body: &BodyOf, own: &Settings) -> Vec<ColdBend> {
    let one = |b: BentFaces| ColdBend {
        inner: b.inner,
        outer: b.outer,
        radius: b.bend.radius,
        thickness: b.bend.thickness,
        k: b.bend.k,
    };
    asked(job, body, own).into_iter().map(one).collect()
}

/// What is to be said of them.
pub(super) fn said(job: &Job, bodies: &[BodyOf], own: &Settings) -> Option<String> {
    if !is_on(own) {
        return None;
    }
    let all: Vec<_> = bodies.iter().flat_map(|b| asked(job, b, own)).collect();
    if all.is_empty() {
        return Some(
            "No bends were found to count as they were made: only those of the sheet metal \
             tools in an analysed part are known, not those of a product."
                .into(),
        );
    }
    let parts = all.iter().map(|b| left(b.bend) / b.bend.thickness);
    let thinnest = parts.fold(f64::INFINITY, f64::min);
    Some(format!(
        "{} bends count as they were made, the thinnest with {:.1} % of the sheet. The stress \
         the bending left behind is not counted: a bend that is opened again may yield sooner.",
        all.len(),
        100.0 * thinnest
    ))
}

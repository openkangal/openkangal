// SPDX-License-Identifier: AGPL-3.0-or-later
//! The preview of a plugin's dialog: its script runs in a copy of the part,
//! and what is new or other there is shown (docs/design/plugins.md,
//! "Preview").

use crate::run::{Progress, Run};
use kangal_core::build::Shape;
use kangal_core::computation::Shown;
use kangal_core::doc::Document;
use kangal_core::kernel::geom::Mesh;
use kangal_core::kernel::interrupt;
use kangal_core::plugin_script::{ScriptCall, Trial};
use kangal_core::reference::Resolved;
use kangal_core::session::Session;
use kangal_core::timings::Stopwatch;
use kangal_core::workspace::Workspace;

/// How much work is done between two looks at Cancel.
const SLICE: u64 = 20_000;

/// A script that makes features and does more than so many slices of counting
/// has no preview: OK carries it out.
const MOST: usize = 250;

/// What `call` would do to the part open in `s`.
pub fn try_plugin(s: &Session, call: &ScriptCall) -> Trial {
    let watch = Stopwatch::start();
    let mut trial = match outcome(s, call) {
        Ok(Some(o)) => Trial {
            said: o.said,
            swept: sweep(s, call, &o.shown),
            shown: o.shown,
            ..match call.computes {
                true => Trial::default(),
                false => difference(s, &o.copy),
            }
        },
        Ok(None) => Trial {
            is_cut: true,
            ..Trial::default()
        },
        Err(problem) => Trial {
            problem: Some(problem),
            ..Trial::default()
        },
    };
    trial.ms = watch.ms();
    trial
}

/// What a script that got to its end left.
struct Outcome {
    copy: Workspace,
    said: Vec<String>,
    shown: Shown,
}

/// The results for each value of the sweep, in the order of `first`.
fn sweep(s: &Session, call: &ScriptCall, first: &Shown) -> Vec<Vec<f64>> {
    let Some(sweep) = &call.sweep else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for value in &sweep.values {
        if interrupt::stopped() {
            break;
        }
        let mut one = call.clone();
        one.sweep = None;
        one.values.insert(sweep.row.clone(), (*value).into());
        let shown = outcome(s, &one).ok().flatten().map(|o| o.shown);
        let of = |shown: Shown| {
            let names = first.results.iter().map(|r| r.head.name.as_str());
            names
                .map(|name| shown.result(name).unwrap_or(f64::NAN))
                .collect()
        };
        out.push(shown.map_or_else(Vec::new, of));
    }
    out
}

/// `None`: the script asks for something, which a preview does not, or was
/// stopped.
fn outcome(s: &Session, call: &ScriptCall) -> Result<Option<Outcome>, String> {
    // A computation is also asked for where no part is open; then the script
    // finds an empty one.
    let doc = match s.cx.doc.is_part() {
        true => s.cx.doc.without_history(),
        false => Document::new(),
    };
    let mut copy = Workspace::trial_of(s, doc);
    copy.cx.selection = s.cx.selection.clone();
    // What is only counted may go up to the limit of every script; the
    // dialog waits for Preview after a slow one.
    let most = if call.computes { usize::MAX } else { MOST };
    let mut run = Run::of_plugin(&copy, call).map_err(|e| e.message)?;
    for _ in 0..most {
        match run.advance(&mut copy, SLICE) {
            Progress::Done => {
                let said = run.printed().iter().map(|(_, text)| text.as_str());
                return Ok(Some(Outcome {
                    said: first_of(said),
                    shown: run.shown().cloned().unwrap_or_default(),
                    copy,
                }));
            }
            Progress::Failed(e) => return Err(e.message),
            Progress::Asking => return Ok(None),
            Progress::Running | Progress::Paused(_) => {}
        }
        if interrupt::stopped() {
            return Ok(None);
        }
    }
    Ok(None)
}

/// So many lines and characters of what is printed stand in the dialog.
const LINES: usize = 200;
const CHARACTERS: usize = 10_000;

/// The first of `said`, and how many more there are: the dialog lays them out
/// in every frame.
fn first_of<'a>(said: impl ExactSizeIterator<Item = &'a str>) -> Vec<String> {
    let all = said.len();
    let mut left = CHARACTERS;
    let mut out = Vec::new();
    for text in said.take(LINES) {
        let part: String = text.chars().take(left).collect();
        left -= part.chars().count();
        let is_cut = part.len() < text.len();
        out.push(part);
        if is_cut {
            break;
        }
    }
    if out.len() < all || left == 0 {
        out.push(format!("... ({all} lines in all; OK prints them)"));
    }
    out
}

fn difference(s: &Session, copy: &Workspace) -> Trial {
    let was = || {
        s.cx.build
            .shapes
            .iter()
            .filter(|o| s.shows_solid(o.feature))
    };
    let is = || {
        copy.cx
            .build
            .shapes
            .iter()
            .filter(|n| copy.shows_solid(n.feature))
    };
    let gone: Vec<_> = was()
        .filter(|o| !is().any(|n| Shape::ptr_eq(o, n)))
        .map(|o| o.feature)
        .collect();
    let replaces_all = gone.len() > 1;
    let mut mesh = Mesh::default();
    for n in is() {
        if replaces_all || !was().any(|o| Shape::ptr_eq(o, n)) {
            add(&mut mesh, &n.mesh);
        }
    }
    for f in &copy.cx.doc.state.features {
        if s.cx.doc.feature(f.id).is_some() || !copy.is_shown(f.id) {
            continue;
        }
        if let Some(Resolved::Line { start, end }) = copy.cx.build.resolved(f.id) {
            mesh.edges.push([start, end]);
            mesh.edge_of.push(next_edge(&mesh));
        }
    }
    Trial {
        mesh,
        replaces: gone.first().copied(),
        replaces_all,
        ..Trial::default()
    }
}

fn next_edge(mesh: &Mesh) -> u32 {
    mesh.edge_of.iter().max().map_or(0, |e| e + 1)
}

/// Adds `more` with faces and edges of its own numbers.
fn add(mesh: &mut Mesh, more: &Mesh) {
    let face = mesh.tris.iter().map(|t| t.face + 1).max().unwrap_or(0);
    let edge = next_edge(mesh);
    mesh.tris.extend(more.tris.iter().map(|t| {
        let mut t = *t;
        t.face += face;
        t
    }));
    mesh.edges.extend(&more.edges);
    mesh.edge_of.extend(more.edge_of.iter().map(|e| e + edge));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_report_shows_its_beginning() {
        let said = |lines: &[String]| first_of(lines.iter().map(String::as_str));
        let short = vec!["a".to_owned(), "b".to_owned()];
        assert_eq!(said(&short), short);
        let many = said(&vec!["line".to_owned(); 10_000]);
        assert_eq!(many.len(), LINES + 1);
        assert!(many[LINES].contains("10000"));
        let long = said(&["\u{e7}".repeat(4_000_000), "b".to_owned()]);
        assert_eq!(long.len(), 2);
        assert_eq!(long[0].chars().count(), CHARACTERS);
    }
}

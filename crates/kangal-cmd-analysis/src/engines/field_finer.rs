// SPDX-License-Identifier: AGPL-3.0-or-later
//! Finer meshes for fields, whose engines make their own meshes
//! (docs/design/electro.md, "A mesh that refines itself"): what the study asks
//! for, and what there is to say of the meshes.

use super::{finer, Job};
use crate::analysis::{Study, ANTENNA, WAVE_PORTS};
use kangal_analysis::finer::Ending;
use kangal_analysis::{FieldRounds, Refine};

/// What the study of `job` asks for; `None`: one mesh.
pub(crate) fn asked(job: &Job) -> Option<Refine> {
    job.study.refine.map(finer::refine)
}

/// How long the progress of `study` is in stages, when it is `own` on one
/// mesh.
pub(super) fn stages(own: usize, study: &Study) -> usize {
    // What was left out while refining comes on the last mesh.
    study
        .refine
        .map_or(own, |r| (r.passes as usize).saturating_mul(own) + 1)
}

/// Keeps what the meshes gave for the solution of `job`, and says how the
/// refinement ended.
pub(crate) fn told(job: &Job, found: Option<FieldRounds>) -> Vec<String> {
    told_of(job, [("", found)])
}

/// The same of several fields of one study, each with its name.
pub(crate) fn told_of<const N: usize>(
    job: &Job,
    found: [(&str, Option<FieldRounds>); N],
) -> Vec<String> {
    let form = job.study.kind.form();
    // The parts of a scattering parameter say nothing by themselves.
    let is_ports = form.is_some_and(|f| [ANTENNA.id, WAVE_PORTS.id].contains(&f.of.id));
    let mut out = Vec::new();
    let mut kept = Vec::new();
    let mut counts = Vec::new();
    for (name, found) in found {
        let Some(found) = found else { continue };
        let own = found.rounds.iter().map(finer::kept);
        kept.extend(own.map(|mut r| {
            r.value = r.value.filter(|_| !is_ports);
            r
        }));
        counts.push(format!("{} for {name}", found.rounds.len()));
        let of = match name {
            "" => String::new(),
            name => format!("For {name}: "),
        };
        out.extend(words_of(&found).map(|w| format!("{of}{w}")));
    }
    if counts.len() > 1 {
        let all = counts.join(", ");
        out.push(format!("The finer meshes in the table are {all}"));
    }
    if let Ok(mut rounds) = job.rounds.lock() {
        rounds.extend(kept);
    }
    out
}

/// How it ended, and what is still missing.
fn words_of(found: &FieldRounds) -> Option<String> {
    let last = found.rounds.last().and_then(|r| r.change);
    let missing = found.missing.map_or_else(String::new, |m| {
        format!(
            " As far as the last two meshes tell, about {} % is still missing",
            short(m)
        )
    });
    let change = last.map_or_else(
        || "how much they still change is not known".to_owned(),
        |c| format!("the last change was {} %", short(c)),
    );
    let not = format!("the numbers have not settled: {change}.{missing}");
    Some(match &found.ending {
        Ending::Reached if missing.is_empty() => return None,
        Ending::Reached => format!("The numbers have settled.{missing}"),
        Ending::Rounds | Ending::Stuck => format!("All meshes allowed were used, and {not}"),
        Ending::TooMany(nodes) => {
            format!("The next finer mesh would have {nodes} nodes, more than allowed, and {not}")
        }
        Ending::NotEstimated => "Where the field is wrong cannot be told here, with a current \
             that ends inside the room or without a wave in any port: the mesh was not made finer"
            .to_owned(),
        Ending::NoFiner => format!("The mesh settings allow no finer mesh, and {not}"),
        Ending::Failed(why) => {
            format!("A finer mesh could not be computed ({why}), and {not}")
        }
    })
}

/// With two digits that count.
fn short(percent: f64) -> String {
    match percent {
        p if p >= 10.0 => format!("{p:.0}"),
        p if p >= 1.0 => format!("{p:.1}"),
        p if p >= 0.01 => format!("{p:.2}"),
        _ => "0.01 or less".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_analysis::finer::Round;

    fn found(ending: Ending, missing: Option<f64>) -> FieldRounds {
        let round = |change| Round {
            nodes: 10,
            elements: 40,
            error: None,
            value: None,
            change,
        };
        FieldRounds {
            rounds: vec![round(None), round(Some(3.21))],
            ending,
            missing,
        }
    }

    #[test]
    fn what_did_not_settle_is_told_with_its_last_change() {
        let text = words_of(&found(Ending::Rounds, None)).unwrap();
        assert!(text.contains("not settled") && text.contains("3.2 %"));
        assert_eq!(words_of(&found(Ending::Reached, None)), None);
        let text = words_of(&found(Ending::Reached, Some(0.123))).unwrap();
        assert!(text.contains("0.12 %"), "{text}");
        let text = words_of(&found(Ending::TooMany(5000), None)).unwrap();
        assert!(text.contains("5000 nodes"));
    }
}

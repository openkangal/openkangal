// SPDX-License-Identifier: AGPL-3.0-or-later
//! docs/verification.md, written from studies: for each problem its source,
//! inputs and every size computed, then the list of open problems.
//!
//! No date, time or duration goes in, so the file changes only when a result
//! does.

use crate::{Accept, Check, Observed, Outcome, Problem, Source, Status, Study};
use std::fmt::Write;

const HEAD: &str = "\
# Verification

Reference problems with known answers, computed by this program. Generated
by the ignored test `write_the_table` of `kangal-verify`; do not edit. How it
works and how to add a problem: [design/verification.md](design/verification.md).

The error is a part of the reference, or the value itself where the
reference is 0. *Accepted* is agreed before the computation and holds from the
size marked with `*` on. The order is the power of the element size with which
the error falls, from the two finest meshes; with *(d)* it comes from the
differences of three meshes, because the reference is an approximation
itself. A dash: only rounding is left, or the values do not show an order.

The summary gives, of each problem, the quantity that comes nearest to what
was accepted for it: how far the program is from the reference at the finest
mesh, and how far it may be. Every other quantity is nearer; the sections below
have them all.
";

/// The whole document: `studies` of solved problems, and the open ones among
/// `problems`.
pub fn render(studies: &[Study], problems: &[Problem]) -> String {
    let mut out = String::from(HEAD);
    out.push_str("\n## Summary\n\n");
    out.push_str("| Problem | Physics | Error | Accepted | Result |\n|---|---|---|---|---|\n");
    for s in studies {
        let p = &s.problem;
        // The quantity that comes nearest to what was accepted.
        let used = |(c, o): &(&Check, Outcome)| o.error / limit(c);
        let worst = (p.checks.iter().zip(s.outcomes())).max_by(|a, b| used(a).total_cmp(&used(b)));
        let (error, accepted) = worst.map_or(("-".into(), "-".into()), |(c, o)| match c.accept {
            Accept::Relative(_) => (percent(o.error), accepted(c)),
            Accept::Absolute(_) => (format!("{:.1e}", o.error), accepted(c)),
        });
        let result = if s.passed() { "passed" } else { "**FAILED**" };
        let _ = writeln!(
            out,
            "| [{}](#{}) | {} | {error} | {accepted} | {result} |",
            p.title,
            anchor(p.title),
            p.physics.name(),
        );
    }
    for s in studies {
        section(&mut out, s);
    }
    open(&mut out, problems);
    out
}

fn section(out: &mut String, s: &Study) {
    let p = &s.problem;
    let _ = write!(out, "\n## {}\n\n{}\n\n{}\n", p.title, p.about, source(p));
    let inputs: Vec<String> = (p.inputs.iter())
        .map(|i| format!("{} {}", i.name, with_unit(i.value, i.unit)))
        .collect();
    if !inputs.is_empty() {
        let _ = write!(out, "\nInputs: {}.\n", inputs.join(", "));
    }
    out.push_str("\n| Size (mm) | Elements | Nodes |");
    for c in &p.checks {
        let _ = write!(out, " {} |", heading(c));
    }
    out.push_str("\n|---|---|---|");
    out.push_str(&"---|".repeat(p.checks.len()));
    out.push('\n');
    for (i, (size, run)) in s.runs.iter().enumerate() {
        let mark = if i == s.judged_from { "*" } else { "" };
        let _ = write!(out, "| {size}{mark} | {} | {} |", run.elements, run.nodes);
        for (c, v) in p.checks.iter().zip(&run.values) {
            let _ = match c.accept {
                Accept::Relative(_) => write!(out, " {} ({}) |", number(*v), percent(c.error(*v))),
                Accept::Absolute(_) => write!(out, " {v:.1e} |"),
            };
        }
        out.push('\n');
    }
    let outcomes = s.outcomes();
    row(out, "**Reference**", &p.checks, |i| {
        number(p.checks[i].reference)
    });
    row(out, "**Accepted**", &p.checks, |i| accepted(&p.checks[i]));
    row(out, "**Order**", &p.checks, |i| order(&outcomes[i]));
    row(out, "**Result**", &p.checks, |i| {
        if outcomes[i].passed {
            "passed"
        } else {
            "**FAILED**"
        }
        .into()
    });
}

fn row(out: &mut String, name: &str, checks: &[Check], cell: impl Fn(usize) -> String) {
    let _ = write!(out, "| {name} | | |");
    for i in 0..checks.len() {
        let _ = write!(out, " {} |", cell(i));
    }
    out.push('\n');
}

fn open(out: &mut String, problems: &[Problem]) {
    if !(problems.iter()).any(|p| matches!(p.status, Status::Open(_))) {
        return;
    }
    out.push_str("\n## Open problems\n\nTheir reference values are ready; the program cannot solve them yet.\n\n");
    out.push_str("| Problem | Physics | Quantity | Reference | Source | Needs |\n|---|---|---|---|---|---|\n");
    for p in problems {
        let Status::Open(needs) = p.status else {
            continue;
        };
        for c in &p.checks {
            let (Source::ClosedForm(from) | Source::Benchmark(from)) = p.source;
            let _ = writeln!(
                out,
                "| {} | {} | {} | {} | {from} | {needs} |",
                p.title,
                p.physics.name(),
                c.quantity,
                with_unit(c.reference, c.unit),
            );
        }
    }
}

fn accepted(c: &Check) -> String {
    match c.accept {
        Accept::Relative(part) => percent(part),
        Accept::Absolute(limit) => format!("{limit:.0e}"),
    }
}

fn limit(c: &Check) -> f64 {
    let (Accept::Relative(l) | Accept::Absolute(l)) = c.accept;
    l
}

fn source(p: &Problem) -> String {
    match p.source {
        Source::ClosedForm(s) => format!("Reference: closed form, {s}."),
        Source::Benchmark(s) => format!("Reference: benchmark, {s}."),
    }
}

fn heading(c: &Check) -> String {
    if c.unit.is_empty() {
        c.quantity.into()
    } else {
        format!("{} ({})", c.quantity, c.unit)
    }
}

fn order(o: &Outcome) -> String {
    match o.order {
        None => "-".into(),
        Some(Observed::Reference(p)) => format!("{p:.1}"),
        Some(Observed::Differences(p)) => format!("{p:.1} (d)"),
    }
}

fn with_unit(value: f64, unit: &str) -> String {
    format!("{} {unit}", number(value)).trim_end().into()
}

/// Five significant digits, without zeros at the end; powers of ten for very
/// large and very small numbers.
fn number(v: f64) -> String {
    let scientific = format!("{v:.4e}");
    let Some((digits, power)) = scientific.split_once('e') else {
        return scientific; // not finite
    };
    let power: i32 = power.parse().unwrap_or(0);
    let trim = |s: &str| -> String {
        if s.contains('.') {
            s.trim_end_matches('0').trim_end_matches('.').into()
        } else {
            s.into()
        }
    };
    if v == 0.0 {
        "0".into()
    } else if (-3..=6).contains(&power) {
        trim(&format!("{v:.*}", (4 - power).max(0) as usize))
    } else {
        format!("{}e{power}", trim(digits))
    }
}

fn percent(part: f64) -> String {
    let p = 100.0 * part;
    if p != 0.0 && p.abs() < 0.001 {
        format!("{p:.0e} %")
    } else {
        format!("{} %", number((p * 1000.0).round() / 1000.0))
    }
}

/// The anchor a heading gets on the usual Markdown pages.
fn anchor(title: &str) -> String {
    (title.to_lowercase().chars())
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-'))
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

#[cfg(test)]
#[path = "table_tests.rs"]
mod tests;

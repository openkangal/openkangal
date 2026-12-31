// SPDX-License-Identifier: AGPL-3.0-or-later
//! A model packed by the open exchange standard: what it says of itself, and,
//! once a person allowed the file by its hash, its course by itself
//! (docs/design/exchanged-models.md). The hash is typed for each run and kept
//! nowhere.

use crate::arguments::Order;
use crate::code;
use kangal_base::csv;
use kangal_core::name::RUN_PROGRAM;
use kangal_packed::alone::{Course, Given, Run};
use kangal_packed::description::{Description, Role, Variable, Version};
use kangal_packed::{worker, Package};
use kangal_simjob::Launch;
use serde_json::{json, Value};
use std::path::Path;

/// Tells or runs it, and gives the code to end with.
pub fn run(order: &Order) -> u8 {
    match go_through(order) {
        Ok((code, text)) => {
            println!("{text}");
            code
        }
        Err((code, why)) => {
            match order.json {
                true => println!("{}", pretty(&json!({"code": code, "error": why}))),
                false => eprintln!("{RUN_PROGRAM}: {why}"),
            }
            code
        }
    }
}

type Refused = (u8, String);

fn go_through(order: &Order) -> Result<(u8, String), Refused> {
    let file = Path::new(&order.file);
    let package = worker::read(file).map_err(|e| (code::INPUT, e.to_string()))?;
    let asked = Run {
        stop: order.until,
        step: order.step,
        given: given(&order.inputs).map_err(|e| (code::ARGUMENTS, e))?,
        ..Run::default()
    };
    let Some(allowed) = &order.allow else {
        let text = match order.json {
            true => pretty(&about(&package)),
            false => about_text(&package),
        };
        return Ok((code::NOT_ALL, text));
    };
    // Told before a process is started for it.
    let of = &package.description;
    asked.plan(of).map_err(|e| (code::INPUT, e.to_string()))?;
    let quiet = order.quiet;
    let mut last = 0;
    let mut follow = |now: &kangal_simjob::Snapshot| {
        let part = now.fraction.map_or(0, |f| (10.0 * f) as u32);
        if part > last && !quiet {
            last = part;
            eprintln!("{part}0 %");
        }
        true
    };
    let launch = Launch::usual();
    let done = worker::run(file, allowed, asked, worker::PATIENCE, launch, &mut follow);
    let (course, words) = done.map_err(|e| (code::NOT_ALL, e.to_string()))?;
    if !quiet {
        words.iter().for_each(|w| eprintln!("{}: {w}", of.name));
    }
    let names = with_units(of, &course.names);
    if let Some(place) = &order.table {
        let failed = |e: std::io::Error| (code::NOT_WRITTEN, format!("{place}: {e}"));
        std::fs::write(place, table(&names, &course)).map_err(failed)?;
    }
    let text = match order.json {
        true => {
            let out = json!({
                "file": order.file, "code": code::DONE, "ended": course.ended,
                "names": course.names, "times": course.times, "values": course.values,
                "said": words,
            });
            pretty(&out)
        }
        false => end_text(&names, &course),
    };
    Ok((code::DONE, text))
}

fn pretty(v: &Value) -> String {
    serde_json::to_string_pretty(v).unwrap_or_default()
}

fn given(inputs: &[(String, String)]) -> Result<Vec<Given>, String> {
    let one = |(name, text): &(String, String)| {
        let value = match text.as_str() {
            "true" => Some(1.0),
            "false" => Some(0.0),
            _ => text.parse().ok(),
        };
        let value = value.ok_or_else(|| format!("{name} = {text}: a packed model takes a number"));
        value.map(|v| Given {
            name: name.clone(),
            points: vec![[0.0, v]],
        })
    };
    inputs.iter().map(one).collect()
}

fn version(of: &Description) -> &'static str {
    match of.version {
        Version::Two => "2.0",
        Version::Three => "3.0",
    }
}

/// The variables a person deals with, and as what.
fn shown(of: &Description) -> impl Iterator<Item = (&Variable, &'static str)> {
    of.variables.iter().filter_map(|v| {
        let role = match v.role {
            Role::Input => "input",
            Role::Output => "output",
            Role::Parameter => "parameter",
            _ => return None,
        };
        Some((v, role))
    })
}

fn about(package: &Package) -> Value {
    let of = &package.description;
    let variable = |(v, role): (&Variable, &str)| {
        json!({
            "name": v.name, "role": role, "unit": v.unit, "start": v.start,
            "min": v.min, "max": v.max, "text": v.text,
        })
    };
    let experiment = of.experiment;
    json!({
        "code": code::NOT_ALL,
        "name": of.name, "version": version(of), "text": of.text, "made_with": of.tool,
        "author": of.author, "license": of.license,
        "in_step": of.in_step.is_some(), "by_slopes": of.by_slopes.is_some(),
        "needs_its_tool": of.in_step.as_ref().is_some_and(|k| k.needs_tool),
        "platforms": package.platforms(),
        "runs_here": package.library().is_ok(),
        "until": experiment.stop, "step": experiment.step,
        "variables": shown(of).map(variable).collect::<Vec<_>>(),
        "hash": package.hash,
    })
}

fn about_text(package: &Package) -> String {
    let of = &package.description;
    let mut out = vec![format!("{} (version {})", of.name, version(of))];
    let mut line = |what: &str, text: &str| {
        if !text.is_empty() {
            out.push(format!("  {what}: {text}"));
        }
    };
    line("what", &of.text);
    line("made with", &of.tool);
    line("author", &of.author);
    line("licence", &of.license);
    line("libraries for", &package.platforms().join(", "));
    if of.in_step.as_ref().is_some_and(|k| k.needs_tool) {
        line("needs", "the program it was made with, on this computer");
    }
    for (v, role) in shown(of) {
        let start = v.start.as_deref().unwrap_or_default();
        let unit = v.unit.as_deref().unwrap_or_default();
        let text = format!("{} {start} {unit}", v.name);
        line(role, text.trim_end());
    }
    out.push(match package.library() {
        Ok(_) => format!(
            "It was not run. It is foreign code and may do all that you may. If you trust whoever made it, add\n  --allow {}",
            package.hash
        ),
        Err(why) => why.to_string(),
    });
    out.join("\n")
}

/// The names with their units in brackets.
fn with_units(of: &Description, names: &[String]) -> Vec<String> {
    let one = |n: &String| match of.variable(n).and_then(|v| v.unit.as_ref()) {
        Some(unit) => format!("{n} [{unit}]"),
        None => n.clone(),
    };
    names.iter().map(one).collect()
}

/// A line for each time, every digit of it.
fn table(names: &[String], course: &Course) -> String {
    let mut head = vec!["time [s]"];
    head.extend(names.iter().map(String::as_str));
    let mut out = csv::line(&head, ',');
    for (t, row) in course.times.iter().zip(&course.values) {
        let cells: Vec<String> = std::iter::once(t).chain(row).map(f64::to_string).collect();
        let cells: Vec<&str> = cells.iter().map(String::as_str).collect();
        out.push_str(&csv::line(&cells, ','));
    }
    out
}

fn end_text(names: &[String], course: &Course) -> String {
    let time = course.times.last().copied().unwrap_or(0.0);
    let mut out = vec![match course.ended {
        true => format!("the model ended the run at {time} s"),
        false => format!("at {time} s"),
    }];
    let last = course.values.last().into_iter().flatten();
    out.extend(names.iter().zip(last).map(|(n, v)| format!("  {n} = {v}")));
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_has_a_line_for_each_time() {
        let course = Course {
            names: vec!["h".into(), "v".into()],
            times: vec![0.0, 0.5],
            values: vec![vec![1.0, 0.0], vec![0.25, -2.5]],
            ended: false,
        };
        let names = ["h [m]".to_owned(), "v".to_owned()];
        let own = table(&names, &course);
        let lines: Vec<&str> = own.lines().collect();
        assert_eq!(lines, ["time [s],h [m],v", "0,1,0", "0.5,0.25,-2.5"]);
        assert_eq!(
            end_text(&names, &course),
            "at 0.5 s\n  h [m] = 0.25\n  v = -2.5"
        );
    }

    #[test]
    fn values_are_numbers_or_yes_and_no() {
        let of = |t: &str| given(&[("k".to_owned(), t.to_owned())]);
        assert_eq!(of("2.5").unwrap()[0].points, [[0.0, 2.5]]);
        assert_eq!(of("true").unwrap()[0].points, [[0.0, 1.0]]);
        assert!(of("2 mm").is_err());
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! What was asked for on the command line.

use crate::code;
use kangal_core::name::{ending, RUN_PROGRAM};
use kangal_core::runs::MOST_AT_ONCE;

#[derive(Debug, PartialEq)]
pub enum Asked {
    Help,
    Version,
    Run(Order),
}

#[derive(Debug, Default, PartialEq)]
pub struct Order {
    pub file: String,
    /// Names; empty: all.
    pub studies: Vec<String>,
    /// Names and values as they were written.
    pub inputs: Vec<(String, String)>,
    pub table: Option<String>,
    pub report: Option<String>,
    pub save: bool,
    pub json: bool,
    pub quiet: bool,
    pub threads: Option<usize>,
    /// Of a packed model: the step and the end, s, and the hash of the file
    /// that is allowed to run.
    pub step: Option<f64>,
    pub until: Option<f64>,
    pub allow: Option<String>,
    /// GB, for all studies together.
    pub memory: Option<usize>,
    pub at_once: Option<usize>,
}

/// The arguments after the name of the program; else in words what is wrong.
pub fn read(args: impl Iterator<Item = String>) -> Result<Asked, String> {
    let mut order = Order::default();
    let mut file = None;
    let mut args = args;
    let mut only_names = false;
    while let Some(arg) = args.next() {
        if only_names || !arg.starts_with('-') {
            if file.replace(arg).is_some() {
                return Err("one file at a time".into());
            }
            continue;
        }
        let (name, joined) = match arg.split_once('=') {
            Some((name, value)) => (name.to_owned(), Some(value.to_owned())),
            None => (arg, None),
        };
        let has_value = joined.is_some();
        let mut value = || {
            let value = joined.clone().or_else(|| args.next());
            let value = value.filter(|v| !v.is_empty());
            value.ok_or_else(|| format!("{name} needs a value"))
        };
        match name.as_str() {
            "--study" => order.studies.push(value()?),
            "--set" => {
                let input = value()?;
                let parts = input.split_once('=');
                let parts = parts.map(|(n, v)| (n.trim().to_owned(), v.trim().to_owned()));
                let parts = parts.filter(|(n, v)| !n.is_empty() && !v.is_empty());
                let parts = parts.ok_or_else(|| format!("--set {input}: write NAME=VALUE"))?;
                order.inputs.push(parts);
            }
            "--table" => order.table = Some(value()?),
            "--report" => order.report = Some(value()?),
            "--threads" => order.threads = Some(count(&name, &value()?, 256)?),
            "--memory" => order.memory = Some(count(&name, &value()?, 1024)?),
            "--at-once" => order.at_once = Some(count(&name, &value()?, MOST_AT_ONCE)?),
            "--step" => order.step = Some(seconds(&name, &value()?)?),
            "--until" => order.until = Some(seconds(&name, &value()?)?),
            "--allow" => order.allow = Some(value()?.to_lowercase()),
            _ if has_value => return Err(format!("{name} takes no value, or is not known")),
            "--save" => order.save = true,
            "--json" => order.json = true,
            "--quiet" | "-q" => order.quiet = true,
            "--help" | "-h" => return Ok(Asked::Help),
            "--version" | "-V" => return Ok(Asked::Version),
            "--" => only_names = true,
            _ => return Err(format!("{name} is not known")),
        }
    }
    order.file = file.ok_or("which file?")?;
    fits(&order)?;
    Ok(Asked::Run(order))
}

impl Order {
    /// Is the file a packed model, and no analysis?
    pub fn is_packed(&self) -> bool {
        let ending = std::path::Path::new(&self.file).extension();
        ending.is_some_and(|e| e.eq_ignore_ascii_case(PACKED))
    }
}

/// The ending of a model packed by the open exchange standard.
const PACKED: &str = "fmu";

/// An option that would be passed over is refused.
fn fits(order: &Order) -> Result<(), String> {
    let of_an_analysis = [
        ("--study", !order.studies.is_empty()),
        ("--report", order.report.is_some()),
        ("--save", order.save),
        ("--threads", order.threads.is_some()),
        ("--memory", order.memory.is_some()),
        ("--at-once", order.at_once.is_some()),
    ];
    let of_a_model = [
        ("--step", order.step.is_some()),
        ("--until", order.until.is_some()),
    ];
    let (wrong, what) = match order.is_packed() {
        true => (&of_an_analysis[..], "an analysis"),
        false => (&of_a_model[..], "a packed model"),
    };
    match wrong.iter().find(|(_, is_there)| *is_there) {
        Some((name, _)) => Err(format!("{name} is for {what}")),
        None => Ok(()),
    }
}

fn seconds(name: &str, value: &str) -> Result<f64, String> {
    let v = value.parse().ok().filter(|v: &f64| v.is_finite());
    v.ok_or_else(|| format!("{name} {value}: a number of seconds"))
}

fn count(name: &str, value: &str, most: usize) -> Result<usize, String> {
    let n = value.parse().ok().filter(|n| (1..=most).contains(n));
    n.ok_or_else(|| format!("{name} {value}: a whole number from 1 to {most}"))
}

pub fn usage() -> String {
    format!(
        "{RUN_PROGRAM} FILE.{} [options]

Opens an analysis, changes inputs, computes what is not up to date and tells
the values. The files stay as they are unless --save is given.

  --study NAME        only this study and those it needs; may be repeated
  --set NAME=VALUE    a parameter of the part or product, in mm, degrees or with
                      a unit: --set \"Wall=2.5\" --set \"Bore=0.5in\". Where several
                      documents have the name: --set \"Bracket/Wall=2.5\"
  --table FILE        the values as a table for a spreadsheet (CSV)
  --report FILE       the report of the analysis as a page (HTML)
  --save              save the analysis with its results, and what --set changed
  --json              answer as JSON, with every digit
  --at-once N         studies computed at the same time (2)
  --threads N         threads for all of them (as many as there are)
  --memory GB         memory for the equations of all of them
  --allow HASH        run the packed model with this hash, if a block diagram has it
  --quiet, -q         no word on the way
  --help, --version

{RUN_PROGRAM} FILE.{PACKED} [options]

Tells what a packed model says of itself and the hash of its file. With
--allow it is run by itself. It is foreign code and may do all that you may:
allow only a file from someone you trust.

  --allow HASH        run it, if the file has this hash
  --set NAME=VALUE    a value for a variable, a number in the unit of the model
  --step S, --until S the step and the end in seconds, else as the model has them
  --table, --json, --quiet as above

Ends with {} when all is computed, {} when a study failed or lacks something,
{} for wrong arguments, {} when the file or an input cannot be used, {} when a
file could not be written.",
        ending::ANALYSIS,
        code::DONE,
        code::NOT_ALL,
        code::ARGUMENTS,
        code::INPUT,
        code::NOT_WRITTEN,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(line: &[&str]) -> Result<Asked, String> {
        read(line.iter().map(|a| (*a).to_owned()))
    }

    #[test]
    fn both_ways_to_write_a_value_are_read() {
        let line = [
            "a.kanalysis",
            "--set",
            "Wall=2 * Rib",
            "--set=Bore=3mm",
            "--study=Static.1",
            "--threads",
            "2",
            "--json",
        ];
        let Ok(Asked::Run(order)) = asked(&line) else {
            panic!("it is read");
        };
        let input = |n: &str, v: &str| (n.to_owned(), v.to_owned());
        assert_eq!(
            order.inputs,
            [input("Wall", "2 * Rib"), input("Bore", "3mm")]
        );
        assert_eq!(order.studies, ["Static.1"]);
        assert_eq!(
            (order.threads, order.json, order.save),
            (Some(2), true, false)
        );
    }

    #[test]
    fn options_of_the_other_sort_of_file_are_refused() {
        let line = ["Ball.FMU", "--step", "0.1", "--until=3", "--allow", "AB"];
        let Ok(Asked::Run(order)) = asked(&line) else {
            panic!("it is read");
        };
        assert!(order.is_packed());
        assert_eq!((order.step, order.until), (Some(0.1), Some(3.0)));
        assert_eq!(order.allow.as_deref(), Some("ab"));
        let wrong = |line: &[&str]| asked(line).unwrap_err();
        assert_eq!(wrong(&["a.fmu", "--save"]), "--save is for an analysis");
        let step = wrong(&["a.kanalysis", "--step=1"]);
        assert_eq!(step, "--step is for a packed model");
        // For the models in a block diagram.
        let both = asked(&["a.kanalysis", "--allow", "AB"]);
        assert!(matches!(both, Ok(Asked::Run(o)) if o.allow.as_deref() == Some("ab")));
        assert!(wrong(&["a.fmu", "--step", "inf"]).contains("seconds"));
    }

    #[test]
    fn what_is_wrong_is_told() {
        let wrong = |line: &[&str]| asked(line).unwrap_err();
        assert_eq!(wrong(&[]), "which file?");
        assert_eq!(wrong(&["a", "b"]), "one file at a time");
        assert_eq!(
            wrong(&["a", "--set", "Wall"]),
            "--set Wall: write NAME=VALUE"
        );
        assert_eq!(wrong(&["a", "--table"]), "--table needs a value");
        assert_eq!(wrong(&["a", "--fast"]), "--fast is not known");
        assert!(wrong(&["a", "--threads", "0"]).contains("from 1 to"));
        assert_eq!(asked(&["--help"]), Ok(Asked::Help));
        // A name that begins with a dash.
        assert!(matches!(asked(&["--", "-a"]), Ok(Asked::Run(o)) if o.file == "-a"));
    }
}

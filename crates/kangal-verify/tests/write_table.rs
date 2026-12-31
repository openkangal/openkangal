// SPDX-License-Identifier: AGPL-3.0-or-later
//! Writes docs/verification.md and the number of problems in README.md, only
//! when asked for:
//!
//! `WRITE_VERIFICATION=1 cargo test --release -p kangal-verify --test write_table write_the_table -- --ignored --nocapture`
//!
//! It takes hours. What is computed is kept in `target/verification`; after a
//! break `WRITE_VERIFICATION=continue` takes it from there. That is only right
//! when the program is the same as before the break.

use kangal_verify::{all, kept, study, table, Problem, Status};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn solved(problems: &[Problem]) -> impl Iterator<Item = &Problem> {
    let is_solved = |p: &&Problem| matches!(p.status, Status::Solved(_));
    problems.iter().filter(is_solved)
}

const SAID: &str = " problems with known answers";

/// `readme` with `count` as the number of problems it tells.
fn told(readme: &str, count: usize) -> Option<String> {
    let end = readme.find(SAID)?;
    let digits = readme[..end].bytes().rev();
    let start = end - digits.take_while(u8::is_ascii_digit).count();
    (start < end).then(|| format!("{}{count}{}", &readme[..start], &readme[end..]))
}

#[test]
#[ignore = "computes every problem at every size and writes docs/verification.md"]
fn write_the_table() {
    let wish = std::env::var("WRITE_VERIFICATION").unwrap_or_default();
    if !matches!(&*wish, "1" | "continue") {
        println!("WRITE_VERIFICATION=1 is not set: nothing computed, nothing written");
        return;
    }
    let folder = root().join("target/verification");
    std::fs::create_dir_all(&folder).expect("target/verification");
    let problems = all();
    let count = solved(&problems).count();
    let mut studies = Vec::new();
    for (i, p) in solved(&problems).enumerate() {
        let file = folder.join(format!("{}.txt", p.id));
        let before = std::fs::read_to_string(&file).ok();
        let before = before.filter(|_| wish == "continue");
        let there = before.and_then(|text| kept::read(p, &text));
        let word = if there.is_some() { "kept" } else { "computed" };
        println!("{} of {count}: {} ({word})", i + 1, p.id);
        let new = || study(p, usize::MAX).unwrap_or_else(|e| panic!("{}: {e}", p.id));
        let one = there.unwrap_or_else(new);
        std::fs::write(&file, kept::text(&one)).expect("the runs of a problem");
        studies.push(one);
    }
    let path = root().join("docs/verification.md");
    std::fs::write(&path, table::render(&studies, &problems)).expect("docs/verification.md");
    let path = root().join("README.md");
    let readme = std::fs::read_to_string(&path).expect("README.md");
    let readme = told(&readme, count).expect("README.md tells how many problems");
    std::fs::write(&path, readme).expect("README.md");
    // The table is written also when a problem fails, to show by how much.
    let failed: Vec<&str> = (studies.iter())
        .filter(|s| !s.passed())
        .map(|s| s.problem.id)
        .collect();
    assert!(failed.is_empty(), "off their references: {failed:?}");
}

/// Before a release (docs/RELEASING.md): the table and the README are of the
/// problems there are now. It computes nothing.
#[test]
#[ignore = "true only after the table was written, which takes hours"]
fn the_table_is_that_of_the_problems() {
    let table = std::fs::read_to_string(root().join("docs/verification.md")).expect("the table");
    let problems = all();
    let missing: Vec<&str> = solved(&problems)
        .filter(|p| !table.contains(&format!("\n## {}\n", p.title)))
        .map(|p| p.id)
        .collect();
    assert!(missing.is_empty(), "not in the table: {missing:?}");
    let readme = std::fs::read_to_string(root().join("README.md")).expect("README.md");
    let count = solved(&problems).count();
    let now = told(&readme, count).expect("README.md tells how many problems");
    assert!(readme == now, "README.md does not tell {count} problems");
}

#[test]
fn the_number_in_the_readme_is_replaced() {
    let text = "a\n- 53 problems with known answers are solved\n";
    let new = "a\n- 132 problems with known answers are solved\n";
    assert_eq!(told(text, 132).as_deref(), Some(new));
    assert_eq!(told("- some problems with known answers", 1), None);
}

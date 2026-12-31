// SPDX-License-Identifier: AGPL-3.0-or-later
//! Names of files made in one go: without the characters a system does not
//! take, and none twice.

use std::collections::HashSet;

/// `text` as (a part of) the name of a file.
pub fn safe(text: &str) -> String {
    let bad = |c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c);
    let clean = text.replace(bad, "-");
    clean
        .trim_matches(|c: char| c.is_whitespace() || c == '.')
        .to_owned()
}

/// The longest name made from a pattern.
const LONGEST: usize = 120;

/// `pattern` with every `{key}` as `values` has it: `{number}_{name}`. A key
/// that is not known stays as it is written, so that it is seen.
pub fn from_pattern(pattern: &str, values: &[(&str, String)]) -> String {
    let filled = values.iter().fold(pattern.to_owned(), |t, (key, v)| {
        t.replace(&format!("{{{key}}}"), v)
    });
    safe(&safe(&filled).chars().take(LONGEST).collect::<String>())
}

/// The names given so far.
#[derive(Clone, Debug, Default)]
pub struct Names(HashSet<String>);

impl Names {
    /// `stem.ending`, or `stem_2.ending`, ... when that is given already.
    /// Large and small letters are one, as on most systems.
    pub fn free(&mut self, stem: &str, ending: &str) -> String {
        let stem = match safe(stem) {
            s if s.is_empty() => "Part".to_owned(),
            s => s,
        };
        let mut name = format!("{stem}.{ending}");
        let mut n = 2;
        while !self.0.insert(name.to_lowercase()) {
            name = format!("{stem}_{n}.{ending}");
            n += 1;
        }
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_one_a_system_takes_and_given_once() {
        assert_eq!(safe(" A/12: 3\" <x>. "), "A-12- 3- -x-");
        let mut names = Names::default();
        assert_eq!(names.free("Pin", "stl"), "Pin.stl");
        assert_eq!(names.free("pin", "stl"), "pin_2.stl");
        assert_eq!(names.free("Pin", "stl"), "Pin_3.stl");
        assert_eq!(names.free("Pin", "csv"), "Pin.csv");
        assert_eq!(names.free("..", "stl"), "Part.stl");
    }

    #[test]
    fn a_pattern_is_filled_and_kept_short() {
        let values = [("name", "A/12".to_owned()), ("count", "5".to_owned())];
        assert_eq!(
            from_pattern("{name}_{count}x_{size}", &values),
            "A-12_5x_{size}"
        );
        let long = [("name", "x".repeat(300))];
        assert_eq!(from_pattern("{name}", &long).len(), 120);
    }
}

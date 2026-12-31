// SPDX-License-Identifier: AGPL-3.0-or-later
//! The log as it goes with a report (docs/design/site.md, "The report"): the
//! folder of the person is written `~`, for it often bears their name.

/// `log` without the home folder of whoever runs the program.
pub(super) fn left_out(log: &str) -> String {
    let homes = ["USERPROFILE", "HOME"].map(|name| std::env::var(name).unwrap_or_default());
    homes
        .iter()
        .fold(log.to_owned(), |log, home| without(&log, home))
}

fn without(log: &str, home: &str) -> String {
    let home = home.trim_end_matches(['/', '\\']);
    // `/` or `C:` alone is nobody's folder.
    if home.len() < 4 {
        return log.to_owned();
    }
    // As it is, with the other slashes, and as `{:?}` prints it.
    let ways = [
        home.to_owned(),
        home.replace('\\', "/"),
        home.replace('\\', "\\\\"),
    ];
    let mut out = String::with_capacity(log.len());
    let mut rest = log;
    while let Some(next) = rest.chars().next() {
        let way = ways.iter().find(|w| begins(rest, w));
        match way {
            Some(way) => {
                out.push('~');
                rest = &rest[way.len()..];
            }
            None => {
                out.push(next);
                rest = &rest[next.len_utf8()..];
            }
        }
    }
    out
}

/// Does `text` begin with the folder `way`, and not with one whose name is
/// longer? Capitals do not count, as on most systems.
fn begins(text: &str, way: &str) -> bool {
    let start = text.get(..way.len());
    let after = text.get(way.len()..).and_then(|t| t.chars().next());
    start.is_some_and(|s| s.eq_ignore_ascii_case(way))
        && after.is_none_or(|c| !(c.is_alphanumeric() || c == '_' || c == '-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_of_the_person_is_not_named() {
        let log = "a C:\\Users\\Ada\\x.kpart b c:/users/ada/y.kpart \"C:\\\\Users\\\\Ada\\\\z\" C:\\Users\\Adam ç";
        assert_eq!(
            without(log, "C:\\Users\\Ada\\"),
            "a ~\\x.kpart b ~/y.kpart \"~\\\\z\" C:\\Users\\Adam ç"
        );
        assert_eq!(without("/home/ada/a.kpart", "/home/ada"), "~/a.kpart");
        for none in ["", "/", "C:\\"] {
            assert_eq!(without("/a C:\\b", none), "/a C:\\b");
        }
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the site is (docs/design/site.md); its pages are in `pages`. The
//! address stands once, in `kangal-name`; a setting replaces it, for a trial of
//! the site or a firm that keeps one of its own.

use super::LIVE;
use crate::options::table::GENERAL;
use crate::options::{Options, Row, RowKind, Setter};

/// Another address instead of the project's.
pub static ADDRESS: Row = Row::new(
    "o_site_address",
    "site_address",
    &GENERAL,
    "og_site",
    RowKind::Text,
)
.advanced()
.set_by(Setter::Person)
.shown(|_| LIVE || cfg!(debug_assertions));

/// The support buttons are shown.
pub static SUPPORT: Row = Row::new(
    "o_site_support",
    "site_support",
    &GENERAL,
    "og_site",
    RowKind::Flag(true),
)
.shown(shown);

/// The program asks once a day whether there is a newer version, and tells
/// what concerns security. Without it nothing is asked, for the other notices
/// neither.
pub static NEWER: Row = Row::new(
    "o_site_newer",
    "site_newer",
    &GENERAL,
    "og_site",
    RowKind::Flag(true),
)
.set_by(Setter::Person)
.shown(shown);

/// Notices about releases.
pub static RELEASES: Row = Row::new(
    "o_site_releases",
    "site_releases",
    &GENERAL,
    "og_site",
    RowKind::Flag(true),
)
.set_by(Setter::Person)
.shown(asks);

/// Notices with news of the project.
pub static NEWS: Row = Row::new(
    "o_site_news",
    "site_news",
    &GENERAL,
    "og_site",
    RowKind::Flag(false),
)
.set_by(Setter::Person)
.shown(asks);

/// Notices of events.
pub static EVENTS: Row = Row::new(
    "o_site_events",
    "site_events",
    &GENERAL,
    "og_site",
    RowKind::Flag(false),
)
.set_by(Setter::Person)
.shown(asks);

/// The settings of this module, for the registry.
pub static ROWS: &[Row] = &[NEWER, RELEASES, NEWS, EVENTS, SUPPORT, ADDRESS];

fn shown(options: &Options) -> bool {
    LIVE || on_trial(options)
}

/// The rows of the other notices: they come with the same question.
fn asks(options: &Options) -> bool {
    shown(options) && options.flag(&NEWER)
}

/// A debug build with an address in its settings is a trial of the site
/// there. A release never is: nothing but [`LIVE`] turns the site on in it.
pub(super) fn on_trial(options: &Options) -> bool {
    cfg!(debug_assertions) && usable(&options.text(&ADDRESS)).is_some()
}

/// Where reports are sent and notices read, below the base.
pub(super) const REPORTS: &str = "api/v1/reports";
pub(super) const NOTICES: &str = "api/v1/notices";

/// The address the site is taken at: that of the settings, else the
/// project's. One that is no web address, or not encrypted, does not count.
pub fn base(options: &Options) -> String {
    let own = options.text(&ADDRESS);
    usable(&own).unwrap_or(crate::name::SITE).to_owned()
}

/// `text` as a base address: one that may be asked ([`may_ask`]), without a
/// question and a place in the page.
fn usable(text: &str) -> Option<&str> {
    let text = text.trim().trim_end_matches('/');
    (may_ask(text) && !text.contains(['?', '#'])).then_some(text)
}

/// Is `url` one the program may connect to: `https`, or in a debug build, for a
/// trial of the site, `http` on this very computer; no user name. The links to
/// the network ask this too, whatever they are handed.
pub fn may_ask(url: &str) -> bool {
    let (encrypted, rest) = match (url.strip_prefix("https://"), url.strip_prefix("http://")) {
        (Some(rest), _) => (true, rest),
        (_, Some(rest)) => (false, rest),
        _ => return false,
    };
    let odd = |c: char| c.is_whitespace() || c.is_control() || "@\\".contains(c);
    if rest.contains(odd) {
        return false;
    }
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    // An address in brackets has colons of its own.
    let name_end = host.rfind(']').map_or(0, |at| at + 1);
    let (name, port) = match host[name_end..].find(':') {
        Some(at) => host.split_at(name_end + at),
        None => (host, ""),
    };
    let good_port = port.is_empty() || port[1..].parse::<u16>().is_ok_and(|p| p > 0);
    let here = matches!(name, "localhost" | "127.0.0.1" | "[::1]");
    !name.is_empty() && good_port && (encrypted || here && cfg!(debug_assertions))
}

/// The page of the site at `base` that `url` names, from its slash on; an
/// address elsewhere, a long one or one with odd signs is none.
pub(super) fn page_of<'a>(url: &'a str, base: &str) -> Option<&'a str> {
    let path = url.strip_prefix(base)?;
    let own = path.starts_with('/') && !path.starts_with("//");
    let plain = |b: u8| b.is_ascii_graphic() && b != b'\\';
    (own && path.len() <= 200 && path.bytes().all(plain)).then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::options::RowValue;

    #[test]
    fn only_an_encrypted_address_or_this_computer_counts() {
        for good in [
            "https://example.org",
            "https://example.org:8443/kangal",
            "https://[2001:db8::1]:8443",
        ] {
            assert_eq!(usable(good), Some(good));
        }
        // Without encryption only for a trial, never in a release.
        for trial in [
            "http://localhost:8000",
            "http://127.0.0.1",
            "http://[::1]:8000",
        ] {
            assert_eq!(usable(trial).is_some(), cfg!(debug_assertions), "{trial}");
        }
        assert_eq!(
            usable(" https://example.org/ "),
            Some("https://example.org")
        );
        for bad in [
            "",
            "example.org",
            "https://",
            "https:///x",
            "http://example.org",
            "http://localhost.example.org",
            "https://a@example.org",
            "https://example.org?x=",
            "https://exa mple.org",
            "file:///etc/passwd",
            "http://localhost:",
            "https://example.org:",
            "https://example.org:70000",
            "https://example.org:80:80",
            "https://:443",
            "https://example.org\\@else.org",
        ] {
            assert_eq!(usable(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_page_is_one_of_the_site_itself() {
        let base = "https://openkangal.com";
        let page = |rest: &str| page_of(&format!("{base}{rest}"), base).map(str::to_owned);
        assert_eq!(page("/r/abc").as_deref(), Some("/r/abc"));
        let long = format!("/{}", "a".repeat(200));
        for odd in [
            "",
            ".example.org/r/1",
            "//example.org",
            "/r/a b",
            "/r/a\nb",
            "/r\\1",
            "/r/\u{202e}gpj",
            &long,
        ] {
            assert_eq!(page(odd), None, "{odd:?}");
        }
        assert_eq!(page_of("/r/abc", base), None);
    }

    #[test]
    fn an_agent_or_a_macro_does_not_say_where_the_program_connects() {
        use crate::options::table::OWN_PARTS_FOLDER;
        use crate::options::Refused;
        let mut o = Options::default();
        let own = RowValue::Text("https://example.org".into());
        let folder = RowValue::Text("//example.org/parts".into());
        for acts in [|| crate::acting::agent(true), crate::acting::script] {
            let _somebody = acts();
            assert_eq!(o.set(&ADDRESS, &own), Err(Refused::Person));
            assert_eq!(o.set(&NEWER, &RowValue::Flag(false)), Err(Refused::Person));
            assert_eq!(o.set(&OWN_PARTS_FOLDER, &folder), Err(Refused::Person));
        }
        {
            let _alone = crate::acting::agent(false);
            assert_eq!(o.set(&ADDRESS, &own), Err(Refused::Person));
            assert!(o.set(&OWN_PARTS_FOLDER, &folder).is_ok(), "its own storage");
        }
        assert!(o.set(&ADDRESS, &own).is_ok());
    }

    #[test]
    fn the_setting_replaces_the_address_of_the_project() {
        let mut o = Options::default();
        assert_eq!(base(&o), "https://openkangal.com");
        let own = |t: &str| RowValue::Text(t.to_owned());
        assert!(o.set(&ADDRESS, &own("https://example.org/")).is_ok());
        assert_eq!(base(&o), "https://example.org");
        assert!(o.set(&ADDRESS, &own("http://example.org")).is_ok());
        assert_eq!(base(&o), crate::name::SITE);
    }
}

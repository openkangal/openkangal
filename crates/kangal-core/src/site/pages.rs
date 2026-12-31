// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pages of the site the program can open, one line each: a page more,
//! or one shown somewhere else, is a change of its line (docs/design/site.md).

/// A page a person opens in the browser.
#[derive(Debug, PartialEq, Eq)]
pub struct Page {
    /// Its address below that of the site.
    pub name: &'static str,
    /// The text key of its link.
    pub text: &'static str,
    /// Where the link stands. Those shown nowhere have a command, a button or
    /// a mark of their own.
    pub shown: &'static [Place],
    pub switch: Switch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// At the end of the Help menu.
    Help,
    /// In the About window.
    About,
    /// In the Plugins window.
    Plugins,
    /// Where something is sent: a report, a sign-in.
    Report,
}

/// What has to be on for a page to be opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Switch {
    /// [`super::LIVE`].
    Site,
    /// [`super::ACCOUNTS`] too.
    Accounts,
}

pub const REPORT: &str = "report";
pub const GUIDE: &str = "guide";
pub const SUPPORT: &str = "support";
pub const DOWNLOAD: &str = "download";
pub const ACCOUNT: &str = "account";
pub const ACCOUNT_REPORTS: &str = "account/reports";

use Place::{About, Help, Plugins, Report};
use Switch::{Accounts, Site};

/// The table: address, text, places, switch.
#[rustfmt::skip]
pub static PAGES: &[Page] = &[
    page(REPORT, "site_to_report", &[], Site),
    page(GUIDE, "site_to_guide", &[], Site),
    page(SUPPORT, "site_to_support", &[], Site),
    page(DOWNLOAD, "site_to_download", &[], Site),
    page("changelog", "site_to_changelog", &[Help], Site),
    page("community", "site_to_community", &[Help], Site),
    page("contact", "site_to_contact", &[Help, About], Site),
    page("contact?topic=idea", "site_to_idea", &[Help], Site),
    page("plugins", "site_to_plugins", &[Plugins], Site),
    page("security", "site_to_security", &[About], Site),
    page("privacy", "site_to_privacy", &[About, Report], Site),
    page(ACCOUNT, "site_to_account", &[], Accounts),
    page(ACCOUNT_REPORTS, "site_to_reports", &[], Accounts),
];

const fn page(
    name: &'static str,
    text: &'static str,
    shown: &'static [Place],
    switch: Switch,
) -> Page {
    Page {
        name,
        text,
        shown,
        switch,
    }
}

impl Page {
    pub fn named(name: &str) -> Option<&'static Page> {
        PAGES.iter().find(|p| p.name == name)
    }

    /// Can it be opened, where the site is `live` and has `accounts`?
    pub(super) fn is_on(&self, live: bool, accounts: bool) -> bool {
        live && (self.switch == Site || accounts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_stands_once_and_waits_for_its_switch() {
        for page in PAGES {
            assert_eq!(Page::named(page.name), Some(page), "{} twice", page.name);
            let plain = |b: u8| b.is_ascii_lowercase() || b"/?=".contains(&b);
            assert!(page.name.bytes().all(plain));
            assert!(!page.is_on(false, true) && page.is_on(true, true));
            assert_eq!(page.is_on(true, false), page.switch == Site);
        }
        for own in [REPORT, GUIDE, SUPPORT, DOWNLOAD] {
            assert!(Page::named(own).is_some_and(|p| p.shown.is_empty()));
        }
    }
}

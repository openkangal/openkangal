// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why an update does not go on. Each has a text of the program by its key;
//! what the system said stands beside it as it is.

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    /// Neither the site nor the place of the package answered, or not with it.
    Unreached,
    /// The list is not signed by the project, or is no list.
    NotOurs,
    /// The list names no version later than this one.
    NotNewer,
    /// It has no package for this system.
    NoPackage,
    /// An address the program does not fetch from.
    Address,
    /// The package has another size or hash than the list says.
    Damaged,
    /// The package cannot be read, or holds what it should not.
    Package(String),
    /// Files may not be written where the program lies.
    Folder(String),
    /// The program lies where the system or another program keeps it.
    Managed,
    /// Another window of the program has an update beside it.
    Busy,
    /// The person stopped it.
    Stopped,
    /// A file could not be exchanged; everything is as it was.
    Exchange(String),
    /// The new version did not come up, and the one before is back.
    CameBack,
}

impl Why {
    /// The key of its text.
    pub fn key(&self) -> &'static str {
        match self {
            Why::Unreached => "upd_unreached",
            Why::NotOurs => "upd_not_ours",
            Why::NotNewer => "upd_not_newer",
            Why::NoPackage => "upd_no_package",
            Why::Address => "upd_address",
            Why::Damaged => "upd_damaged",
            Why::Package(_) => "upd_package",
            Why::Folder(_) => "upd_folder",
            Why::Managed => "upd_managed",
            Why::Busy => "upd_busy",
            Why::Stopped => "upd_stopped",
            Why::Exchange(_) => "upd_exchange",
            Why::CameBack => "upd_came_back",
        }
    }

    /// What stands beside the text: what the system said, or a name.
    pub fn more(&self) -> Option<&str> {
        match self {
            Why::Package(t) | Why::Folder(t) | Why::Exchange(t) => Some(t),
            _ => None,
        }
    }
}

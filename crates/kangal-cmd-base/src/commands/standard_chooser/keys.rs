// SPDX-License-Identifier: AGPL-3.0-or-later
//! The names of the rows and of their options.

pub const SEARCH: &str = "f_std_search";
pub const LIST: &str = "f_std_list";
pub const SIZE: &str = "f_std_size";
pub const LENGTH: &str = "f_std_length";
pub const DATA: &str = "f_std_data";
/// The folder of the user's own parts.
pub const FOLDER: &str = "f_std_folder";
pub(super) const GROUP: &str = "f_std_group";
pub(super) const STOCK: &str = "f_std_stock";
pub(super) const CLASS: &str = "f_std_class";
pub(super) const THREAD: &str = "f_std_thread";
pub(super) const DESIGNATION: &str = "f_std_designation";

pub(super) const OTHER_LENGTH: &str = "std_other_length";
pub(super) const THREADS: &[&str] = &["std_thread_plain", "std_thread_cut"];
/// All, then in the order of `Group::ALL`.
pub(super) const GROUPS: &[&str] = &[
    "std_all",
    "std_screws",
    "std_nuts",
    "std_washers",
    "std_spacers",
    "std_rivets",
    "std_inserts",
    "std_pins",
    "std_rings",
    "std_keys",
    "std_seals",
    "std_bearings",
    "std_profiles",
    "std_springs",
    "std_cells",
    "std_gears",
];
/// With the user's own part files as the last group, where they can be
/// placed.
pub(super) const GROUPS_AND_OWN: &[&str] = &[
    "std_all",
    "std_screws",
    "std_nuts",
    "std_washers",
    "std_spacers",
    "std_rivets",
    "std_inserts",
    "std_pins",
    "std_rings",
    "std_keys",
    "std_seals",
    "std_bearings",
    "std_profiles",
    "std_springs",
    "std_cells",
    "std_gears",
    "std_own",
];

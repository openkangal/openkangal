// SPDX-License-Identifier: AGPL-3.0-or-later
// Additional permission under section 7 of the GNU AGPL, version 3:
// If you convey this file, unmodified and in source or compiled form, as
// part of a model exported by OpenKangal, the rest of that exported model
// (its data, equations, parameters and any code of your own) is not covered
// by the GNU AGPL because of this file, and you may convey the whole under
// terms of your choice. Keep this notice and the address of the source of
// this file with it. Modified versions of this file remain under the AGPL.
// This permission holds for files that carry this notice only.
//! The notice at the head of every file of this crate, for the packages.

/// Word for word what stands at the head of each file.
pub const NOTICE: &str = "\
SPDX-License-Identifier: AGPL-3.0-or-later\n\
Additional permission under section 7 of the GNU AGPL, version 3:\n\
If you convey this file, unmodified and in source or compiled form, as\n\
part of a model exported by OpenKangal, the rest of that exported model\n\
(its data, equations, parameters and any code of your own) is not covered\n\
by the GNU AGPL because of this file, and you may convey the whole under\n\
terms of your choice. Keep this notice and the address of the source of\n\
this file with it. Modified versions of this file remain under the AGPL.\n\
This permission holds for files that carry this notice only.\n\
";

/// Where the source of this library is, for the version it was built from.
pub const SOURCE: &str = concat!(
    env!("CARGO_PKG_REPOSITORY"),
    "/tree/v",
    env!("CARGO_PKG_VERSION"),
    "/crates/kangal-given-out"
);

/// Stands in the finished library, so that whoever packs it knows it is this
/// one and reads this form of the data.
pub const MARK: &str = "kangal-given-out, data 1;";

/// The mark, the notice and the address, one after the other: the finished library
/// carries them itself, also when it is taken out of its package.
#[cfg(not(target_arch = "wasm32"))]
#[used]
#[no_mangle]
pub static KANGAL_GIVEN_OUT: [u8; MARK.len() + NOTICE.len() + SOURCE.len() + 2] = {
    let all = [MARK, "\n", NOTICE, SOURCE, "\n"];
    let mut out = [0; MARK.len() + NOTICE.len() + SOURCE.len() + 2];
    let (mut text, mut to) = (0, 0);
    while text < all.len() {
        let own = all[text].as_bytes();
        let mut i = 0;
        while i < own.len() {
            out[to] = own[i];
            to += 1;
            i += 1;
        }
        text += 1;
    }
    out
};

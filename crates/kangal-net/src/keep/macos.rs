// SPDX-License-Identifier: AGPL-3.0-or-later
//! macOS: the Keychain.

use kangal_core::name::SHOWN;
use security_framework::base::Error;
use security_framework::passwords::{
    delete_generic_password, get_generic_password, set_generic_password,
};

/// `errSecItemNotFound`.
const NOT_FOUND: i32 = -25300;

fn told(why: Error) -> String {
    why.to_string()
}

pub fn look(base: &str) -> Result<Option<String>, String> {
    match get_generic_password(SHOWN, base) {
        Ok(bytes) => match String::from_utf8(bytes) {
            Ok(text) => Ok(Some(text)),
            // The error would hold the content.
            Err(_) => Err("the entry cannot be read".into()),
        },
        Err(why) if why.code() == NOT_FOUND => Ok(None),
        Err(why) => Err(told(why)),
    }
}

pub fn keep(base: &str, text: &str) -> Result<(), String> {
    set_generic_password(SHOWN, base, text.as_bytes()).map_err(told)
}

pub fn forget(base: &str) -> Result<(), String> {
    match delete_generic_password(SHOWN, base) {
        Err(why) if why.code() != NOT_FOUND => Err(told(why)),
        _ => Ok(()),
    }
}

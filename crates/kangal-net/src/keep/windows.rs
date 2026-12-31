// SPDX-License-Identifier: AGPL-3.0-or-later
//! Windows: the Credential Manager. The entry stays on this computer and does
//! not travel with a roaming profile.

use keyring_core::api::CredentialStoreApi as _;
use keyring_core::{Entry, Error};
use std::collections::HashMap;
use windows_native_keyring_store::Store;

fn entry(base: &str) -> Result<Entry, Error> {
    let here = HashMap::from([("persistence", "Local")]);
    Store::new()?.build(kangal_core::name::SHOWN, base, Some(&here))
}

/// An error in words; one that holds the content is only named.
fn told(why: Error) -> String {
    match why {
        Error::BadEncoding(_) | Error::BadDataFormat(..) => "the entry cannot be read".into(),
        why => why.to_string(),
    }
}

pub fn look(base: &str) -> Result<Option<String>, String> {
    match entry(base).and_then(|e| e.get_password()) {
        Ok(text) => Ok(Some(text)),
        Err(Error::NoEntry) => Ok(None),
        Err(why) => Err(told(why)),
    }
}

pub fn keep(base: &str, text: &str) -> Result<(), String> {
    let entry = entry(base).map_err(told)?;
    entry.set_password(text).map_err(told)
}

pub fn forget(base: &str) -> Result<(), String> {
    match entry(base).and_then(|e| e.delete_credential()) {
        Ok(()) | Err(Error::NoEntry) => Ok(()),
        Err(why) => Err(told(why)),
    }
}

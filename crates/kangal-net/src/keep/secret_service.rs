// SPDX-License-Identifier: AGPL-3.0-or-later
//! Linux and its relatives: the Secret Service of the desktop (GNOME Keyring,
//! KWallet, KeePassXC). A machine without a desktop has none; then nothing is
//! kept.

use kangal_core::name::SHOWN;
use secret_service::blocking::{Item, SecretService};
use secret_service::{EncryptionType, Error};
use std::collections::HashMap;

fn told(why: Error) -> String {
    why.to_string()
}

/// How the entry is found again.
fn marks(base: &str) -> HashMap<&str, &str> {
    HashMap::from([("service", SHOWN), ("username", base)])
}

/// The first entry for `base`. A locked one is unlocked, which may ask the
/// person; without an entry nobody is asked.
fn entry<'a>(service: &'a SecretService<'a>, base: &str) -> Result<Option<Item<'a>>, Error> {
    let found = service.search_items(marks(base))?;
    if let Some(item) = found.unlocked.into_iter().next() {
        return Ok(Some(item));
    }
    let Some(item) = found.locked.into_iter().next() else {
        return Ok(None);
    };
    item.unlock()?;
    Ok(Some(item))
}

pub fn look(base: &str) -> Result<Option<String>, String> {
    let service = SecretService::connect(EncryptionType::Dh).map_err(told)?;
    let Some(item) = entry(&service, base).map_err(told)? else {
        return Ok(None);
    };
    // The error would hold the content.
    let text = String::from_utf8(item.get_secret().map_err(told)?);
    text.map(Some)
        .map_err(|_| "the entry cannot be read".into())
}

pub fn keep(base: &str, text: &str) -> Result<(), String> {
    let service = SecretService::connect(EncryptionType::Dh).map_err(told)?;
    let collection = service.get_default_collection().map_err(told)?;
    if collection.is_locked().map_err(told)? {
        collection.unlock().map_err(told)?;
    }
    let replace = true;
    let label = format!("{SHOWN} ({base})");
    let made = collection.create_item(&label, marks(base), text.as_bytes(), replace, "text/plain");
    made.map(|_| ()).map_err(told)
}

pub fn forget(base: &str) -> Result<(), String> {
    let service = SecretService::connect(EncryptionType::Dh).map_err(told)?;
    // Every one, should another program have stored a second.
    let found = service.search_items(marks(base)).map_err(told)?;
    let mut gone = Ok(());
    for item in found.locked.iter().chain(&found.unlocked) {
        gone = gone.and(item.unlock().and_then(|()| item.delete()).map_err(told));
    }
    gone
}

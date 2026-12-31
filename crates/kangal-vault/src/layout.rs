// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which program may read and write a vault: its layout has a version
//! (docs/design/vault.md, "Layout").

use crate::model::{Error, Settings, LAYOUT_VERSION};
use crate::store::VaultStore;
use crate::vault::Vault;

pub(crate) const SETTINGS: &str = "vault.json";

/// The settings of the vault in `store`, if this program reads its layout.
pub(crate) fn settings_in(store: &mut impl VaultStore) -> Result<Settings, Error> {
    let text = store
        .get(SETTINGS)
        .map_err(Error::Store)?
        .ok_or_else(|| Error::Invalid("this folder holds no vault".into()))?;
    let settings: Settings =
        serde_json::from_str(&text).map_err(|e| Error::Invalid(format!("vault.json: {e}")))?;
    if settings.version > LAYOUT_VERSION {
        return Err(Error::Invalid(
            concat!("this vault was made by a newer ", kangal_name::shown!()).into(),
        ));
    }
    Ok(settings)
}

impl<S: VaultStore> Vault<S> {
    /// Stores `text` over what is at `key`. A newer program may have taken the
    /// vault over since it was opened here: then nothing is written.
    pub(crate) fn put(&mut self, key: &str, text: &str) -> Result<(), Error> {
        settings_in(&mut self.store)?;
        self.store.put(key, text).map_err(Error::Store)
    }
}

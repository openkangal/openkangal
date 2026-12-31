// SPDX-License-Identifier: AGPL-3.0-or-later
//! The vault in a browser (docs/design/vault.md): `VaultStore` over the page's
//! local storage, one vault per name. Local storage holds a few megabytes:
//! enough to try it; a large vault would need the origin private file system (a
//! sync access handle in a worker).

use eframe::web_sys::Storage;
use kangal_vault::VaultStore;

pub struct BrowserStore {
    storage: Storage,
    /// `openkangal-vault:<name>:`
    prefix: String,
}

impl BrowserStore {
    pub fn open(name: &str, create: bool) -> Result<Self, String> {
        let storage = eframe::web_sys::window()
            .and_then(|w| w.local_storage().ok().flatten())
            .ok_or("this browser gives the page no local storage")?;
        let prefix = format!("{}-vault:{name}:", kangal_core::name::WORD);
        let store = BrowserStore { storage, prefix };
        if !create && store.keys("").is_empty() {
            return Err(format!("there is no vault called {name} in this browser"));
        }
        Ok(store)
    }

    fn keys(&self, start: &str) -> Vec<String> {
        let want = format!("{}{start}", self.prefix);
        let n = self.storage.length().unwrap_or(0);
        let mut out: Vec<String> = (0..n)
            .filter_map(|i| self.storage.key(i).ok().flatten())
            .filter(|k| k.starts_with(&want))
            .map(|k| k[self.prefix.len()..].to_owned())
            .collect();
        out.sort();
        out
    }

    fn name(&self, key: &str) -> String {
        format!("{}{key}", self.prefix)
    }
}

fn js(e: eframe::wasm_bindgen::JsValue) -> String {
    e.as_string()
        .unwrap_or_else(|| "local storage refused the write (full?)".into())
}

impl VaultStore for BrowserStore {
    fn get(&mut self, key: &str) -> Result<Option<String>, String> {
        self.storage.get_item(&self.name(key)).map_err(js)
    }
    fn put(&mut self, key: &str, text: &str) -> Result<(), String> {
        self.storage.set_item(&self.name(key), text).map_err(js)
    }
    fn put_new(&mut self, key: &str, text: &str) -> Result<bool, String> {
        if self.get(key)?.is_some() {
            return Ok(false);
        }
        self.put(key, text).map(|()| true)
    }
    fn delete(&mut self, key: &str) -> Result<(), String> {
        self.storage.remove_item(&self.name(key)).map_err(js)
    }
    fn list(&mut self, prefix: &str) -> Result<Vec<String>, String> {
        Ok(self.keys(prefix))
    }
    fn append(&mut self, key: &str, line: &str) -> Result<(), String> {
        let mut text = self.get(key)?.unwrap_or_default();
        text.push_str(line);
        text.push('\n');
        self.put(key, &text)
    }
}

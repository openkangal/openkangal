// SPDX-License-Identifier: AGPL-3.0-or-later
//! The materials of a plugin (docs/design/plugins.md): its libraries join
//! those of the user, as project libraries.

use crate::loaded::Loaded;
use kangal_core::i18n::tr;
use kangal_core::session::Session;

/// Reads the material libraries of `p`; what was done in words, or which of
/// them cannot be read and why.
pub fn read_materials(s: &mut Session, p: &Loaded) -> Result<String, String> {
    let names = p.manifest.as_ref().map(|m| m.materials.as_slice());
    let names = names.unwrap_or_default();
    for name in names {
        let text = p.files.get(name).map_or("", String::as_str);
        let place = format!("{}/{name}", p.place);
        let read = s.cx.library.attach(&place, text);
        read.map_err(|e| format!("{name}: {e}"))?;
    }
    let count = names.len().to_string();
    Ok(tr(s.lang, "pw_materials_read").replace("{}", &count))
}

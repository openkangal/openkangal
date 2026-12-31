// SPDX-License-Identifier: AGPL-3.0-or-later
//! A form with its settings, as a study or a load holds it. In a file it is
//! the name of the form and the settings by their names.

use super::{Setting, Settings};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};

/// A description that can be filled in.
pub trait Form: Sync + 'static {
    /// What it describes, for a message about an unknown one.
    const WHAT: &'static str;

    fn id(&self) -> &'static str;
    fn settings(&self) -> &'static [Setting];
    fn find(id: &str) -> Option<&'static Self>;

    /// Settings it learned to ask for after files were saved with it:
    /// [`Settings::stamp_with_later`].
    fn later(&self) -> &'static [&'static str] {
        &[]
    }
}

pub struct Filled<T: 'static> {
    pub of: &'static T,
    pub settings: Settings,
}

impl<T: 'static> Clone for Filled<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: 'static> Copy for Filled<T> {}

impl<T: Form> PartialEq for Filled<T> {
    fn eq(&self, other: &Self) -> bool {
        self.of.id() == other.of.id() && self.settings == other.settings
    }
}

impl<T: Form> std::fmt::Debug for Filled<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Stamps of several bodies write it: only what is asked for.
        f.write_str(&self.stamp())
    }
}

impl<T: Form> Filled<T> {
    pub fn usual(of: &'static T) -> Self {
        Filled {
            of,
            settings: Settings::usual(of.settings()),
        }
    }

    /// Changes setting `id`; `None` when it does not take `v`.
    pub fn with(self, id: &str, v: f64) -> Option<Self> {
        let settings = self.settings.with(id, v)?;
        Some(Filled { settings, ..self })
    }

    pub(super) fn stamp(&self) -> String {
        self.stamp_with_later(self.of.later())
    }

    /// [`Settings::stamp_with_later`].
    pub(super) fn stamp_with_later(&self, later: &[&str]) -> String {
        let settings = self.settings.stamp_with_later(later);
        format!("{} {settings}", self.of.id())
    }
}

#[derive(Serialize, Deserialize)]
struct Written {
    form: String,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    settings: Map<String, Value>,
}

impl<T: Form> Serialize for Filled<T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let form = self.of.id().to_owned();
        let mut settings = self.settings.written();
        // Asked for only since files were saved: written when it is not as usual, so what was
        // computed before stays up to date.
        let usual = Settings::usual(self.of.settings()).written();
        for id in self.of.later() {
            if settings.get(*id) == usual.get(*id) {
                settings.remove(*id);
            }
        }
        Written { form, settings }.serialize(s)
    }
}

impl<'d, T: Form> Deserialize<'d> for Filled<T> {
    fn deserialize<D: Deserializer<'d>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let Written { form, settings } = Written::deserialize(d)?;
        let what = T::WHAT;
        let of = T::find(&form)
            .ok_or_else(|| D::Error::custom(format!("{form} is no {what} of this version")))?;
        let settings = Settings::read(of.settings(), &settings)
            .map_err(|id| D::Error::custom(format!("{id} of the {what} {form}")))?;
        Ok(Filled { of, settings })
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! The list of the newest version, as the site gives it: a JSON object with the list
//! as **one text** and the signature over exactly the bytes of that text, so that
//! nothing has to be written again in the same way to check it.
//!
//! ```json
//! {"list": "{\"kind\":\"openkangal update 1\",...}", "signature": "<128 hexadecimal signs>"}
//! ```

use crate::{address, key, Why};
use ring::signature::{UnparsedPublicKey, ED25519};
use serde_json::Value;

/// Where the site gives it, below its address.
pub const PATH: &str = "api/v1/update";
/// The longest answer that is read.
pub const MOST: u64 = 64 * 1024;
/// The largest package; it is held in memory until it is checked.
pub const MOST_PACKAGE: u64 = 512 << 20;
/// What the list says of itself: a text the owner signs for something else is no
/// update, and a later form is not misread.
pub const KIND: &str = concat!(kangal_name::word!(), " update 1");

/// The package for one system.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
    /// `windows-x64`, as in the name of the package.
    pub system: String,
    pub url: String,
    /// Bytes.
    pub size: u64,
    pub sha256: [u8; 32],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct List {
    /// `0.1.2`
    pub version: String,
    pub packages: Vec<Package>,
}

/// The system this program is for. None where it does not exchange itself: a
/// macOS program is a folder whose signature covers all its files, and there is no
/// package of one yet.
pub fn system() -> Option<&'static str> {
    use std::env::consts::{ARCH, OS};
    Some(match (OS, ARCH) {
        ("windows", "x86_64") => "windows-x64",
        ("windows", "aarch64") => "windows-arm64",
        ("linux", "x86_64") => "linux-x64",
        ("linux", "aarch64") => "linux-arm64",
        _ => return None,
    })
}

impl List {
    /// The list in `answer`, when the holder of `key` has signed it.
    pub fn read(answer: &[u8], key: &[u8; 32]) -> Result<List, Why> {
        if answer.len() as u64 > MOST {
            return Err(Why::NotOurs);
        }
        let answer: Value = serde_json::from_slice(answer).map_err(|_| Why::NotOurs)?;
        let text = |name: &str| answer.get(name).and_then(Value::as_str);
        let (Some(list), Some(signature)) = (text("list"), text("signature")) else {
            return Err(Why::NotOurs);
        };
        let signature = key::bytes::<64>(signature).ok_or(Why::NotOurs)?;
        // Before anything in it is looked at.
        (UnparsedPublicKey::new(&ED25519, key).verify(list.as_bytes(), &signature))
            .map_err(|_| Why::NotOurs)?;
        List::of_text(list).ok_or(Why::NotOurs)
    }

    fn of_text(text: &str) -> Option<List> {
        let v: Value = serde_json::from_str(text).ok()?;
        if v.get("kind")?.as_str()? != KIND {
            return None;
        }
        let text = |v: &Value, name: &str| Some(v.get(name)?.as_str()?.to_owned());
        let package = |p: &Value| {
            Some(Package {
                system: text(p, "system")?,
                url: text(p, "url")?,
                size: p.get("size")?.as_u64()?,
                sha256: key::bytes(&text(p, "sha256")?)?,
            })
        };
        let packages = v.get("packages")?.as_array()?.iter().map(package);
        Some(List {
            version: text(&v, "version")?,
            packages: packages.collect::<Option<_>>()?,
        })
    }

    pub fn text(&self) -> String {
        let package = |p: &Package| {
            serde_json::json!({
                "system": p.system, "url": p.url, "size": p.size, "sha256": key::text(&p.sha256),
            })
        };
        let packages: Vec<Value> = self.packages.iter().map(package).collect();
        serde_json::json!({"kind": KIND, "version": self.version, "packages": packages}).to_string()
    }

    /// The package for `system`. `is_newer` says whether a version is later than the
    /// one that runs: an old list, signed as it is, must not bring back a version
    /// with a known fault.
    pub fn package(&self, system: &str, is_newer: impl Fn(&str) -> bool) -> Result<&Package, Why> {
        if !is_newer(&self.version) {
            return Err(Why::NotNewer);
        }
        let own = self.packages.iter().find(|p| p.system == system);
        let own = own.ok_or(Why::NoPackage)?;
        if !address::may_name(&own.url) {
            return Err(Why::Address);
        }
        if own.size == 0 || own.size > MOST_PACKAGE {
            return Err(Why::Damaged);
        }
        Ok(own)
    }
}

impl Package {
    /// Is `bytes` the package the list means?
    pub fn is(&self, bytes: &[u8]) -> bool {
        bytes.len() as u64 == self.size && Package::sum(bytes) == self.sha256
    }

    /// SHA-256 of `bytes`.
    pub fn sum(bytes: &[u8]) -> [u8; 32] {
        let sum = ring::digest::digest(&ring::digest::SHA256, bytes);
        let mut out = [0; 32];
        out.copy_from_slice(sum.as_ref());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::make::Signer;

    fn list() -> List {
        List {
            version: "0.2.0".into(),
            packages: vec![Package {
                system: "windows-x64".into(),
                url: format!("{}v0.2.0/a.zip", address::releases()),
                size: 3,
                sha256: key::bytes(
                    // Of "abc" (FIPS 180-2, appendix B.1).
                    "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
                )
                .unwrap(),
            }],
        }
    }

    #[test]
    fn a_list_counts_only_with_its_signature() {
        let (owner, other) = (Signer::new().unwrap(), Signer::new().unwrap());
        let answer = owner.answer(&list());
        let read = |answer: &str| List::read(answer.as_bytes(), &owner.public());
        assert_eq!(read(&answer), Ok(list()));
        assert_eq!(
            List::read(answer.as_bytes(), &other.public()),
            Err(Why::NotOurs)
        );
        // Another version under the same signature, also one written alike.
        for (from, to) in [("0.2.0", "0.3.0"), ("\\\"version", " \\\"version")] {
            let changed = answer.replacen(from, to, 1);
            assert_ne!(changed, answer);
            assert_eq!(read(&changed), Err(Why::NotOurs));
        }
        for odd in [
            "",
            "[]",
            "{}",
            "<html>",
            r#"{"list": "{}", "signature": ""}"#,
        ] {
            assert_eq!(read(odd), Err(Why::NotOurs), "{odd}");
        }
        let long = format!("{}{answer}", " ".repeat(MOST as usize));
        assert_eq!(read(&long), Err(Why::NotOurs));
    }

    #[test]
    fn something_else_the_owner_signs_is_no_list() {
        let owner = Signer::new().unwrap();
        for text in [
            "hello",
            r#"{"kind": "openkangal plugin 1", "version": "9.0.0", "packages": []}"#,
            r#"{"kind": "openkangal update 1", "version": "9.0.0", "packages": [{}]}"#,
        ] {
            let answer = owner.answer_of(text);
            let read = List::read(answer.as_bytes(), &owner.public());
            assert_eq!(read, Err(Why::NotOurs), "{text}");
        }
    }

    #[test]
    fn a_package_is_for_this_system_and_only_forward() {
        let own = list();
        let later = |v: &str| v > "0.1.9";
        assert_eq!(own.package("windows-x64", later).unwrap().size, 3);
        assert_eq!(own.package("linux-x64", later), Err(Why::NoPackage));
        let same = |v: &str| v > "0.2.0";
        assert_eq!(own.package("windows-x64", same), Err(Why::NotNewer));
        let with = |change: fn(&mut Package)| {
            let mut own = list();
            change(&mut own.packages[0]);
            own.package("windows-x64", later).map(|_| ())
        };
        assert_eq!(with(|_| ()), Ok(()));
        let far = with(|p| p.url = "https://example.org/a.zip".into());
        assert_eq!(far, Err(Why::Address));
        assert_eq!(with(|p| p.size = MOST_PACKAGE + 1), Err(Why::Damaged));
        assert_eq!(with(|p| p.size = 0), Err(Why::Damaged));
    }

    #[test]
    fn a_package_is_known_by_size_and_hash() {
        let own = list();
        let p = &own.packages[0];
        assert!(p.is(b"abc") && !p.is(b"abd") && !p.is(b"abcd") && !p.is(b""));
    }
}

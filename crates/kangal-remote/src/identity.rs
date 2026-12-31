// SPDX-License-Identifier: AGPL-3.0-or-later
//! The key pair of this program (Ed25519), made once and kept in a file only
//! its user can read. The key never leaves the computer; its public half is
//! what friends know it by.

use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::sync::Arc;

use rustls::crypto::ring::sign::any_eddsa_type;
use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer};
use rustls::sign::CertifiedKey;

use crate::{hash, Hash, RemoteError};

const FILE: &str = "computer-key.pk8";

#[derive(Clone)]
pub struct Identity {
    pub(crate) key: Arc<CertifiedKey>,
    /// Of the public key.
    pub(crate) hash: Hash,
}

impl std::fmt::Debug for Identity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Identity({})", crate::friends::in_hex(&self.hash[..8]))
    }
}

fn files(e: impl ToString) -> RemoteError {
    RemoteError::Files(e.to_string())
}

/// Writes a file only this user may read; one that is there stays.
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    // On Windows the folder of the user is closed to others already.
    let mut file = options.open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

impl Identity {
    /// A new one that is kept nowhere.
    pub fn new() -> Result<Identity, RemoteError> {
        Identity::read(&Identity::made()?)
    }

    fn made() -> Result<Vec<u8>, RemoteError> {
        let chance = ring::rand::SystemRandom::new();
        let key = ring::signature::Ed25519KeyPair::generate_pkcs8(&chance);
        let key = key.map_err(|_| files("no key could be made"))?;
        Ok(key.as_ref().to_vec())
    }

    fn read(key: &[u8]) -> Result<Identity, RemoteError> {
        let key = any_eddsa_type(&PrivatePkcs8KeyDer::from(key)).map_err(files)?;
        let public = key.public_key().ok_or_else(|| files("a key of no use"))?;
        let public = public.as_ref().to_vec();
        Ok(Identity {
            hash: hash(&public),
            // With bare keys the public key stands where a certificate would.
            key: Arc::new(CertifiedKey::new(vec![CertificateDer::from(public)], key)),
        })
    }

    /// The one kept in `folder`; the first time it is made.
    pub fn kept(folder: &Path) -> Result<Identity, RemoteError> {
        let path = folder.join(FILE);
        if !path.exists() {
            fs::create_dir_all(folder).map_err(files)?;
            match write_private(&path, &Identity::made()?) {
                // Another window was faster.
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                other => other.map_err(files)?,
            }
        }
        Identity::read(&fs::read(&path).map_err(files)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stays_the_same_in_its_folder() {
        let name = format!("kangal-remote-key-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        let first = Identity::kept(&folder).unwrap();
        assert_eq!(Identity::kept(&folder).unwrap().hash, first.hash);
        assert_ne!(Identity::new().unwrap().hash, first.hash);
        fs::write(folder.join(FILE), b"no key").unwrap();
        assert!(Identity::kept(&folder).is_err(), "never a new one unasked");
        fs::remove_file(folder.join(FILE)).unwrap();
        fs::remove_dir(&folder).unwrap();
    }
}

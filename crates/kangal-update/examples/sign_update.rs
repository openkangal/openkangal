// SPDX-License-Identifier: AGPL-3.0-or-later
//! Makes the owner's key and signs the list of a release
//! (docs/DEVELOPING.md, "The key of the updates"):
//!
//! ```text
//! sign_update new-key <file>
//! sign_update public <file>
//! sign_update sign <file> <version> <answer.json> <package.zip>...
//! ```
//!
//! It is built before the key is at hand and run by itself, not through cargo.

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = match args[..] {
        ["new-key", file] => owner::new_key(file),
        ["public", file] => owner::public(file),
        ["sign", file, version, to, ref packages @ ..] if !packages.is_empty() => {
            owner::sign(file, version, to, packages)
        }
        _ => Err(
            "new-key <file> | public <file> | sign <file> <version> <answer.json> <package.zip>..."
                .into(),
        ),
    };
    match done {
        Ok(said) => {
            println!("{said}");
            std::process::ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("{why}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod owner {
    use kangal_update::list::{List, Package};
    use kangal_update::make::Signer;
    use kangal_update::{address, key, package};
    use std::io::Write;
    use std::path::Path;

    type Said = Result<String, String>;

    pub fn new_key(file: &str) -> Said {
        let own = Signer::new().ok_or("no key could be made")?;
        let mut options = std::fs::OpenOptions::new();
        // Never over another key: programs out there may know only that one.
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut out = options.open(file).map_err(|e| format!("{file}: {e}"))?;
        let written = out.write_all(own.private()).and_then(|()| out.sync_all());
        written.map_err(|e| format!("{file}: {e}"))?;
        let public = key::text(&own.public());
        Ok(format!(
            "The private key is in {file}. Keep it to yourself, with a copy in another place.\n\
             This is the public key, for PUBLIC in crates/kangal-update/src/key.rs:\n{public}"
        ))
    }

    fn signer(file: &str) -> Result<Signer, String> {
        let document = std::fs::read(file).map_err(|e| format!("{file}: {e}"))?;
        Signer::read(&document).ok_or(format!("{file} holds no private key"))
    }

    pub fn public(file: &str) -> Said {
        Ok(key::text(&signer(file)?.public()))
    }

    /// `openkangal-v0.1.2-windows-x64.zip` of version 0.1.2: `windows-x64`.
    fn system_in<'a>(name: &'a str, version: &str) -> Option<&'a str> {
        let start = format!("{}-v{version}-", kangal_name::WORD);
        let system = name.strip_prefix(&start)?.strip_suffix(".zip")?;
        let known = ["windows-x64", "windows-arm64", "linux-x64", "linux-arm64"];
        known.contains(&system).then_some(system)
    }

    fn package_of(file: &str, version: &str) -> Result<Package, String> {
        let name = Path::new(file).file_name().and_then(|n| n.to_str());
        let name = name.ok_or(format!("{file} has no name"))?;
        let system = system_in(name, version).ok_or(format!(
            "{name} is not called openkangal-v{version}-<system>.zip"
        ))?;
        let bytes = std::fs::read(file).map_err(|e| format!("{file}: {e}"))?;
        let size = bytes.len() as u64;
        let sha256 = Package::sum(&bytes);
        // What a program would refuse is not signed.
        let opened = package::open(bytes, package::ending(system));
        opened.map_err(|why| format!("{name}: {}", why.more().unwrap_or(why.key())))?;
        Ok(Package {
            system: system.into(),
            url: format!("{}v{version}/{name}", address::releases()),
            size,
            sha256,
        })
    }

    pub fn sign(file: &str, version: &str, to: &str, packages: &[&str]) -> Said {
        let own = signer(file)?;
        if key::of_the_project() != Some(own.public()) {
            return Err("this key is not the one in crates/kangal-update/src/key.rs: no program would take the list".into());
        }
        let packages = packages.iter().map(|p| package_of(p, version));
        let list = List {
            version: version.into(),
            packages: packages.collect::<Result<_, _>>()?,
        };
        for p in &list.packages {
            let taken = list.package(&p.system, |_| true);
            taken.map_err(|why| format!("{}: {}", p.url, why.key()))?;
        }
        let answer = own.answer(&list);
        if List::read(answer.as_bytes(), &own.public()).as_ref() != Ok(&list) {
            return Err("the list cannot be read back".into());
        }
        std::fs::write(to, &answer).map_err(|e| format!("{to}: {e}"))?;
        let urls: Vec<&str> = list.packages.iter().map(|p| p.url.as_str()).collect();
        Ok(format!(
            "{to} is what the site gives at /{}. The packages have to be at:\n{}",
            kangal_update::list::PATH,
            urls.join("\n")
        ))
    }
}

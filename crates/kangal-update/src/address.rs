// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a package may come from. The list is signed, and still its addresses are
//! held to the site and the project's own releases: a slip in it leads nowhere
//! else.

use kangal_name::{REPOSITORY, SITE};

/// Where the project's releases send a request on to, whole names only.
const ON_THE_WAY: [&str; 2] = [
    "release-assets.githubusercontent.com",
    "objects.githubusercontent.com",
];
const LONGEST: usize = 4096;

/// The releases of the project, up to the tag.
pub fn releases() -> String {
    format!("{REPOSITORY}/releases/download/")
}

/// May the list name `url`: a file of the site or of a release, encrypted?
pub fn may_name(url: &str) -> bool {
    let below = |base: &str| url.strip_prefix(base).is_some_and(|rest| !rest.is_empty());
    // No sign that is written otherwise, and no way up: what stands there is
    // where it leads.
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"/:.-_".contains(&b);
    url.len() <= LONGEST
        && url.bytes().all(plain)
        && !url.contains("..")
        && (below(&releases()) || below(&format!("{SITE}/")))
}

/// May a request be sent on to `url`?
pub fn may_follow(url: &str) -> bool {
    let plain = |b: u8| b.is_ascii_graphic() && b != b'\\';
    let host = url.strip_prefix("https://").map(|rest| {
        let host = rest.split(['/', '?', '#']).next();
        host.unwrap_or_default()
    });
    let known = host.is_some_and(|h| ON_THE_WAY.contains(&h));
    url.len() <= LONGEST && url.bytes().all(plain) && (known || may_name(url))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_package_comes_from_the_site_or_a_release() {
        let release = format!("{}v0.1.2/openkangal-v0.1.2-windows-x64.zip", releases());
        assert!(may_name(&release) && may_follow(&release));
        assert!(may_name(&format!("{SITE}/files/openkangal.zip")));
        for bad in [
            String::new(),
            format!("{SITE}/"),
            format!("{SITE}.example.org/x.zip"),
            format!("{SITE}@example.org/x.zip"),
            release.replace("https", "http"),
            format!("{}../../../other/x.zip", releases()),
            format!("{}%2e%2e/x.zip", releases()),
            format!("{REPOSITORY}/raw/main/x.zip"),
            format!("{release}?to=https://example.org"),
            "https://example.org/x.zip".into(),
        ] {
            assert!(!may_name(&bad), "{bad}");
        }
    }

    #[test]
    fn a_request_is_sent_on_to_the_named_hosts_only() {
        let on = "https://release-assets.githubusercontent.com/x/y?sp=r&sig=a%2Fb";
        assert!(may_follow(on) && !may_name(on));
        for bad in [
            "http://release-assets.githubusercontent.com/x",
            "https://release-assets.githubusercontent.com.example.org/x",
            "https://release-assets.githubusercontent.com:8443/x",
            "https://a@release-assets.githubusercontent.com/x",
            "https://example.org/release-assets.githubusercontent.com",
            "/x/y",
            "https://objects.githubusercontent.com/a b",
        ] {
            assert!(!may_follow(bad), "{bad}");
        }
    }
}

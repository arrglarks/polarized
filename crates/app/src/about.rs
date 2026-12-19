//! What the About dialog shows (#367): the version and commit of this build,
//! and the license and notices, compiled in from the repo's own files.

use serde::Serialize;
use specta::Type;

/// The repo's web page.
pub const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
/// The repo's issue tracker.
pub const ISSUES: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/issues");

/// What the About dialog shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct About {
    /// The version, with the short commit if the build knows it.
    pub version: String,
    /// Polarized's own license: the repo's `LICENSE`.
    pub license: &'static str,
    /// CCP's copyright and trademark notice, as one line.
    pub ccp_notice: String,
    /// The repo's `THIRD_PARTY_NOTICES`.
    pub third_party_notices: &'static str,
    /// The repo's address, for the link to show. Rust opens its own copy.
    pub repository: &'static str,
    /// The issue tracker's address, likewise.
    pub issues: &'static str,
}

impl About {
    pub fn of_this_build() -> Self {
        Self {
            // build.rs sets the commit, if it finds one.
            version: version_text(env!("CARGO_PKG_VERSION"), option_env!("POLARIZED_COMMIT")),
            license: include_str!("../../../LICENSE"),
            ccp_notice: ccp_notice(polarized_sde::NOTICES),
            third_party_notices: polarized_sde::NOTICES,
            repository: REPOSITORY,
            issues: ISSUES,
        }
    }
}

fn version_text(version: &str, commit: Option<&str>) -> String {
    match commit {
        Some(commit) => format!("{version} ({commit})"),
        None => version.to_owned(),
    }
}

/// CCP's notice in `notices`, its lines joined. Each of CCP's entries repeats
/// the same one.
fn ccp_notice(notices: &str) -> String {
    notices
        .split("\n\n")
        .find(|paragraph| paragraph.starts_with('©') && paragraph.contains("CCP hf."))
        .expect("THIRD_PARTY_NOTICES has CCP's notice")
        .lines()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_names_the_commit_it_was_built_from() {
        assert_eq!(version_text("0.7.0", Some("50b8f86")), "0.7.0 (50b8f86)");
    }

    #[test]
    fn a_build_without_git_shows_the_version_alone() {
        assert_eq!(version_text("0.7.0", None), "0.7.0");
    }

    #[test]
    fn ccps_notice_is_the_one_in_the_third_party_notices() {
        assert_eq!(
            About::of_this_build().ccp_notice,
            "© 2014 CCP hf. All rights reserved. \"EVE\", \"EVE Online\", \"CCP\", and all \
             related logos and images are trademarks or registered trademarks of CCP hf."
        );
    }
}

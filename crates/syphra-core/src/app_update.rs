//! Newer versions of Syphra itself: the latest release published on GitHub.
//!
//! Only GitHub's answer about the latest release is read here. Drafts and
//! pre-releases never count, since GitHub's "latest release" skips them.
//! Installing a new version is the desktop app's part (its `update` module), and
//! happens only when the user chooses Update. Copies that can't install it
//! themselves, such as builds from source, send the user to the release page.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{
    deps::parse_semver,
    error::{ErrorCode, SyphraError},
    updater::network_error,
};

/// The page of the newest release, with its notes and installers.
pub const RELEASES_PAGE: &str = "https://github.com/Meow-011/Syphra/releases/latest";
const LATEST_RELEASE_API: &str = "https://api.github.com/repos/Meow-011/Syphra/releases/latest";

/// A version of Syphra newer than the one running.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct AppUpdate {
    /// The new version, such as `1.0.1`.
    pub version: String,
    /// When it was published, as `YYYY-MM-DD`.
    pub published: Option<String>,
    /// Whether this copy can download and install it itself. Set by the desktop
    /// app, which knows how it was installed; `false` here.
    pub installable: bool,
}

#[derive(Debug, Deserialize)]
struct LatestRelease {
    tag_name: String,
    published_at: Option<String>,
}

/// Compare the running version with GitHub's latest release. `Ok(None)` when the
/// release is the same version or older, or when nothing is published yet.
pub async fn check(
    client: &reqwest::Client,
    current: &str,
) -> Result<Option<AppUpdate>, SyphraError> {
    let response = client
        .get(LATEST_RELEASE_API)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .await
        .map_err(|e| network_error("cannot reach GitHub", e))?;
    let status = response.status();
    match status.as_u16() {
        // No release published yet, or the repository isn't public.
        404 => return Ok(None),
        403 | 429 => {
            return Err(SyphraError::new(
                ErrorCode::Network,
                "GitHub's hourly request limit was reached; try again later",
            ));
        }
        _ if !status.is_success() => {
            return Err(SyphraError::new(
                ErrorCode::Network,
                format!("GitHub answered {status} for Syphra's latest release"),
            ));
        }
        _ => {}
    }
    let body = response
        .bytes()
        .await
        .map_err(|e| network_error("reading GitHub's answer failed", e))?;
    let release: LatestRelease = serde_json::from_slice(&body).map_err(|e| {
        SyphraError::new(
            ErrorCode::Unknown,
            format!("unexpected answer from GitHub: {e}"),
        )
    })?;
    Ok(newer(current, &release))
}

/// The release as an update, if its tag is a version above `current`.
fn newer(current: &str, release: &LatestRelease) -> Option<AppUpdate> {
    let latest = parse_semver(&release.tag_name)?;
    let running = parse_semver(current)?;
    (latest > running).then(|| AppUpdate {
        version: format!("{}.{}.{}", latest.0, latest.1, latest.2),
        published: release
            .published_at
            .as_deref()
            .and_then(|d| d.get(..10))
            .map(str::to_owned),
        installable: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(json: &str) -> LatestRelease {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn a_higher_tag_is_an_update() {
        // GitHub's answer has many more fields; only these two are read.
        let r = release(
            r#"{"tag_name":"v1.0.1","name":"Syphra 1.0.1","draft":false,"prerelease":false,
                "published_at":"2027-01-05T09:30:00Z","assets":[]}"#,
        );
        assert_eq!(
            newer("1.0.0", &r),
            Some(AppUpdate {
                version: "1.0.1".into(),
                published: Some("2027-01-05".into()),
                installable: false,
            })
        );
        assert_eq!(newer("0.9.0", &r).unwrap().version, "1.0.1");
        // A tag without the "v" works too.
        let plain = release(r#"{"tag_name":"2.0.0","published_at":null}"#);
        assert_eq!(newer("1.9.9", &plain).unwrap().published, None);
    }

    #[test]
    fn the_same_or_an_older_tag_is_not() {
        let r = release(r#"{"tag_name":"v1.0.0","published_at":"2027-01-01T00:00:00Z"}"#);
        assert_eq!(newer("1.0.0", &r), None);
        assert_eq!(newer("1.0.1", &r), None);
        assert_eq!(newer("1.1.0", &r), None);
    }

    #[test]
    fn tags_that_are_not_versions_are_ignored() {
        for tag in ["nightly", "v1.0", "release-2027", ""] {
            let r = LatestRelease {
                tag_name: tag.into(),
                published_at: None,
            };
            assert_eq!(newer("0.1.0", &r), None, "{tag}");
        }
    }
}

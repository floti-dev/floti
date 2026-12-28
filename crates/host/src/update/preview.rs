//! `floti update --preview`: which preview it goes to.
//!
//! The newest is the highest version among the project's published
//! pre-releases on GitHub that hold this computer's floti, and its desktop
//! app where there is one for this kind of computer: a preview built for
//! other computers alone is passed over. The list ([`RELEASE_LIST_URL`]) is
//! read without signing in, [`PER_PAGE`] releases at a time and
//! [`MAX_PAGES`] pages at most. It only picks a version: the files, their
//! names and their SHA-256s come from the release's own signed lists. An
//! entry that cannot be read is skipped.

use std::path::Path;

use serde::Deserialize;
use url::Url;

use super::UpdateError;
use super::network::{FetchError, Network, get_whole};
use super::release_file::fetch_refusal;
use super::versions::Version;
use crate::add;

/// The project's releases, as GitHub lists them.
pub const RELEASE_LIST_URL: &str = "https://api.github.com/repos/floti-dev/floti/releases";

/// How many releases one page holds.
pub const PER_PAGE: usize = 30;

/// The most pages read.
const MAX_PAGES: usize = 10;

/// The largest page read.
const PAGE_LIMIT: u64 = 8 * 1024 * 1024;

/// What the list is called in an error.
const LIST_NAME: &str = "the list of previews";

/// Which preview `--preview` asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Preview {
    /// The newest with this computer's files.
    Newest,
    /// This one.
    Named(Version),
}

#[derive(Deserialize)]
struct Listed {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
}

/// Where the releases are listed: [`RELEASE_LIST_URL`], or, in a build with
/// the testkit only, the address the marker in the data folder `data` names
/// (`releaseList`).
pub fn release_list_url(data: &Path) -> Url {
    #[cfg(any(test, feature = "testkit"))]
    if let Some(url) =
        super::signature::test_marker(data, "releaseList").and_then(|text| Url::parse(&text).ok())
    {
        return url;
    }
    let _ = data;
    Url::parse(RELEASE_LIST_URL).expect("the release list's address is a URL")
}

/// The address of `list`'s page `page`, the first being 1.
pub fn page_url(list: &Url, page: usize) -> Url {
    let mut url = list.clone();
    url.query_pairs_mut()
        .append_pair("per_page", &PER_PAGE.to_string())
        .append_pair("page", &page.to_string());
    url
}

/// floti's file for `target` in a release of `version`, as the release
/// workflow names it.
pub fn floti_file(version: &Version, target: &str) -> String {
    let extension = if target.starts_with("windows-") {
        ".exe"
    } else {
        ""
    };
    format!("floti-{version}-{target}{extension}")
}

/// The signed SHA-256 list of a release's floti files.
pub fn floti_sums_name(version: &Version) -> String {
    format!("floti-{version}-SHA256SUMS")
}

/// The newest preview with `target`'s files, or `None` when there is none.
pub fn newest(
    network: &dyn Network,
    list: &Url,
    target: &str,
) -> Result<Option<Version>, UpdateError> {
    let mut newest = None;
    for page in 1..=MAX_PAGES {
        let url = page_url(list, page);
        let bytes = get_whole(network, &url, PAGE_LIMIT).map_err(|err| match err {
            FetchError::Status(403 | 429) => UpdateError::RateLimited,
            other => fetch_refusal(LIST_NAME, &url, other),
        })?;
        let entries: Vec<serde_json::Value> = serde_json::from_slice(&bytes)
            .map_err(|err| UpdateError::Manifest(format!("{LIST_NAME} cannot be read: {err}.")))?;
        let last = entries.len() < PER_PAGE;
        newest = entries
            .into_iter()
            .filter_map(|entry| preview_for(entry, target))
            .chain(newest)
            .max();
        if last {
            break;
        }
    }
    Ok(newest)
}

/// The version of the release `entry` when it is a published preview with
/// `target`'s files.
fn preview_for(entry: serde_json::Value, target: &str) -> Option<Version> {
    let listed: Listed = serde_json::from_value(entry).ok()?;
    if listed.draft || !listed.prerelease {
        return None;
    }
    let version =
        Version::parse(listed.tag_name.strip_prefix('v')?).filter(Version::is_pre_release)?;
    let has = |file: String| listed.assets.iter().any(|asset| asset.name == file);
    (has(floti_file(&version, target)) && add::desktop_file(&version, target).is_none_or(has))
        .then_some(version)
}

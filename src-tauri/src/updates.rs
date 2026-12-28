//! Looks for a newer release on GitHub. It only tells about it: the user downloads and installs it.

use serde::{Deserialize, Serialize};
use tauri::async_runtime::spawn_blocking;

use crate::web::{self, Failure};

const LATEST: &str = "https://api.github.com/repos/TheAlphaOnes/kraken/releases/latest";
/// Every address of a release begins like this.
const RELEASES: &str = "https://github.com/TheAlphaOnes/kraken/releases/";
const LARGEST: usize = 1024 * 1024;

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    browser_download_url: String,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Update {
    version: String,
    /// Markdown.
    notes: String,
    page: String,
    /// The installer for this computer. Without one, the page has them all.
    installer: Option<Installer>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Installer {
    address: String,
    /// In bytes.
    size: u64,
}

/// None when this is the newest version.
#[tauri::command]
pub async fn update_find() -> Result<Option<Update>, String> {
    spawn_blocking(|| {
        let mut request = web::curl(LARGEST);
        request.args(["--header", "Accept: application/vnd.github+json", LATEST]);
        let answer = web::load(&mut request).map_err(|failure| explain(&failure))?;
        newer(&answer, env!("CARGO_PKG_VERSION"), ending())
    })
    .await
    .map_err(|error| error.to_string())?
}

fn explain(failure: &Failure) -> String {
    match failure {
        Failure::Status(403 | 429) => "GitHub gets too many requests from your network. Try again in an hour.".into(),
        Failure::Status(status) => format!("GitHub answered with the error {status}. Try again later."),
        Failure::TooLarge => "The answer of GitHub is too large.".into(),
        Failure::Unreachable(why) => format!("GitHub cannot be reached. Check your connection. {why}"),
    }
}

/// How the name of the installer for this computer ends. Linux has several, and the user knows which one fits.
fn ending() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => Some("_aarch64.dmg"),
        ("windows", "x86_64") => Some("_x64-setup.exe"),
        _ => None,
    }
}

fn newer(answer: &[u8], current: &str, ending: Option<&str>) -> Result<Option<Update>, String> {
    let release: Release =
        serde_json::from_slice(answer).map_err(|error| format!("The answer of GitHub cannot be read: {error}"))?;
    let version = release.tag_name.trim_start_matches('v');
    let latest = numbers(version).ok_or_else(|| format!("The newest release has no version: {}", release.tag_name))?;
    if numbers(current).is_some_and(|current| latest <= current) {
        return Ok(None);
    }
    if !release.html_url.starts_with(RELEASES) {
        return Err("The address of the newest release is not on its page.".into());
    }
    let fits = |asset: &Asset| {
        ending.is_some_and(|ending| asset.name.ends_with(ending)) && asset.browser_download_url.starts_with(RELEASES)
    };
    let installer = release.assets.into_iter().find(fits);
    Ok(Some(Update {
        version: version.to_owned(),
        notes: release.body.unwrap_or_default(),
        page: release.html_url,
        installer: installer.map(|asset| Installer { address: asset.browser_download_url, size: asset.size }),
    }))
}

/// `0.2.10` is newer than `0.2.9`, so text cannot be compared.
fn numbers(version: &str) -> Option<[u32; 3]> {
    let parts: Vec<u32> = version.split('.').map(|part| part.parse().ok()).collect::<Option<_>>()?;
    parts.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(tag: &str, address: &str) -> Vec<u8> {
        serde_json::json!({
            "tag_name": tag,
            "html_url": format!("{RELEASES}tag/{tag}"),
            "body": "New",
            "assets": [{ "name": "KrakenCode_0.2.10_aarch64.dmg", "size": 7, "browser_download_url": address }],
        })
        .to_string()
        .into_bytes()
    }

    #[test]
    fn finds_only_a_newer_version() {
        let address = format!("{RELEASES}download/v0.2.10/KrakenCode_0.2.10_aarch64.dmg");
        let answer = answer("v0.2.10", &address);
        let update = newer(&answer, "0.2.9", Some("_aarch64.dmg")).unwrap().unwrap();
        assert_eq!((update.version.as_str(), update.installer), ("0.2.10", Some(Installer { address, size: 7 })));
        assert_eq!(newer(&answer, "0.2.10", None), Ok(None));
        assert_eq!(newer(&answer, "0.3.0", None), Ok(None));
        assert_eq!(newer(&answer, "0.2.9", None).unwrap().unwrap().installer, None);
    }

    #[test]
    fn opens_nothing_from_elsewhere() {
        let elsewhere = answer("v0.2.10", "https://example.com/KrakenCode_0.2.10_aarch64.dmg");
        assert_eq!(newer(&elsewhere, "0.2.9", Some("_aarch64.dmg")).unwrap().unwrap().installer, None);
        assert!(newer(b"<html>", "0.2.9", None).is_err());
        assert!(newer(&answer("nightly", ""), "0.2.9", None).is_err());
    }

    #[test]
    #[ignore = "asks GitHub"]
    fn asks_github() {
        let update = tauri::async_runtime::block_on(update_find()).unwrap();
        println!("{update:?}");
        let answer = web::load(web::curl(LARGEST).arg(LATEST)).unwrap();
        let update = newer(&answer, "0.0.1", Some("_aarch64.dmg")).unwrap().unwrap();
        assert!(update.installer.is_some() && !update.notes.is_empty());
    }
}

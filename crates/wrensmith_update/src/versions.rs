// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reads the signed file about versions.
//!
//! The library has a reader too. That one does not say which system a package needs, and takes a file
//! without an end or with one that is far away.

use std::env::consts::{ARCH, OS};
use std::time::{Duration, SystemTime};

use gpui_updater_core::manifest::{Manifest, ManifestAsset};
use gpui_updater_core::verify::verify_minisign_bytes;
use gpui_updater_core::{Asset, Release};
use semver::Version;
use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig};

use crate::place::PACKAGE;
use crate::{Problem, Source};

/// So many days the file about versions counts after it was signed. The workflow that signs it reads
/// this number.
pub const VALID_DAYS: u64 = 30;

/// A computer whose clock is behind still gets an answer.
const SLACK: Duration = Duration::from_hours(48);

/// More than the text of all releases needs.
const MOST: u64 = 4 * 1024 * 1024;

/// More than a signature needs.
const MOST_OF_A_SIGNATURE: u64 = 16 * 1024;

const CONNECT: Duration = Duration::from_secs(15);

/// The time for one of the two files.
const LIMIT: Duration = Duration::from_mins(1);

/// The newest version, and the oldest system that it needs.
#[derive(Debug)]
pub(crate) struct Newest {
    pub(crate) release: Release,
    pub(crate) oldest: Option<String>,
}

/// Fetches the file and reads nothing in it before its signature is right.
pub(crate) fn newest(source: &Source, now: SystemTime) -> Result<Newest, Problem> {
    let agent = agent(source.is_here());
    let file = get(&agent, &source.address, MOST)?;
    let signature = get(
        &agent,
        &format!("{}.minisig", source.address),
        MOST_OF_A_SIGNATURE,
    )?;
    let keys: Vec<&str> = source.versions.all().map(String::as_str).collect();
    let signature = String::from_utf8_lossy(&signature);
    verify_minisign_bytes(&file, &keys, &signature)?;
    read(&file, source, now)
}

fn read(file: &[u8], source: &Source, now: SystemTime) -> Result<Newest, Problem> {
    let file: Manifest = serde_json::from_slice(file).map_err(nothing)?;
    if file.schema_version.is_some_and(|version| version != 1) {
        return Err(nothing("the file has a form that this app does not know"));
    }
    if file.app_id.as_ref() != Some(&source.app) || file.channel.as_ref() != Some(&source.line) {
        return Err(Problem::NotTrusted(
            "the file is for another app or another line of releases".into(),
        ));
    }
    check_date(file.expires.as_deref(), now)?;
    let version: Version = file.version.parse().map_err(nothing)?;
    let asset = file
        .assets
        .into_iter()
        .find(is_for_this_computer)
        .ok_or_else(|| nothing(format!("there is no package for {OS} on {ARCH}")))?;
    let mut release = Release::new(
        version,
        Asset::new(asset.name, asset.url, asset.size.unwrap_or(0)),
    );
    release.signature = asset.signature;
    release.sha256 = asset.sha256.map(|hash| hash.to_ascii_lowercase());
    release.notes = file.notes;
    release.published_at = file.published_at.as_deref().and_then(moment);
    release.release_url = file.release_url.filter(|page| page.starts_with("https://"));
    Ok(Newest {
        release,
        oldest: asset.minimum_os_version,
    })
}

fn is_for_this_computer(asset: &ManifestAsset) -> bool {
    let is = |found: &Option<String>, wanted: &str| found.as_deref() == Some(wanted);
    is(&asset.os, OS) && is(&asset.arch, ARCH) && is(&asset.format, PACKAGE)
}

fn check_date(end: Option<&str>, now: SystemTime) -> Result<(), Problem> {
    let wrong = |what: String| Err(Problem::WrongDate(what.into()));
    let Some(end) = end.and_then(moment) else {
        return wrong("the file does not say until when it counts".into());
    };
    let most = Duration::from_hours(24 * VALID_DAYS) + SLACK;
    match end.duration_since(now) {
        Ok(left) if left > most => wrong(format!("the file ends in {} seconds", left.as_secs())),
        Ok(left) if !left.is_zero() => Ok(()),
        _ => wrong("the file has ended".into()),
    }
}

fn moment(text: &str) -> Option<SystemTime> {
    SystemTime::try_from(text.parse::<jiff::Timestamp>().ok()?).ok()
}

fn nothing(error: impl Into<crate::Cause>) -> Problem {
    Problem::NothingFits(error.into())
}

/// Speaks HTTPS only. Without it, only a server on this computer answers, as in a test.
fn agent(is_here: bool) -> Agent {
    let tls = TlsConfig::builder()
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    let config = Agent::config_builder()
        .user_agent("Wrensmith")
        .tls_config(tls)
        .https_only(!is_here)
        .max_redirects(if is_here { 0 } else { 5 })
        .timeout_resolve(Some(CONNECT))
        .timeout_connect(Some(CONNECT))
        .timeout_global(Some(LIMIT));
    config.build().into()
}

fn get(agent: &Agent, address: &str, most: u64) -> Result<Vec<u8>, Problem> {
    let no_answer = |error: ureq::Error| Problem::NoAnswer(error.into());
    let mut answer = agent.get(address).call().map_err(no_answer)?;
    answer
        .body_mut()
        .with_config()
        .limit(most)
        .read_to_vec()
        .map_err(no_answer)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::Keys;

    fn source() -> Source {
        let keys = Keys {
            key: String::new(),
            other: None,
        };
        Source {
            address: "https://127.0.0.1".into(),
            versions: keys.clone(),
            packages: keys,
            app: "app".into(),
            line: "0.x".into(),
        }
    }

    fn now() -> SystemTime {
        moment("2027-03-01T00:00:00Z").expect("a moment")
    }

    fn file(change: &serde_json::Value) -> serde_json::Value {
        let mut file = json!({
            "schema_version": 1, "app_id": "app", "channel": "0.x", "version": "0.2.0",
            "expires": "2027-03-31T00:00:00Z",
            "assets": [
                {"name": "a", "url": "https://a", "os": "other", "arch": ARCH, "format": PACKAGE},
                {"name": "b", "url": "https://b", "os": OS, "arch": "other", "format": PACKAGE},
                {"name": "c", "url": "https://c", "os": OS, "arch": ARCH, "format": "zip"},
                {"name": "d", "url": "https://d", "os": OS, "arch": ARCH, "format": PACKAGE,
                 "minimum_os_version": "15.0"},
            ],
        });
        for (name, value) in change.as_object().into_iter().flatten() {
            file[name] = value.clone();
        }
        file
    }

    fn answer(change: &serde_json::Value) -> Result<Newest, Problem> {
        read(file(change).to_string().as_bytes(), &source(), now())
    }

    #[test]
    fn it_takes_the_package_for_this_computer() {
        let newest = answer(&json!({})).expect("a package");
        assert_eq!(newest.release.asset.name, "d");
        assert_eq!(newest.oldest.as_deref(), Some("15.0"));
        assert_eq!(newest.release.version, Version::new(0, 2, 0));
    }

    /// `packaging/versions.sh` proves that it makes this same file.
    #[test]
    fn it_reads_the_file_that_the_website_gets() {
        let file = include_bytes!("../../../packaging/tests/versions.json");
        let source = Source::of_wrensmith(&Version::new(0, 1, 0));
        assert_eq!(source.address, "https://wrensmith.eu/updates/0.x.json");
        let newest = read(file, &source, now()).expect("the file");
        assert_eq!(newest.release.version, Version::new(0, 10, 0));
        assert!(newest.release.published_at.is_some() && newest.release.sha256.is_some());
        assert!(newest.release.signature.is_some() && newest.release.release_url.is_some());
        let fits = crate::Fits::Unknown;
        let offer = crate::Offer::new(&newest.release, &Version::new(0, 9, 0), fits);
        let changes: Vec<_> = offer
            .changes
            .iter()
            .map(|change| (change.version.to_string(), &*change.heading))
            .collect();
        assert_eq!(
            changes,
            [
                ("0.10.0".to_owned(), "1 March 2027"),
                ("0.9.1".to_owned(), "14 February 2027"),
            ]
        );
        let oldest = newest.oldest.expect("the oldest system");
        assert_ne!(
            crate::system::numbers(&oldest),
            None,
            "nobody can compare {oldest}"
        );
    }

    #[test]
    fn a_file_without_our_system_fits_nothing() {
        let assets = json!({"assets": [{"name": "a", "url": "https://a", "os": "other"}]});
        assert!(matches!(answer(&assets), Err(Problem::NothingFits(_))));
        assert!(matches!(
            answer(&json!({"assets": []})),
            Err(Problem::NothingFits(_))
        ));
        assert!(matches!(
            answer(&json!({"schema_version": 2})),
            Err(Problem::NothingFits(_))
        ));
        assert!(matches!(
            answer(&json!({"version": "new"})),
            Err(Problem::NothingFits(_))
        ));
        assert!(matches!(
            read(b"{", &source(), now()),
            Err(Problem::NothingFits(_))
        ));
    }

    #[test]
    fn another_app_and_another_line_are_refused() {
        for change in [
            json!({"app_id": "other"}),
            json!({"app_id": null}),
            json!({"channel": "1.x"}),
            json!({"channel": null}),
        ] {
            assert!(
                matches!(answer(&change), Err(Problem::NotTrusted(_))),
                "{change}"
            );
        }
    }

    #[test]
    fn only_an_end_within_the_time_that_we_allow_counts() {
        for end in [
            json!(null),
            json!("soon"),
            json!("2027-02-28T23:59:59Z"),
            json!("2027-03-01T00:00:00Z"),
            json!("2027-04-02T00:00:01Z"),
            json!("2099-01-01T00:00:00Z"),
        ] {
            assert!(
                matches!(
                    answer(&json!({ "expires": end })),
                    Err(Problem::WrongDate(_))
                ),
                "{end}"
            );
        }
        for end in ["2027-03-01T00:00:01Z", "2027-04-02T00:00:00Z"] {
            assert!(answer(&json!({ "expires": end })).is_ok(), "{end}");
        }
    }
}

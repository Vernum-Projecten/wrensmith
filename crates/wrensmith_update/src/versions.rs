// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reads the signed file about versions. `packaging/versions.jq` makes it.

use std::env::consts::{ARCH, OS};
use std::io;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use semver::Version;
use serde::Deserialize;

use crate::downloads::{OpenDownloads, SIGNATURE, VERSIONS};
use crate::keeper::Keeper;
use crate::place::PACKAGE;
use crate::{Problem, Source, seal, web};

/// So many days the file about versions counts after it was signed. The workflow that signs it reads
/// this number.
pub const VALID_DAYS: u64 = 30;

/// A computer whose clock is behind still gets an answer.
const SLACK: Duration = Duration::from_hours(48);

/// More than the text of all releases needs.
const MOST: u64 = 4 * 1024 * 1024;

/// More than a signature needs.
const MOST_OF_A_SIGNATURE: u64 = 16 * 1024;

/// The only form of the file that this app knows.
const FORM: u32 = 1;

/// The file as it is written.
#[derive(Deserialize)]
struct Written {
    schema_version: u32,
    app_id: Option<String>,
    channel: Option<String>,
    version: String,
    published_at: Option<String>,
    expires: Option<String>,
    release_url: Option<String>,
    notes: Option<String>,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    url: String,
    os: Option<String>,
    arch: Option<String>,
    format: Option<String>,
    size: Option<u64>,
    sha256: Option<String>,
    signature: Option<String>,
    minimum_os_version: Option<String>,
}

/// The newest version.
#[derive(Clone, Debug)]
pub(crate) struct Release {
    pub(crate) version: Version,
    /// The package for this copy of the app. A copy that came in another way than ours has none.
    pub(crate) package: Option<Package>,
    /// Why there is no package, when this copy of the app needs one. The file still says which versions there are.
    pub(crate) without: Option<Arc<Problem>>,
    /// The oldest system that the package runs on.
    pub(crate) oldest: Option<String>,
    pub(crate) notes: String,
    pub(crate) published: Option<SystemTime>,
    pub(crate) page: Option<String>,
}

/// What a download has to be.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Package {
    pub(crate) url: String,
    pub(crate) size: u64,
    pub(crate) sha256: [u8; 32],
    pub(crate) signature: String,
}

/// The file about versions with its signature, as they came.
#[derive(Clone, Debug)]
pub(crate) struct Signed {
    file: Vec<u8>,
    signature: Vec<u8>,
}

impl Signed {
    fn fetch(source: &Source) -> Result<Self, Problem> {
        let agent = web::for_small_files(source.is_here());
        let signature = format!("{}.minisig", source.address);
        Ok(Self {
            file: web::get(&agent, &source.address, MOST)?,
            signature: web::get(&agent, &signature, MOST_OF_A_SIGNATURE)?,
        })
    }

    /// Keeps both beside the package, for the next start.
    pub(crate) fn keep(&self, folder: &OpenDownloads) -> Result<(), Problem> {
        folder.write(VERSIONS, &self.file)?;
        folder.write(SIGNATURE, &self.signature)
    }

    /// Returns what an earlier start kept.
    pub(crate) fn kept(folder: &OpenDownloads) -> io::Result<Self> {
        Ok(Self {
            file: folder.read_all(VERSIONS, MOST)?,
            signature: folder.read_all(SIGNATURE, MOST_OF_A_SIGNATURE)?,
        })
    }

    /// Reads nothing in the file before its signature is right.
    pub(crate) fn newest(
        &self,
        source: &Source,
        keeper: Keeper,
        now: SystemTime,
    ) -> Result<Release, Problem> {
        let signature = String::from_utf8_lossy(&self.signature);
        seal::check_bytes(&self.file, &signature, &source.versions)?;
        read(&self.file, source, keeper, now)
    }
}

/// Asks for the newest version.
pub(crate) fn newest(
    source: &Source,
    keeper: Keeper,
    now: SystemTime,
) -> Result<(Release, Signed), Problem> {
    let signed = Signed::fetch(source)?;
    Ok((signed.newest(source, keeper, now)?, signed))
}

fn read(file: &[u8], source: &Source, keeper: Keeper, now: SystemTime) -> Result<Release, Problem> {
    let file: Written = serde_json::from_slice(file).map_err(nothing)?;
    if file.schema_version != FORM {
        return Err(nothing("the file has a form that this app does not know"));
    }
    if file.app_id.as_ref() != Some(&source.app) || file.channel.as_ref() != Some(&source.line) {
        return Err(Problem::NotTrusted(
            "the file is for another app or another line of releases".into(),
        ));
    }
    check_date(file.expires.as_deref(), now)?;
    let mut release = Release {
        version: file.version.parse().map_err(nothing)?,
        package: None,
        without: None,
        oldest: None,
        notes: file.notes.unwrap_or_default(),
        published: file.published_at.as_deref().and_then(moment),
        page: file.release_url.filter(|page| page.starts_with("https://")),
    };
    let format = match keeper {
        Keeper::App | Keeper::Unmoved => PACKAGE,
        Keeper::DebPackage => "deb",
        Keeper::Elsewhere => return Ok(release),
    };
    let asset = file.assets.into_iter().find(|asset| asset.is_for(format));
    let package = asset
        .ok_or_else(|| nothing(format!("there is no {format} for {OS} on {ARCH}")))
        .and_then(|asset| {
            release.oldest.clone_from(&asset.minimum_os_version);
            asset.package()
        });
    match package {
        Ok(package) => release.package = Some(package),
        Err(problem) => release.without = Some(Arc::new(problem)),
    }
    Ok(release)
}

impl Asset {
    fn is_for(&self, format: &str) -> bool {
        let is = |found: &Option<String>, wanted: &str| found.as_deref() == Some(wanted);
        is(&self.os, OS) && is(&self.arch, ARCH) && is(&self.format, format)
    }

    /// A package without one of these could be any file.
    fn package(self) -> Result<Package, Problem> {
        let without = |what: &str| {
            Problem::NotTrusted(
                format!("the file about versions gives a package without {what}").into(),
            )
        };
        Ok(Package {
            url: self.url,
            size: self
                .size
                .filter(|size| *size > 0)
                .ok_or_else(|| without("a size"))?,
            sha256: self
                .sha256
                .as_deref()
                .and_then(hash)
                .ok_or_else(|| without("a hash"))?,
            signature: self.signature.ok_or_else(|| without("a signature"))?,
        })
    }
}

/// Reads a hash of 64 signs.
fn hash(text: &str) -> Option<[u8; 32]> {
    let text = text.as_bytes();
    if text.len() != 64 {
        return None;
    }
    let mut hash = [0; 32];
    for (byte, signs) in hash.iter_mut().zip(text.as_chunks::<2>().0) {
        let [high, low] = signs;
        let digit = |sign: u8| char::from(sign).to_digit(16);
        *byte = u8::try_from(digit(*high)? * 16 + digit(*low)?).ok()?;
    }
    Some(hash)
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

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::Keys;

    /// `packaging/versions.sh` signs it with the real key, to show that the key fits.
    const TRIAL: &[u8] = include_bytes!("../../../packaging/tests/trial-of-a-key.txt");

    const HASH: &str = "AF00000000000000000000000000000000000000000000000000000000000009";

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
                 "size": 7, "sha256": HASH, "signature": "one", "minimum_os_version": "15.0"},
            ],
        });
        for (name, value) in change.as_object().into_iter().flatten() {
            file[name] = value.clone();
        }
        file
    }

    #[test]
    fn the_trial_of_the_key_is_no_list_of_versions() {
        for keeper in [Keeper::App, Keeper::Elsewhere] {
            let found = read(TRIAL, &source(), keeper, now());
            assert!(matches!(found, Err(Problem::NothingFits(_))), "{found:?}");
        }
    }

    fn answer(change: &serde_json::Value) -> Result<Release, Problem> {
        answer_for(Keeper::App, change)
    }

    fn answer_for(keeper: Keeper, change: &serde_json::Value) -> Result<Release, Problem> {
        read(
            file(change).to_string().as_bytes(),
            &source(),
            keeper,
            now(),
        )
    }

    /// Returns why there is no package for this computer.
    fn without(keeper: Keeper, change: &serde_json::Value) -> Option<Arc<Problem>> {
        let release = answer_for(keeper, change).expect("the file is ours");
        assert_eq!(release.version, Version::new(0, 2, 0));
        assert!(release.package.is_none(), "{change}");
        release.without
    }

    #[test]
    fn it_takes_the_package_for_this_computer() {
        let newest = answer(&json!({})).expect("a package");
        assert_eq!(newest.oldest.as_deref(), Some("15.0"));
        assert_eq!(newest.version, Version::new(0, 2, 0));
        assert!(newest.without.is_none());
        let package = newest.package.expect("a package");
        assert_eq!((&*package.url, package.size), ("https://d", 7));
        assert_eq!((package.sha256[0], package.sha256[31]), (0xaf, 0x09));
    }

    /// `packaging/versions.sh` proves that it makes this same file.
    #[test]
    fn it_reads_the_file_that_the_website_gets() {
        let file = include_bytes!("../../../packaging/tests/versions.json");
        let source = Source::of_wrensmith(&Version::new(0, 1, 0));
        assert_eq!(source.address, "https://wrensmith.eu/updates/0.x.json");
        let newest = read(file, &source, Keeper::App, now()).expect("the file");
        assert_eq!(newest.version, Version::new(0, 10, 0));
        assert!(newest.published.is_some());
        assert!(newest.package.is_some() && newest.page.is_some());
        let fits = crate::Fits::Unknown;
        let offer = crate::Offer::new(&newest, Keeper::App, &Version::new(0, 9, 0), fits);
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
    fn a_copy_that_came_in_another_way_hears_of_the_version_alone() {
        let none = json!({"assets": []});
        let newest = answer_for(Keeper::Elsewhere, &none).expect("a version");
        assert_eq!(
            (newest.version, newest.package),
            (Version::new(0, 2, 0), None)
        );
    }

    #[test]
    fn our_deb_hears_where_the_new_one_is() {
        assert!(matches!(
            without(Keeper::DebPackage, &json!({})).as_deref(),
            Some(Problem::NothingFits(_))
        ));
        for (url, told) in [("https://a", Some("https://a")), ("file:///a", None)] {
            let asset = json!({
                "url": url, "os": OS, "arch": ARCH, "format": "deb",
                "size": 7, "sha256": HASH, "signature": "one",
            });
            let keeper = Keeper::DebPackage;
            let newest = answer_for(keeper, &json!({"assets": [asset]})).expect("a .deb");
            let runs = Version::new(0, 1, 0);
            let offer = crate::Offer::new(&newest, keeper, &runs, crate::Fits::Yes);
            assert_eq!((offer.size, offer.deb.as_deref()), (Some(7), told));
            let other = crate::Offer::new(&newest, Keeper::App, &runs, crate::Fits::Yes);
            assert_eq!(other.deb, None);
        }
    }

    #[test]
    fn a_package_without_a_piece_is_refused() {
        for (piece, value) in [
            ("size", json!(null)),
            ("size", json!(0)),
            ("sha256", json!(null)),
            ("sha256", json!("af")),
            ("sha256", json!(HASH.replace('A', "G"))),
            ("signature", json!(null)),
        ] {
            let mut asset = json!({
                "url": "https://a", "os": OS, "arch": ARCH, "format": PACKAGE,
                "size": 7, "sha256": HASH, "signature": "one",
            });
            asset[piece] = value;
            assert!(
                matches!(
                    without(Keeper::App, &json!({"assets": [asset]})).as_deref(),
                    Some(Problem::NotTrusted(_))
                ),
                "{asset}"
            );
        }
    }

    #[test]
    fn a_file_without_our_system_fits_nothing() {
        let assets = json!({"assets": [{"name": "a", "url": "https://a", "os": "other"}]});
        for none in [assets, json!({"assets": []})] {
            assert!(matches!(
                without(Keeper::App, &none).as_deref(),
                Some(Problem::NothingFits(_))
            ));
        }
        assert!(matches!(
            answer(&json!({"schema_version": 2})),
            Err(Problem::NothingFits(_))
        ));
        assert!(matches!(
            answer(&json!({"version": "new"})),
            Err(Problem::NothingFits(_))
        ));
        assert!(matches!(
            read(b"{", &source(), Keeper::App, now()),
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

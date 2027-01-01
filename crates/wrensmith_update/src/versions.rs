// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Asks GitHub for our releases: <https://docs.github.com/en/rest/releases/releases#list-releases>.
//!
//! Nobody has to trust the answer. Each package has a signature beside it, and that counts.

use std::time::SystemTime;

use jiff::Timestamp;
use semver::Version;
use serde::{Deserialize, Serialize};

use crate::downloads::{OpenDownloads, READY};
use crate::keeper::Keeper;
use crate::{Change, Problem, Source, web};

/// More than the text of a hundred releases needs.
const MOST: u64 = 16 * 1024 * 1024;

/// More than a signature needs.
const MOST_OF_A_SIGNATURE: u64 = 16 * 1024;

/// A release as GitHub writes it.
#[derive(Deserialize)]
struct Written {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    published_at: Option<String>,
    html_url: String,
    body: Option<String>,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    browser_download_url: String,
}

/// A version that is newer than the one that runs.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct Release {
    pub(crate) version: Version,
    /// The package for this copy of the app. A copy that came in another way than ours has none.
    pub(crate) package: Option<Package>,
    /// What changed since the version that runs, the newest first.
    pub(crate) changes: Vec<Change>,
    pub(crate) published: Option<SystemTime>,
    pub(crate) page: String,
}

/// What a download has to be.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct Package {
    pub(crate) url: String,
    pub(crate) size: u64,
    pub(crate) signature: String,
}

impl Release {
    /// Keeps it beside the package, for the next start.
    pub(crate) fn keep(&self, folder: &OpenDownloads) -> Result<(), Problem> {
        let text = serde_json::to_vec(self).map_err(|error| Problem::Other(error.into()))?;
        folder.write(READY, text)
    }

    /// Returns the one that an earlier start kept.
    pub(crate) fn kept(folder: &OpenDownloads) -> Option<Self> {
        serde_json::from_slice(&folder.read_all(READY, MOST).ok()?).ok()
    }
}

/// Returns the newest version that is newer than `runs` and has a package for this copy of the app.
pub(crate) fn newest(
    source: &Source,
    keeper: Keeper,
    runs: &Version,
) -> Result<Option<Release>, Problem> {
    let agent = web::for_small_files(source.is_here());
    let answer = web::ask(&agent, &source.address, MOST)?;
    let all =
        serde_json::from_slice(&answer).map_err(|error| Problem::NotReadable(error.into()))?;
    let name = |version: &Version| name(keeper, version);
    let Some(mut release) = choose(all, source.has_tests, name, runs) else {
        return Ok(None);
    };
    if let Some(package) = &mut release.package {
        let address = format!("{}.minisig", package.url);
        let signature = web::get(&agent, &address, MOST_OF_A_SIGNATURE)?;
        package.signature = String::from_utf8_lossy(&signature).into_owned();
    }
    Ok(Some(release))
}

/// Returns the name of the package for this copy of the app, as `packaging/release.sh` names it.
fn name(keeper: Keeper, version: &Version) -> Option<String> {
    Some(match keeper {
        Keeper::App | Keeper::Unmoved if cfg!(target_os = "macos") => {
            format!("Wrensmith-{version}-macos-arm64.tar.gz")
        }
        Keeper::App | Keeper::Unmoved if cfg!(windows) => {
            format!("Wrensmith-{version}-windows-x86_64.msi")
        }
        Keeper::App | Keeper::Unmoved => format!("Wrensmith-{version}-linux-x86_64.AppImage"),
        Keeper::DebPackage => format!("wrensmith_{version}_amd64.deb"),
        Keeper::Elsewhere => return None,
    })
}

/// Says whether people test this version before the finished one.
#[must_use]
pub fn is_test(version: &Version) -> bool {
    !version.pre.is_empty()
}

fn choose(
    all: Vec<Written>,
    has_tests: bool,
    name: impl Fn(&Version) -> Option<String>,
    runs: &Version,
) -> Option<Release> {
    let mut newer: Vec<(Version, Written)> = all
        .into_iter()
        .filter(|release| !release.draft && (has_tests || !release.prerelease))
        .filter_map(|release| Some((release.tag_name.strip_prefix('v')?.parse().ok()?, release)))
        .filter(|(version, _)| version > runs && (has_tests || !is_test(version)))
        .collect();
    newer.sort_by(|(one, _), (other, _)| other.cmp(one));
    let (place, package) = newer
        .iter()
        .enumerate()
        .find_map(|(place, (version, release))| match name(version) {
            Some(name) => Some((place, Some(release.package(&name)?))),
            None => Some((place, None)),
        })?;
    let mut newer = newer.split_off(place);
    // A later version has the changes of the test versions before it in its own text.
    let chosen = newer.first()?.0.clone();
    newer.retain(|(version, _)| *version == chosen || !is_test(version));
    let changes = newer.iter().map(|(version, release)| Change {
        version: version.clone(),
        heading: release.day(),
        text: release
            .body
            .as_deref()
            .unwrap_or_default()
            .replace('\r', ""),
    });
    let changes = changes.collect();
    let (version, newest) = newer.into_iter().next()?;
    Some(Release {
        version,
        package,
        changes,
        published: newest
            .moment()
            .and_then(|moment| SystemTime::try_from(moment).ok()),
        page: newest.html_url,
    })
}

impl Written {
    fn moment(&self) -> Option<Timestamp> {
        self.published_at.as_deref()?.parse().ok()
    }

    /// Returns its day, such as `14 March 2027`.
    fn day(&self) -> String {
        let moment = self.moment();
        moment.map_or_else(String::new, |moment| {
            moment.strftime("%-d %B %Y").to_string()
        })
    }

    /// Returns the package with this name. One without a signature beside it does not count.
    fn package(&self, name: &str) -> Option<Package> {
        let named = |name: &str| self.assets.iter().find(|asset| asset.name == name);
        named(&format!("{name}.minisig"))?;
        let package = named(name)?;
        Some(Package {
            url: package.browser_download_url.clone(),
            size: package.size,
            signature: String::new(),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use serde_json::{Value, json};

    use super::*;

    fn release(version: &str, files: &[&str], change: &Value) -> Value {
        let assets = files.iter().map(|name| {
            json!({"name": name, "size": 7, "browser_download_url": format!("https://a/{name}"), "state": "uploaded"})
        });
        let mut release = json!({
            "tag_name": format!("v{version}"), "draft": false, "prerelease": false,
            "published_at": "2027-03-14T12:00:00Z", "html_url": "https://page",
            "body": format!("## New\r\n- In {version}"), "assets": assets.collect::<Vec<_>>(),
        });
        for (name, value) in change.as_object().into_iter().flatten() {
            release[name] = value.clone();
        }
        release
    }

    fn found(releases: &[Value]) -> Option<(String, Vec<String>)> {
        found_with(releases, false)
    }

    fn found_with(releases: &[Value], has_tests: bool) -> Option<(String, Vec<String>)> {
        let all = releases
            .iter()
            .map(|release| serde_json::from_value(release.clone()).expect("the form of GitHub"));
        let name = |_: &Version| Some("one".to_owned());
        let found = choose(all.collect(), has_tests, name, &Version::new(0, 1, 0))?;
        let changes = found.changes.iter();
        let changes = changes.map(|change| change.version.to_string()).collect();
        Some((found.version.to_string(), changes))
    }

    const WHOLE: [&str; 2] = ["one", "one.minisig"];

    #[test]
    fn the_newest_one_with_a_signed_package_counts() {
        let plain = json!({});
        let all = [
            release("0.1.0", &WHOLE, &plain),
            release("0.9.0", &WHOLE, &plain),
            release("0.10.0", &WHOLE, &plain),
            release("0.11.0", &["one"], &plain),
            release("0.12.0", &["one.minisig"], &plain),
            release("0.13.0", &[], &plain),
            release("0.14.0", &WHOLE, &json!({"draft": true})),
            release("0.15.0", &WHOLE, &json!({"prerelease": true})),
            release("0.16.0", &WHOLE, &json!({"tag_name": "nightly"})),
        ];
        let wanted = vec!["0.10.0".to_owned(), "0.9.0".to_owned()];
        assert_eq!(found(&all), Some(("0.10.0".to_owned(), wanted)));
        assert_eq!(found(&all[..1]), None);
        assert_eq!(found(&[]), None);
    }

    #[test]
    fn test_versions_count_only_for_who_wants_them() {
        let (plain, test) = (json!({}), json!({"prerelease": true}));
        let mut all = vec![
            release("0.2.0", &WHOLE, &plain),
            release("0.3.0-beta.2", &WHOLE, &test),
            release("0.3.0-beta.10", &WHOLE, &test),
            release("0.3.0-rc.1", &WHOLE, &test),
            // Somebody forgot to mark this one at GitHub.
            release("0.3.0-alpha.1", &WHOLE, &plain),
        ];
        let answer = |newest: &str, changes: &[&str]| {
            let changes = changes.iter().map(|one| (*one).to_owned()).collect();
            Some((newest.to_owned(), changes))
        };
        assert_eq!(found(&all), answer("0.2.0", &["0.2.0"]));
        assert_eq!(
            found_with(&all, true),
            answer("0.3.0-rc.1", &["0.3.0-rc.1", "0.2.0"])
        );
        assert_eq!(
            found_with(&all[..3], true),
            answer("0.3.0-beta.10", &["0.3.0-beta.10", "0.2.0"])
        );
        all.push(release("0.3.0", &WHOLE, &plain));
        for has_tests in [false, true] {
            assert_eq!(
                found_with(&all, has_tests),
                answer("0.3.0", &["0.3.0", "0.2.0"])
            );
        }
    }

    #[test]
    fn a_release_keeps_its_text_and_its_day() {
        let nothing = json!({"body": null, "published_at": null});
        let all = vec![
            serde_json::from_value(release("0.2.0", &[], &json!({}))).expect("a release"),
            serde_json::from_value(release("0.1.5", &[], &nothing)).expect("a release"),
        ];
        let found = choose(all, false, |_| None, &Version::new(0, 1, 0)).expect("a version");
        assert_eq!(found.package, None);
        assert!(found.published.is_some());
        let changes = found.changes.iter();
        let changes: Vec<_> = changes.map(|one| (&*one.heading, &*one.text)).collect();
        assert_eq!(changes, [("14 March 2027", "## New\n- In 0.2.0"), ("", "")]);
    }

    /// The packages have these names, see `packaging/release.sh`.
    #[test]
    fn each_form_of_the_app_has_its_own_package() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"));
        let script = fs::read_to_string(folder.join("../../packaging/release.sh"))
            .expect("the script")
            .replace("${version}", "$version");
        for keeper in [Keeper::App, Keeper::Unmoved, Keeper::DebPackage] {
            let name = name(keeper, &Version::new(0, 2, 0)).expect("a name");
            assert!(
                script.contains(&name.replace("0.2.0", "$version")),
                "{name}"
            );
        }
        assert_eq!(name(Keeper::Elsewhere, &Version::new(0, 2, 0)), None);
    }
}

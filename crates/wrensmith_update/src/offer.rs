// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::sync::Arc;
use std::time::SystemTime;

use semver::Version;

use crate::keeper::Keeper;
use crate::versions::Release;

/// Is a version that is newer than the one that runs.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Offer {
    /// The new version.
    pub version: Version,
    /// When it came out, if the file says so.
    pub released: Option<SystemTime>,
    /// How many bytes the download has, if the file says so.
    pub size: Option<u64>,
    /// What changed since the version that runs, the newest first.
    pub changes: Vec<Change>,
    /// A page about it for the browser.
    pub page: Option<String>,
    /// The address of the new `.deb` for the browser, when [`Keeper::DebPackage`] looks after this copy.
    pub deb: Option<String>,
    /// Whether this computer can run it.
    pub fits: Fits,
    /// A newer version that this computer cannot run, and its `fits` says why. Only a version that is ready has one.
    pub newer: Option<Arc<Self>>,
}

/// Says whether a version runs on the system of this computer.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Fits {
    /// It does.
    Yes,
    /// The system is too old. The app has no download for it.
    Needs {
        /// The oldest version of macOS, build of Windows, or version of glibc on Linux.
        oldest: String,
        /// What this computer has.
        present: String,
    },
    /// There is no download of it for this computer.
    NoDownload,
    /// The file or the computer does not say so. A person can still download it.
    Unknown,
}

impl Fits {
    /// Says whether it is of no use to download the version.
    pub(crate) const fn is_no(&self) -> bool {
        matches!(self, Self::Needs { .. } | Self::NoDownload)
    }
}

/// Is what one version changed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Change {
    /// The version.
    pub version: Version,
    /// The words behind the version in its heading, such as the date.
    pub heading: String,
    /// The text, in Markdown.
    pub text: String,
}

impl Offer {
    pub(crate) fn new(release: &Release, keeper: Keeper, runs: &Version, fits: Fits) -> Self {
        let package = release.package.as_ref();
        Self {
            version: release.version.clone(),
            released: release.published,
            size: package.map(|package| package.size),
            changes: changes(&release.notes)
                .into_iter()
                .filter(|change| change.version > *runs && change.version <= release.version)
                .collect(),
            page: release.page.clone(),
            deb: package
                .filter(|_| keeper == Keeper::DebPackage)
                .map(|package| package.url.clone())
                .filter(|url| url.starts_with("https://")),
            fits,
            newer: None,
        }
    }
}

/// Reads the text of all releases. Each one begins with a heading such as `# 0.2.0, 14 March 2027`.
fn changes(notes: &str) -> Vec<Change> {
    let mut found: Vec<Change> = Vec::new();
    let mut fence: Option<&str> = None;
    for line in notes.lines() {
        let begin = line.trim_start();
        let mark = ["```", "~~~"]
            .into_iter()
            .find(|mark| begin.starts_with(mark));
        match (fence, mark) {
            (None, Some(mark)) => fence = Some(mark),
            (Some(open), Some(mark)) if open == mark => fence = None,
            _ => {}
        }
        if fence.is_none()
            && let Some((version, heading)) = line.strip_prefix("# ").and_then(version_of)
        {
            found.push(Change {
                version,
                heading,
                text: String::new(),
            });
        } else if let Some(change) = found.last_mut() {
            change.text.push_str(line);
            change.text.push('\n');
        }
    }
    for change in &mut found {
        change.text = change.text.trim().to_owned();
    }
    found.sort_by(|one, other| other.version.cmp(&one.version));
    found
}

fn version_of(heading: &str) -> Option<(Version, String)> {
    let heading = heading.trim();
    let end = heading
        .find(|sign: char| sign.is_whitespace() || sign == ',')
        .unwrap_or(heading.len());
    let (version, rest) = heading.split_at_checked(end)?;
    let version = version.strip_prefix('v').unwrap_or(version).parse().ok()?;
    let rest = rest.trim_start_matches(|sign: char| sign.is_whitespace() || sign == ',');
    Some((version, rest.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_version_has_its_own_text() {
        let notes = "Words before.\n# 0.2.0, 14 March 2027\n\n## New\n- One\n\n# 0.3.0\nTwo\n# Not a version\nThree\n";
        let found = changes(notes);
        let short: Vec<_> = found
            .iter()
            .map(|change| (change.version.to_string(), &*change.heading, &*change.text))
            .collect();
        assert_eq!(
            short,
            [
                ("0.3.0".to_owned(), "", "Two\n# Not a version\nThree"),
                ("0.2.0".to_owned(), "14 March 2027", "## New\n- One"),
            ]
        );
    }

    #[test]
    fn a_line_in_code_is_no_heading() {
        let found = changes("# 0.2.0\n```sh\n# 0.1.0\n~~~\n```\n# 0.1.5\nEnd\n");
        let versions: Vec<_> = found
            .iter()
            .map(|change| change.version.to_string())
            .collect();
        assert_eq!(versions, ["0.2.0", "0.1.5"]);
    }

    #[test]
    fn no_text_is_no_change() {
        assert_eq!(changes(""), []);
        assert_eq!(changes("Only words\n#\n# é\n"), []);
    }
}

// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use semver::{Op, Version, VersionReq};
use toml_edit::{DocumentMut, Item};

use super::manifest::{Dependency, Source};
use crate::bevy::{PARTS, SUPPORTED};

/// Which Bevy a game uses.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BevyInUse {
    /// The whole engine or some of its crates.
    pub extent: Extent,
    /// The version, as far as the files say.
    pub version: BevyVersion,
    /// Where it comes from.
    pub source: BevySource,
    /// Whether this Wrensmith can work with it.
    pub support: Support,
}

/// How much of Bevy a game uses.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Extent {
    /// The crate `bevy`.
    Whole,
    /// Only these of its crates, such as `bevy_ecs`.
    Parts(Vec<String>),
}

/// The version of a crate, as far as the files say.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum BevyVersion {
    /// `Cargo.lock` has it, so Cargo builds exactly this one.
    Exact(Version),
    /// There is no lock file yet, or it is out of date. `Cargo.toml` asks for this.
    Wanted(VersionReq),
    /// The files do not say it.
    Unknown,
}

/// Where Bevy comes from.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BevySource {
    /// The published one.
    CratesIo,
    /// A registry of someone else.
    OtherRegistry,
    /// A Git repository.
    Git,
    /// A folder on this computer.
    Folder,
}

/// Whether this Wrensmith can work with the Bevy of a game.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Support {
    /// The published Bevy of the supported line.
    Supported,
    /// An older line.
    TooOld,
    /// A newer line, or one that is still being made.
    TooNew,
    /// A test version of the supported line, which can differ from the finished one.
    TestVersion,
    /// The number is right, and it is not the published Bevy, so it can hold anything.
    NotPublished,
    /// The game uses some crates of Bevy and not the engine as a whole.
    PartsOnly,
    /// The files do not say which version Cargo would take.
    Unknown,
}

/// A package in `Cargo.lock`.
#[derive(Clone, Debug)]
pub(super) struct Locked {
    name: String,
    version: Version,
    source: Option<BevySource>,
}

/// Reads the crates of Bevy from `Cargo.lock`.
pub(super) fn locked(lock: &DocumentMut) -> Vec<Locked> {
    let packages = lock.get("package").and_then(Item::as_array_of_tables);
    let packages = packages.into_iter().flatten();
    packages
        .filter_map(|package| {
            let text = |name| package.get(name).and_then(Item::as_str);
            let name = text("name").filter(|name| is_bevy(name))?;
            Some(Locked {
                name: name.to_owned(),
                version: text("version")?.parse().ok()?,
                source: match text("source") {
                    None => Some(BevySource::Folder),
                    Some(source) if source.starts_with("git+") => Some(BevySource::Git),
                    // NOTE: Cargo's `core/source_id.rs` writes these two for crates.io.
                    Some(
                        "registry+https://github.com/rust-lang/crates.io-index"
                        | "sparse+https://index.crates.io/",
                    ) => Some(BevySource::CratesIo),
                    Some(_) => Some(BevySource::OtherRegistry),
                },
            })
        })
        .collect()
}

fn is_bevy(name: &str) -> bool {
    name == "bevy" || PARTS.contains(&name)
}

/// Says which Bevy these dependencies bring, or nothing when there is none.
///
/// `replaced` has the entries of `[patch]`, which count when there is no lock file.
pub(super) fn in_use(
    dependencies: &[Dependency],
    replaced: &[Dependency],
    locked: &[Locked],
) -> Option<BevyInUse> {
    let whole = dependencies.iter().find(|one| one.name == "bevy");
    let one = whole.or_else(|| dependencies.iter().find(|one| is_bevy(&one.name)))?;
    let extent = if whole.is_some() {
        Extent::Whole
    } else {
        let mut parts: Vec<String> = dependencies
            .iter()
            .filter(|one| is_bevy(&one.name))
            .map(|one| one.name.clone())
            .collect();
        parts.sort();
        parts.dedup();
        Extent::Parts(parts)
    };
    let wanted = one.wanted.as_deref();
    let wanted: Option<VersionReq> = wanted.and_then(|wanted| wanted.parse().ok());
    let named = replaced.iter().find(|other| other.name == one.name);
    let named = source(&named.unwrap_or(one).source);
    let fits = |locked: &&Locked| {
        locked.name == one.name
            && wanted
                .as_ref()
                .is_none_or(|wanted| wanted.matches(&locked.version))
    };
    // A project can hold two versions when a library still needs an older one.
    let exact = locked.iter().filter(fits);
    let exact = exact.max_by(|one, other| one.version.cmp(&other.version));
    let (version, source) = match (exact, wanted) {
        (Some(exact), _) => (
            BevyVersion::Exact(exact.version.clone()),
            exact.source.unwrap_or(named),
        ),
        (None, Some(wanted)) => (BevyVersion::Wanted(wanted), named),
        (None, None) => (BevyVersion::Unknown, named),
    };
    let support = match line(&version) {
        Line::This if source != BevySource::CratesIo => Support::NotPublished,
        Line::This if extent != Extent::Whole => Support::PartsOnly,
        Line::This => Support::Supported,
        Line::TestVersion => Support::TestVersion,
        Line::Older => Support::TooOld,
        Line::Newer => Support::TooNew,
        Line::Unknown => Support::Unknown,
    };
    Some(BevyInUse {
        extent,
        version,
        source,
        support,
    })
}

const fn source(source: &Source) -> BevySource {
    match source {
        Source::CratesIo => BevySource::CratesIo,
        Source::OtherRegistry => BevySource::OtherRegistry,
        Source::Git => BevySource::Git,
        Source::Folder(_) => BevySource::Folder,
    }
}

/// Where a version stands beside the supported one. Before 1.0 each minor version is a line.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Line {
    Older,
    This,
    TestVersion,
    Newer,
    Unknown,
}

fn line(version: &BevyVersion) -> Line {
    let place =
        |major: u64, minor: u64| match (major, minor).cmp(&(SUPPORTED.major, SUPPORTED.minor)) {
            std::cmp::Ordering::Less => Line::Older,
            std::cmp::Ordering::Equal => Line::This,
            std::cmp::Ordering::Greater => Line::Newer,
        };
    match version {
        BevyVersion::Exact(version) => match place(version.major, version.minor) {
            Line::This if !version.pre.is_empty() => Line::TestVersion,
            line => line,
        },
        BevyVersion::Wanted(wanted) => wanted_line(wanted, place),
        BevyVersion::Unknown => Line::Unknown,
    }
}

/// Says to which line a wish such as `0.20` leads, when it leads to one line only.
fn wanted_line(wanted: &VersionReq, place: impl Fn(u64, u64) -> Line) -> Line {
    let [one] = wanted.comparators.as_slice() else {
        // Cargo takes the newest that fits, so an open end can bring any later line.
        let next = Version::new(SUPPORTED.major, SUPPORTED.minor.saturating_add(1), 0);
        return if wanted.matches(&SUPPORTED) && !wanted.matches(&next) {
            Line::This
        } else {
            Line::Unknown
        };
    };
    match (one.op, one.minor) {
        (Op::Exact | Op::Caret | Op::Tilde | Op::Wildcard, Some(minor)) => {
            match place(one.major, minor) {
                Line::This if !one.pre.is_empty() => Line::TestVersion,
                line => line,
            }
        }
        _ => Line::Unknown,
    }
}

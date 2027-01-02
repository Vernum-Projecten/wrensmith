// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Everything in the folder `assets` of a game, for a person who looks for a file there.

use std::collections::BTreeSet;
use std::fs::{DirEntry, Metadata};
use std::io::Read as _;
use std::path::Path;
use std::time::{Duration, SystemTime};

use wrensmith_place::ProjectRoot;

use crate::look::budget::{Budget, TIME};
use crate::scenes::{self, FileKind, Met, Stopped};

/// What a file is for a person.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[non_exhaustive]
pub enum AssetKind {
    /// A scene of Bevy.
    Scene,
    /// A file that Bevy reads.
    Read(FileKind),
    /// Anything else, such as a file of Blender.
    Other,
}

impl AssetKind {
    /// Returns the kind of a file by its name.
    #[must_use]
    pub fn of(file: &Path) -> Self {
        if scenes::is_scene(file) {
            Self::Scene
        } else {
            FileKind::of(file).map_or(Self::Other, Self::Read)
        }
    }
}

/// A folder or a file.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Asset {
    /// Seen from the folder `assets`, with `/` between the names.
    pub path: String,
    /// Whether it is a folder.
    pub is_folder: bool,
    /// What the disk says of it.
    pub facts: AssetFacts,
}

/// What the disk says of a file or a folder.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct AssetFacts {
    /// In bytes. Nothing when the disk does not say it, and for a folder.
    pub size: Option<u64>,
    /// When somebody changed it last.
    pub changed: Option<SystemTime>,
}

/// The folders and files of a game.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Assets {
    /// In the order of their paths.
    pub all: Vec<Asset>,
    /// The folders that nobody could look into. An empty path is `assets` itself.
    pub not_read: BTreeSet<String>,
    /// The links to folders that stand here at another place too. Nobody looked through them twice.
    pub links: BTreeSet<String>,
    /// The folders that the look did not finish, because it stopped before.
    pub not_finished: BTreeSet<String>,
    /// Whether something has a name that is no text, so that a file is missing here.
    pub has_strange_name: bool,
    /// Why it stopped before the end, so that a file can be missing too.
    pub stopped: Option<Stopped>,
}

/// Finds every folder and file in `assets`. It opens none of the files.
///
/// It goes through the folders as [`find_while`](scenes::find_while) does, with the same limits, so call it in a
/// background task. It returns nothing when it ended because `goes_on` said no.
#[must_use]
pub fn find(game: &ProjectRoot, time: Duration, goes_on: &dyn Fn() -> bool) -> Option<Assets> {
    let budget = Budget::new(time, goes_on);
    let mut found = Assets::default();
    scenes::walk_all(game, &budget, |met| {
        let (path, asset, folders) = match met {
            Met::Folder(path, entry) => (path, Some((entry, true)), None),
            Met::File(path, entry) => (path, Some((entry, false)), None),
            Met::NotRead(path) => (path, None, Some(&mut found.not_read)),
            Met::Link(path) => (path, None, Some(&mut found.links)),
            Met::NotFinished(path) => (path, None, Some(&mut found.not_finished)),
            Met::Nameless => return found.has_strange_name = true,
        };
        let Some(path) = inside(&path) else {
            return found.has_strange_name = true;
        };
        if let Some((entry, is_folder)) = asset {
            let mut facts = facts(game, &path, entry);
            facts.size = facts.size.filter(|_| !is_folder);
            found.all.push(Asset {
                path,
                is_folder,
                facts,
            });
        } else if let Some(folders) = folders {
            folders.insert(path);
        }
    });
    if budget.is_stopped() {
        return None;
    }
    found.all.sort_by(|one, other| one.path.cmp(&other.path));
    found.stopped = Stopped::of(&budget);
    Some(found)
}

/// The scenes that name a file.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct UsedIn {
    /// How many there are.
    pub scenes: usize,
    /// Whether not all scenes could be read, so that there can be more.
    pub incomplete: bool,
}

/// A scene is never so large, and the rest of a larger one is not read.
const LARGEST_SCENE: u64 = 64 << 20;

/// Counts which of these scenes name this file, as their files are on the disk. All paths are seen from `assets`.
///
/// It reads the scenes, so call it in a background task. It returns nothing when `goes_on` said no.
#[must_use]
pub fn used_in<'a>(
    game: &ProjectRoot,
    file: &str,
    scenes: impl IntoIterator<Item = &'a str>,
    goes_on: &dyn Fn() -> bool,
) -> Option<UsedIn> {
    let budget = Budget::new(TIME, goes_on);
    let mut used = UsedIn::default();
    for scene in scenes {
        if !budget.step() {
            break;
        }
        match text_of(game, scene) {
            Some(text) if names(&text, file) => used.scenes = used.scenes.saturating_add(1),
            Some(_) => {}
            None => used.incomplete = true,
        }
    }
    if budget.is_stopped() {
        return None;
    }
    used.incomplete |= budget.is_spent();
    Some(used)
}

fn text_of(game: &ProjectRoot, scene: &str) -> Option<String> {
    let file = game.resolve(Path::new(scenes::ASSETS).join(scene)).ok()?;
    let file = file.open().ok()?;
    let mut text = String::new();
    let size = file.take(LARGEST_SCENE).read_to_string(&mut text).ok()?;
    (u64::try_from(size).ok()? < LARGEST_SCENE).then_some(text)
}

/// Whether a scene has this path as a text, or the path with a part of the file behind it, such as `#Scene0`.
fn names(text: &str, file: &str) -> bool {
    let mut after = text.split(file).skip(1);
    let mut before = text.split(file);
    std::iter::zip(&mut before, &mut after).any(|(before, after)| {
        before.ends_with('"') && (after.starts_with('"') || after.starts_with('#'))
    })
}

/// Returns the path seen from `assets`. Nothing for a name that is no text.
fn inside(path: &Path) -> Option<String> {
    let names = path.strip_prefix(scenes::ASSETS).ok()?.iter();
    let names: Option<Vec<_>> = names.map(|name| name.to_str()).collect();
    Some(names?.join("/"))
}

fn facts(game: &ProjectRoot, path: &str, entry: &DirEntry) -> AssetFacts {
    let of = |about: &Metadata| AssetFacts {
        size: Some(about.len()),
        changed: about.modified().ok(),
    };
    match entry.metadata() {
        // The entry of a link says nothing about its file, which can be outside the project.
        Ok(about) if about.is_symlink() => {
            let file = game.resolve(Path::new(scenes::ASSETS).join(path)).ok();
            let about = file.and_then(|file| file.absolute().metadata().ok());
            about.as_ref().map_or_default(of)
        }
        Ok(about) => of(&about),
        // NOTE: The file can go in the moment between, and then the next look does not find it.
        Err(_) => AssetFacts::default(),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::time::Duration;

    use wrensmith_place::ProjectRoot;

    use super::{AssetKind, UsedIn, find, used_in};
    use crate::scenes::{FileKind, Stopped};

    const LONG: Duration = Duration::from_secs(60);

    #[test]
    fn every_folder_and_file_is_found_with_its_size() {
        let around = tempfile::tempdir().unwrap();
        let assets = around.path().join("assets");
        for folder in ["creatures/empty", ".hidden"] {
            fs::create_dir_all(assets.join(folder)).unwrap();
        }
        for (file, text) in [
            ("creatures/fox #2.glb", "12345"),
            ("island.bsn", ""),
            ("read.me", "1"),
            (".hidden/a.png", "1"),
            (".DS_Store", "1"),
        ] {
            fs::write(assets.join(file), text).unwrap();
        }
        let game = ProjectRoot::open(around.path()).unwrap();
        let found = find(&game, LONG, &|| true).unwrap();
        let all = found.all.iter().map(|it| (it.path.as_str(), it.facts.size));
        assert_eq!(
            all.collect::<Vec<_>>(),
            [
                ("creatures", None),
                ("creatures/empty", None),
                ("creatures/fox #2.glb", Some(5)),
                ("island.bsn", Some(0)),
                ("read.me", Some(1)),
            ]
        );
        assert!(found.all.iter().all(|it| it.facts.changed.is_some()));
        assert!(!found.has_strange_name && found.stopped.is_none());
        assert!(found.not_read.is_empty() && found.not_finished.is_empty());
        let late = find(&game, Duration::ZERO, &|| true).unwrap();
        assert_eq!(late.stopped, Some(Stopped::TookTooLong));
        assert_eq!(late.not_finished.into_iter().collect::<Vec<_>>(), [""]);
        assert_eq!(find(&game, LONG, &|| false), None);
    }

    /// A game that never had one is no mistake.
    #[test]
    fn a_game_without_the_folder_has_nothing_in_it() {
        let around = tempfile::tempdir().unwrap();
        let game = ProjectRoot::open(around.path()).unwrap();
        let found = find(&game, LONG, &|| true).unwrap();
        assert!(found.all.is_empty() && found.not_read.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_that_nobody_may_open_is_named() {
        use std::os::unix::fs::PermissionsExt as _;
        let around = tempfile::tempdir().unwrap();
        let closed = around.path().join("assets/closed");
        fs::create_dir_all(&closed).unwrap();
        fs::set_permissions(&closed, fs::Permissions::from_mode(0o000)).unwrap();
        let game = ProjectRoot::open(around.path()).unwrap();
        let found = find(&game, LONG, &|| true).unwrap();
        fs::set_permissions(&closed, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(found.not_read.into_iter().collect::<Vec<_>>(), ["closed"]);
        assert_eq!(found.all.len(), 1);
    }

    /// A link can also lead to the folder that it is in.
    #[cfg(unix)]
    #[test]
    fn a_link_to_a_folder_that_is_there_already_is_named_and_the_folder_has_the_files() {
        let around = tempfile::tempdir().unwrap();
        let assets = around.path().join("assets");
        fs::create_dir_all(assets.join("m")).unwrap();
        fs::write(assets.join("m/fox.glb"), "").unwrap();
        for link in ["a", "z", "m/itself"] {
            std::os::unix::fs::symlink(assets.join("m"), assets.join(link)).unwrap();
        }
        let game = ProjectRoot::open(around.path()).unwrap();
        let found = find(&game, LONG, &|| true).unwrap();
        let links: Vec<_> = found.links.into_iter().collect();
        assert_eq!(links, ["a", "m/itself", "z"]);
        let all: Vec<_> = found.all.into_iter().map(|it| it.path).collect();
        assert_eq!(all, ["a", "m", "m/fox.glb", "m/itself", "z"]);
    }

    #[test]
    fn only_a_scene_that_names_the_file_itself_counts() {
        let around = tempfile::tempdir().unwrap();
        fs::create_dir_all(around.path().join("assets")).unwrap();
        let scenes = [
            ("whole.bsn", "A(\"art/fox.glb\")"),
            (
                "part.bsn",
                "A(\"old/art/fox.glb\") B(\"art/fox.glb#Scene0\")",
            ),
            ("other.bsn", "A(\"old/art/fox.glb\") B(\"art/fox.glb2\")"),
        ];
        for (name, text) in scenes {
            fs::write(around.path().join("assets").join(name), text).unwrap();
        }
        let game = ProjectRoot::open(around.path()).unwrap();
        let count = |names: &[&str]| {
            let names = names.iter().copied();
            used_in(&game, "art/fox.glb", names, &|| true)
        };
        let used = |scenes, incomplete| Some(UsedIn { scenes, incomplete });
        let all = scenes.map(|(name, _)| name);
        assert_eq!(count(&all), used(2, false));
        assert_eq!(count(&["whole.bsn", "gone.bsn"]), used(1, true));
    }

    #[test]
    fn the_ending_says_what_a_file_is() {
        let kinds = ["a.bsn", "a.glb", "a.ogg", "a.blend", "a"];
        assert_eq!(
            kinds.map(|name| AssetKind::of(Path::new(name))),
            [
                AssetKind::Scene,
                AssetKind::Read(FileKind::Model),
                AssetKind::Read(FileKind::Sound),
                AssetKind::Other,
                AssetKind::Other,
            ]
        );
    }
}

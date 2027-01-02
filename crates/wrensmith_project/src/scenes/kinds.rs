// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The files of a game for a value that names one, such as the picture of a material.

use std::io::ErrorKind;
use std::path::{Component, Path};
use std::time::Duration;

use wrensmith_place::{PathError, ProjectRoot};

use super::{ASSETS, Stopped, walk};
use crate::look::budget::Budget;

/// What Bevy makes of a file.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[non_exhaustive]
pub enum FileKind {
    /// An `Image`.
    Picture,
    /// A `Gltf`, with everything in it.
    Model,
    /// An `AudioSource`.
    Sound,
    /// A `Font`.
    Font,
}

/// The endings that the loaders of Bevy 0.20.1 know, and the feature of `bevy` that each one needs. They know them only
/// in small letters. Each loader has its own in `AssetLoader::extensions`, and the pictures are in
/// <https://docs.rs/bevy/0.20.1/bevy/image/enum.ImageFormat.html>.
const ENDINGS: [(&str, FileKind, &str); 32] = [
    ("basis", FileKind::Picture, "basis-universal"),
    ("bmp", FileKind::Picture, "bmp"),
    ("dds", FileKind::Picture, "dds"),
    ("exr", FileKind::Picture, "exr"),
    ("farbfeld", FileKind::Picture, "ff"),
    ("ff", FileKind::Picture, "ff"),
    ("gif", FileKind::Picture, "gif"),
    ("hdr", FileKind::Picture, "hdr"),
    ("ico", FileKind::Picture, "ico"),
    ("jpeg", FileKind::Picture, "jpeg"),
    ("jpg", FileKind::Picture, "jpeg"),
    ("ktx2", FileKind::Picture, "ktx2"),
    ("pam", FileKind::Picture, "pnm"),
    ("pbm", FileKind::Picture, "pnm"),
    ("pgm", FileKind::Picture, "pnm"),
    ("png", FileKind::Picture, "png"),
    ("ppm", FileKind::Picture, "pnm"),
    ("qoi", FileKind::Picture, "qoi"),
    ("tga", FileKind::Picture, "tga"),
    ("tif", FileKind::Picture, "tiff"),
    ("tiff", FileKind::Picture, "tiff"),
    ("webp", FileKind::Picture, "webp"),
    ("glb", FileKind::Model, "bevy_gltf"),
    ("gltf", FileKind::Model, "bevy_gltf"),
    ("flac", FileKind::Sound, "flac"),
    ("mp3", FileKind::Sound, "mp3"),
    ("oga", FileKind::Sound, "vorbis"),
    ("ogg", FileKind::Sound, "vorbis"),
    ("spx", FileKind::Sound, "vorbis"),
    ("wav", FileKind::Sound, "wav"),
    ("otf", FileKind::Font, "bevy_text"),
    ("ttf", FileKind::Font, "bevy_text"),
];

impl FileKind {
    /// Returns the kind of a file by its name. Nothing for a file that Bevy does not read as one of these.
    #[must_use]
    pub fn of(file: &Path) -> Option<Self> {
        entry(file).map(|(_, kind, _)| *kind)
    }
}

/// Returns the feature of `bevy` that a game needs to read this file. A game that lacks it can get it with
/// [`features::propose`](crate::features::propose).
#[must_use]
pub fn feature_for(file: &Path) -> Option<&'static str> {
    entry(file).map(|(_, _, feature)| *feature)
}

/// Returns every feature that a file can need.
#[cfg(test)]
pub(crate) fn features_for_files() -> impl Iterator<Item = &'static str> {
    ENDINGS.iter().map(|(_, _, feature)| *feature)
}

fn entry(file: &Path) -> Option<&'static (&'static str, FileKind, &'static str)> {
    let ending = file.extension()?;
    ENDINGS.iter().find(|(known, ..)| ending == *known)
}

/// A file that a value in a scene can name.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct AssetFile {
    /// Seen from the folder `assets`, with `/` between the names, as Bevy and a scene write it.
    pub path: String,
    /// In bytes.
    pub size: u64,
}

/// The files of one kind.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct FoundFiles {
    /// In the order of their paths.
    pub all: Vec<AssetFile>,
    /// Whether something could not be read, so that a file can be missing.
    pub incomplete: bool,
    /// Why it stopped before the end, so that a file can be missing too.
    pub stopped: Option<Stopped>,
}

/// Finds every file of this kind in the folder `assets`, as [`find_while`](super::find_while) finds the scenes.
///
/// A game can lack what it needs for a format. Such a file is in the list too, and [`feature_for`] says what is missing.
/// It returns nothing when it ended because `goes_on` said no.
#[must_use]
pub fn find_kind(
    game: &ProjectRoot,
    kind: FileKind,
    time: Duration,
    goes_on: &dyn Fn() -> bool,
) -> Option<FoundFiles> {
    let budget = Budget::new(time, goes_on);
    let mut all = Vec::new();
    let mut is_unread = false;
    let incomplete = walk(game, &budget, |file| {
        if FileKind::of(&file) != Some(kind) {
            return;
        }
        let Some(path) = path_in_assets(&file) else {
            return;
        };
        // A link can lead out of the project.
        let place = game.resolve(&file).ok();
        match place.and_then(|place| place.absolute().metadata().ok()) {
            Some(about) if about.is_file() => all.push(AssetFile {
                path,
                size: about.len(),
            }),
            Some(_) => {}
            None => is_unread = true,
        }
    });
    if budget.is_stopped() {
        return None;
    }
    all.sort();
    Some(FoundFiles {
        all,
        incomplete: incomplete || is_unread,
        stopped: Stopped::of(&budget),
    })
}

/// Returns how a scene names a file that is seen from the folder of the game. Nothing when it cannot: Bevy reads what
/// stands behind `#` as a part of the file.
#[must_use]
pub fn path_in_assets(file: &Path) -> Option<String> {
    let inside = file.strip_prefix(ASSETS).ok()?;
    let names = inside.components().map(|name| match name {
        Component::Normal(name) => name.to_str(),
        _ => None,
    });
    let path = names.collect::<Option<Vec<_>>>()?.join("/");
    let can_be_named = !path.is_empty() && !path.contains(['#', '"', '\\']);
    can_be_named.then_some(path)
}

/// Whether a file that a scene names is on the disk.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IsThere {
    /// It is, and Bevy can still fail to read it.
    Yes,
    /// The game has no such file.
    No,
    /// It comes from another source than `assets`, it lies outside the project, or the disk does not say it.
    NotKnown,
}

/// Says for each of these paths whether its file is there, in the same order. A part behind `#`, such as `#Scene0`, does
/// not count.
///
/// It only asks about these files, so nobody waits for a look at all of them. A disk can still be slow, so call it in a
/// background task.
#[must_use]
pub fn are_there<'a>(game: &ProjectRoot, paths: impl IntoIterator<Item = &'a str>) -> Vec<IsThere> {
    let paths = paths.into_iter();
    paths.map(|path| is_there(game, path)).collect()
}

fn is_there(game: &ProjectRoot, path: &str) -> IsThere {
    let file = path.rsplit_once('#').map_or(path, |(file, _)| file);
    if file.is_empty() || file.contains("://") {
        return IsThere::NotKnown;
    }
    let about = match game.resolve(Path::new(ASSETS).join(file)) {
        Ok(place) => place.absolute().metadata(),
        Err(PathError::Lookup { source, .. }) => Err(source),
        Err(_outside) => return IsThere::NotKnown,
    };
    let is_missing = |kind| matches!(kind, ErrorKind::NotFound | ErrorKind::NotADirectory);
    match about {
        Ok(about) if about.is_file() => IsThere::Yes,
        Ok(_folder) => IsThere::No,
        // While the disk of the project is away, nothing is there.
        Err(error) if is_missing(error.kind()) && game.folder().is_dir() => IsThere::No,
        Err(_) => IsThere::NotKnown,
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::time::Duration;

    use super::super::tests::game;
    use super::IsThere::{No, NotKnown, Yes};
    use super::{
        AssetFile, ENDINGS, FileKind, FoundFiles, Stopped, are_there, feature_for, find_kind,
    };

    const BEVY: &str = include_str!("../../../../data/bevy/0.20.1.json");

    fn names(found: &FoundFiles) -> Vec<&str> {
        found.all.iter().map(|file| file.path.as_str()).collect()
    }

    #[test]
    fn each_kind_has_its_own_files_with_their_size() {
        let (around, root) = game(&[
            "assets/wood.png",
            "assets/sky/night.ktx2",
            "assets/sky/Loud.PNG",
            "assets/rock.v2.jpg",
            "assets/odd#name.png",
            "assets/.hidden.png",
            "assets/models/tree.glb",
            "assets/step.ogg",
            "assets/title.ttf",
            "assets/island.bsn",
            "assets/read me.txt",
            "elsewhere.png",
        ]);
        fs::write(around.path().join("assets/wood.png"), "12345").unwrap();
        let find = |kind| find_kind(&root, kind, Duration::MAX, &|| true).unwrap();
        let pictures = find(FileKind::Picture);
        assert_eq!(
            names(&pictures),
            ["rock.v2.jpg", "sky/night.ktx2", "wood.png"]
        );
        let wood = AssetFile {
            path: "wood.png".to_owned(),
            size: 5,
        };
        assert_eq!(pictures.all[2], wood);
        assert_eq!((pictures.incomplete, pictures.stopped), (false, None));
        assert_eq!(names(&find(FileKind::Model)), ["models/tree.glb"]);
        assert_eq!(names(&find(FileKind::Sound)), ["step.ogg"]);
        assert_eq!(names(&find(FileKind::Font)), ["title.ttf"]);
    }

    #[test]
    fn a_look_says_when_it_did_not_see_everything() {
        let (_around, root) = game(&["assets/wood.png"]);
        let kind = FileKind::Picture;
        let late = find_kind(&root, kind, Duration::ZERO, &|| true).unwrap();
        assert_eq!(late.stopped, Some(Stopped::TookTooLong));
        assert_eq!(find_kind(&root, kind, Duration::MAX, &|| false), None);
    }

    #[test]
    fn a_named_file_is_there_or_not_or_nobody_knows() {
        let (around, _) = game(&["game/assets/models/tree.glb"]);
        let folder = around.path().join("game");
        let root = wrensmith_place::ProjectRoot::open(&folder).unwrap();
        for (path, expected) in [
            ("models/tree.glb", Yes),
            ("models/tree.glb#Mesh0/Primitive0", Yes),
            ("models/gone.glb#Scene0", No),
            ("models/tree.glb/inside.png", No),
            ("models", No),
            ("embedded://bevy/shader.wgsl", NotKnown),
            ("https://example.org/wood.png", NotKnown),
            ("../../outside.png", NotKnown),
            ("", NotKnown),
        ] {
            assert_eq!(are_there(&root, [path]), [expected], "{path}");
        }
        let both = ["models/gone.glb", "models/tree.glb"];
        assert_eq!(are_there(&root, both), [No, Yes]);
        // As when its disk goes away.
        fs::rename(&folder, around.path().join("away")).unwrap();
        assert_eq!(are_there(&root, both), [NotKnown, NotKnown]);
    }

    /// Cargo refuses to build a game with a feature that Bevy does not have.
    #[test]
    fn bevy_has_each_feature_that_a_file_needs() {
        for (ending, _, feature) in ENDINGS {
            assert!(BEVY.contains(&format!("\"{feature}\":")), "{ending}");
        }
        assert_eq!(feature_for(Path::new("a/photo.jpg")), Some("jpeg"));
        assert_eq!(feature_for(Path::new("a/readme.txt")), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_out_of_the_project_gives_no_file() {
        let (around, root) = game(&["assets/wood.png"]);
        let elsewhere = tempfile::tempdir().unwrap();
        let secret = elsewhere.path().join("secret.png");
        fs::write(&secret, "").unwrap();
        std::os::unix::fs::symlink(&secret, around.path().join("assets/out.png")).unwrap();
        let found = find_kind(&root, FileKind::Picture, Duration::MAX, &|| true).unwrap();
        assert_eq!((names(&found), found.incomplete), (vec!["wood.png"], true));
        assert_eq!(are_there(&root, ["out.png"]), [NotKnown]);
    }
}

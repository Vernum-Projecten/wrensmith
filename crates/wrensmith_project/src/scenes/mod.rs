// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The scenes of a game, which are its `.bsn` files, and the models that can stand in them.
//!
//! Bevy looks for the files of a game in the folder `assets` beside its `Cargo.toml`, and names
//! them from there: <https://docs.rs/bevy/0.20.1/bevy/asset/struct.AssetPlugin.html>.

mod file;
mod kinds;

use std::collections::BTreeSet;
use std::fs::{self, DirEntry};
use std::io::{self, ErrorKind, Read as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::look::budget::{Budget, TIME};
use crate::look::read::is_folder;
use crate::{Access, SaveError, Saving, move_to_free_place, save_in_project};
use wrensmith_place::{PathError, ProjectRoot};

pub use file::{AssetsLook, AssetsView, HiddenOrLocked, PictureSize, SceneFile, WayToThing};
#[cfg(test)]
pub(crate) use kinds::features_for_files;
pub use kinds::{
    AssetFile, FileKind, FoundFiles, IsThere, are_there, feature_for, find_kind, path_in_assets,
};

/// The folder of a game with its scenes, models, pictures and sounds.
pub const ASSETS: &str = "assets";

/// The ending of the name of a scene, without the dot.
pub const ENDING: &str = "bsn";

/// The scenes and models of a game.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Found {
    /// The files, seen from the folder of the game and in the order of their names.
    pub scenes: Vec<PathBuf>,
    /// The same for the models.
    pub models: Vec<PathBuf>,
    /// Whether something could not be read, so that a file can be missing.
    pub incomplete: bool,
    /// Why it stopped before the end, so that a file can be missing too.
    pub stopped: Option<Stopped>,
}

/// Why a look for the files of a game stopped. Nothing is wrong with them.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stopped {
    /// The time was over, on a busy computer or a slow disk. More time can help.
    TookTooLong,
    /// There is more than anyone looks at.
    TooMuch,
}

impl Stopped {
    pub(crate) fn of(budget: &Budget<'_>) -> Option<Self> {
        if budget.is_late() {
            Some(Self::TookTooLong)
        } else {
            budget.is_spent().then_some(Self::TooMuch)
        }
    }
}

/// Finds the scenes and models of a game in the folder with its `Cargo.toml`.
///
/// It reads folders and no files, and stops after ten seconds, so call it in a background task.
/// A folder that two links lead to counts once. Files and folders whose names begin with a dot are
/// left out, because editors keep their own copies there.
#[must_use]
pub fn find(game: &ProjectRoot) -> Found {
    find_while(game, TIME, &|| true).unwrap_or_default()
}

/// Finds the same as [`find`], and stops after this time. It returns nothing when it ended because `goes_on` said no.
#[must_use]
pub fn find_while(game: &ProjectRoot, time: Duration, goes_on: &dyn Fn() -> bool) -> Option<Found> {
    let budget = Budget::new(time, goes_on);
    let mut found = Found::default();
    found.incomplete = walk(game, &budget, |file| {
        if is_scene(&file) {
            found.scenes.push(file);
        } else if is_model(&file) {
            found.models.push(file);
        }
    });
    if budget.is_stopped() {
        return None;
    }
    found.stopped = Stopped::of(&budget);
    found.scenes.sort();
    found.models.sort();
    Some(found)
}

/// Gives each file in the folder `assets` to `take`, seen from the folder of the game. Returns whether something could
/// not be read.
fn walk(game: &ProjectRoot, budget: &Budget<'_>, mut take: impl FnMut(PathBuf)) -> bool {
    let mut incomplete = false;
    walk_all(game, budget, |met| match met {
        Met::File(path, _) => take(path),
        Met::Folder(..) | Met::Link(_) | Met::NotFinished(_) => {}
        Met::NotRead(_) | Met::Nameless => incomplete = true,
    });
    incomplete
}

/// What a walk through the folder `assets` comes to. The paths are seen from the folder of the game.
pub(crate) enum Met<'a> {
    Folder(PathBuf, &'a DirEntry),
    File(PathBuf, &'a DirEntry),
    /// A folder that the system does not open, or that is outside the project.
    NotRead(PathBuf),
    /// A link to a folder that the walk was in already.
    Link(PathBuf),
    /// Something that the system does not name.
    Nameless,
    /// The walk ended before it had everything in this folder.
    NotFinished(PathBuf),
}

/// Goes through the folder `assets` until the budget ends, and through each folder once. Links come last, so that a
/// folder is found at its own place.
pub(crate) fn walk_all(game: &ProjectRoot, budget: &Budget<'_>, mut take: impl FnMut(Met<'_>)) {
    let mut seen = BTreeSet::new();
    let (mut waiting, mut links) = (vec![PathBuf::from(ASSETS)], Vec::new());
    while let Some(folder) = waiting.pop().or_else(|| links.pop()) {
        if !budget.step() {
            waiting.push(folder);
            break;
        }
        let Ok(place) = game.resolve(&folder) else {
            take(Met::NotRead(folder));
            continue;
        };
        if !seen.insert(place.absolute().to_owned()) {
            take(Met::Link(folder));
            continue;
        }
        let entries = match place.absolute().read_dir() {
            Ok(entries) => entries,
            // A new game has no such folder.
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(_no_access) => {
                take(Met::NotRead(folder));
                continue;
            }
        };
        for entry in entries.take_while(|_| budget.step()) {
            let Ok(entry) = entry else {
                take(Met::Nameless);
                continue;
            };
            let name = entry.file_name();
            if name.as_encoded_bytes().starts_with(b".") {
                continue;
            }
            let path = folder.join(name);
            if is_folder(game, &entry) {
                let is_link = entry.file_type().is_ok_and(|kind| kind.is_symlink());
                if is_link { &mut links } else { &mut waiting }.push(path.clone());
                take(Met::Folder(path, &entry));
            } else {
                take(Met::File(path, &entry));
            }
        }
        if budget.is_spent() {
            waiting.push(folder);
        }
    }
    for folder in waiting.into_iter().chain(links) {
        take(Met::NotFinished(folder));
    }
}

/// Writes a scene at a place where no file is, seen from the folder of the game. Nothing is written when one is there,
/// also when it comes in the last moment.
///
/// # Errors
///
/// Returns an error when the system does not write the file.
pub fn make(game: &ProjectRoot, scene: &Path, text: &str) -> Result<Saving, MakeError> {
    let target = entry(game, scene)?;
    // A link that leads nowhere is there too.
    if target.symlink_metadata().is_ok() {
        return Ok(Saving::Stopped);
    }
    let number = getrandom::u32().map_err(io::Error::from)?;
    let whole = game.resolve(scene.with_file_name(format!(".{number:08x}.new-scene")))?;
    save_in_project(&whole, text.as_bytes(), Access::LikeOtherFiles, || {
        Ok::<_, SaveError>(true)
    })?;
    let moved = move_to_free_place(whole.absolute(), &target);
    if moved.is_err() {
        // What stays has a name that nobody lists.
        drop(fs::remove_file(whole.absolute()));
    }
    match moved {
        Ok(_) => Ok(Saving::Saved),
        Err(error) if error.kind() == ErrorKind::AlreadyExists => Ok(Saving::Stopped),
        Err(error) => Err(error.into()),
    }
}

/// Why a scene was not made.
#[derive(Debug, thiserror::Error)]
pub enum MakeError {
    /// The name leads to no place in the game.
    #[error(transparent)]
    Place(#[from] PathError),
    /// The text was not written.
    #[error(transparent)]
    Save(#[from] SaveError),
    /// The file did not get its name.
    #[error(transparent)]
    System(#[from] io::Error),
}

/// Returns the place of a file itself, seen from the folder of the game. For a link that is the link, and what it leads
/// to can be elsewhere.
///
/// # Errors
///
/// Returns an error when its folder is not in the game, or the system cannot answer.
pub fn entry(game: &ProjectRoot, file: &Path) -> Result<PathBuf, PathError> {
    let (Some(folder), Some(name)) = (file.parent(), file.file_name()) else {
        return Err(PathError::Outside(file.to_owned()));
    };
    Ok(game.resolve(folder)?.absolute().join(name))
}

/// Finds the scene that the game starts with, as the code of our templates opens it.
///
/// Returns nothing when the code does it in another way, or opens several.
#[must_use]
pub fn first(game: &ProjectRoot) -> Option<String> {
    let code = ["src/lib.rs", "src/main.rs"]
        .into_iter()
        .filter_map(|file| code_of(game, Path::new(file)));
    let mut first = None;
    for text in code {
        for scene in opened_by(&text) {
            if first.replace(scene?).is_some() {
                return None;
            }
        }
    }
    first
}

/// A main file is never so large, and a larger one is cut off.
const LARGEST_CODE: u64 = 1 << 20;

/// The files of the code that name a scene.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct InCode {
    /// Seen from the folder of the game, in the order of their names.
    pub files: Vec<String>,
    /// Whether not all of the code could be read, so that a file can be missing.
    pub incomplete: bool,
}

/// Finds the files in `src` whose code names a scene, as Bevy names it from the assets, such as `scenes/first.bsn`.
///
/// It reads every file there, so call it in a background task. A name that the code puts together from parts is not
/// found.
#[must_use]
pub fn named_in_code(game: &ProjectRoot, scene: &str) -> InCode {
    let budget = Budget::new(TIME, &|| true);
    let mut found = BTreeSet::new();
    let mut incomplete = false;
    let mut waiting = vec![PathBuf::from("src")];
    while let Some(folder) = waiting.pop() {
        let entries = game.resolve(&folder).map_err(|_outside| None);
        let entries = entries.and_then(|place| {
            let entries = place.absolute().read_dir();
            entries.map_err(|error| Some(error.kind()))
        });
        let entries = match entries {
            Ok(entries) => entries,
            // A game can have its code elsewhere.
            Err(Some(ErrorKind::NotFound)) => continue,
            Err(_) => {
                incomplete = true;
                continue;
            }
        };
        for entry in entries.take_while(|_| budget.step()) {
            let Ok(entry) = entry else {
                incomplete = true;
                continue;
            };
            let path = folder.join(entry.file_name());
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                waiting.push(path);
            } else if path.extension().is_some_and(|ending| ending == "rs") {
                match code_of(game, &path) {
                    Some(code) if names(&code, scene) => {
                        found.insert(path.to_string_lossy().replace('\\', "/"));
                    }
                    Some(_) => {}
                    None => incomplete = true,
                }
            }
        }
    }
    InCode {
        files: found.into_iter().collect(),
        incomplete: incomplete || budget.is_spent() || budget.is_late(),
    }
}

fn code_of(game: &ProjectRoot, file: &Path) -> Option<String> {
    let mut text = String::new();
    let file = game.resolve(file).ok()?.open().ok()?;
    file.take(LARGEST_CODE).read_to_string(&mut text).ok()?;
    Some(text)
}

/// Whether a text of the code begins with this scene, or ends its folders with it.
fn names(code: &str, scene: &str) -> bool {
    let wanted = ['"', '/'].map(|before| format!("{before}{scene}"));
    code.lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .any(|line| wanted.iter().any(|wanted| line.contains(wanted)))
}

/// Returns the scene of each `queue_spawn_scene(bsn! { :"scenes/first.bsn" })`, or nothing for one in another form.
fn opened_by(code: &str) -> Vec<Option<String>> {
    let lines = code
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"));
    let code: String = lines.flat_map(|line| [line, "\n"]).collect();
    let calls = code.split("queue_spawn_scene(").skip(1);
    let scene = |call: &str| {
        let mut rest = call;
        for sign in ["bsn!", "{", ":", "\""] {
            rest = rest.trim_start().strip_prefix(sign)?;
        }
        let (scene, rest) = rest.split_once('"')?;
        rest.trim_start().starts_with('}').then(|| scene.to_owned())
    };
    calls.map(scene).collect()
}

/// Says whether a file is a scene by its name.
#[must_use]
pub fn is_scene(file: &Path) -> bool {
    file.extension()
        .is_some_and(|ending| ending.eq_ignore_ascii_case(ENDING))
}

/// Whether a file has the name of a model that Bevy reads.
#[must_use]
pub fn is_model(file: &Path) -> bool {
    FileKind::of(file) == Some(FileKind::Model)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use super::{Found, InCode, Stopped, find, find_while, first, named_in_code};
    use wrensmith_place::ProjectRoot;

    pub(super) fn game(files: &[&str]) -> (tempfile::TempDir, ProjectRoot) {
        let around = tempfile::tempdir().unwrap();
        for file in files {
            let file = around.path().join(file);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, "").unwrap();
        }
        let root = ProjectRoot::open(around.path()).unwrap();
        (around, root)
    }

    fn paths(names: &[&str]) -> Vec<PathBuf> {
        let folder = Path::new("assets");
        names.iter().map(|name| folder.join(name)).collect()
    }

    #[test]
    fn the_scenes_and_models_of_every_folder_are_found_in_their_order() {
        let (_around, root) = game(&[
            "assets/village.bsn",
            "assets/levels/deep/cave.BSN",
            "assets/levels/beach.bsn",
            "assets/models/tree.gltf",
            "assets/models/stone.glb",
            "assets/models/Loud.GLTF",
            "assets/models/tree.bin",
            "assets/.village.bsn",
            "assets/.trash/old.bsn",
            "other/elsewhere.bsn",
        ]);
        let found = find(&root);
        let scenes = paths(&["levels/beach.bsn", "levels/deep/cave.BSN", "village.bsn"]);
        assert_eq!(
            found,
            Found {
                scenes,
                models: paths(&["models/stone.glb", "models/tree.gltf"]),
                ..Found::default()
            }
        );
    }

    /// A busy computer reads each folder, only too late.
    #[test]
    fn a_look_that_ran_out_of_time_calls_nothing_unreadable() {
        let (_around, root) = game(&["assets/village.bsn"]);
        let found = find_while(&root, Duration::ZERO, &|| true).unwrap();
        assert_eq!(found.stopped, Some(Stopped::TookTooLong));
        assert!(!found.incomplete);
        let found = find_while(&root, Duration::MAX, &|| true).unwrap();
        assert_eq!((found.stopped, found.scenes.len()), (None, 1));
        assert_eq!(find_while(&root, Duration::MAX, &|| false), None);
    }

    #[test]
    fn the_first_scene_is_known_only_when_the_code_says_it_in_one_way() {
        let (around, root) = game(&["assets/a.bsn", "src/lib.rs"]);
        let first_of = |code: &str| {
            fs::write(around.path().join("src/lib.rs"), code).unwrap();
            first(&root)
        };
        let template = include_str!("../../templates/empty-3d/files/src/lib.rs");
        assert_eq!(first_of(template).as_deref(), Some("scenes/first.bsn"));
        let one = "commands.queue_spawn_scene(bsn! { :\"a.bsn\" });\n";
        assert_eq!(
            first_of(&format!("// {one}{one}")).as_deref(),
            Some("a.bsn")
        );
        assert_eq!(first_of(&one.repeat(2)), None);
        assert_eq!(first_of("commands.queue_spawn_scene(level(1));"), None);
        assert_eq!(first_of("fn main() {}"), None);
    }

    #[test]
    fn the_code_that_names_a_scene_is_found() {
        let (around, root) = game(&["src/levels/mod.rs", "src/lib.rs", "src/main.rs"]);
        let write = |file, code: &str| fs::write(around.path().join(file), code).unwrap();
        write("src/levels/mod.rs", "const FIRST: &str = \"levels/a.bsn\";");
        write(
            "src/lib.rs",
            "// \"levels/a.bsn\"\nload(\"more-levels/a.bsn\");",
        );
        write("src/main.rs", "include_str!(\"../assets/levels/a.bsn\");");
        let found = named_in_code(&root, "levels/a.bsn");
        assert_eq!(found.files, ["src/levels/mod.rs", "src/main.rs"]);
        assert!(!found.incomplete);
        assert_eq!(named_in_code(&root, "b.bsn"), InCode::default());
        fs::write(around.path().join("src/strange.rs"), [0xff, 0xfe]).unwrap();
        assert!(named_in_code(&root, "b.bsn").incomplete);
    }

    #[test]
    fn a_game_without_assets_has_no_scenes() {
        let (_around, root) = game(&["Cargo.toml"]);
        assert_eq!(find(&root), Found::default());
    }

    #[cfg(unix)]
    #[test]
    fn links_lead_to_no_circle_and_not_out_of_the_project() {
        use std::os::unix::fs::symlink;
        let (around, root) = game(&["assets/a/one.bsn", "assets/b/two.bsn"]);
        let assets = around.path().join("assets");
        symlink(assets.join("b"), assets.join("a/to-b")).unwrap();
        symlink(assets.join("a"), assets.join("b/to-a")).unwrap();
        assert_eq!(find(&root).scenes.len(), 2);
        assert!(!find(&root).incomplete);
        let elsewhere = tempfile::tempdir().unwrap();
        fs::write(elsewhere.path().join("secret.bsn"), "").unwrap();
        symlink(elsewhere.path(), assets.join("out")).unwrap();
        let found = find(&root);
        assert_eq!(found.scenes.len(), 2);
        assert!(found.incomplete, "a folder was left out");
    }
}

// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The name that a person types for a scene, and whether every system can have such a file.

use wrensmith_link::message::PathInProject;
use wrensmith_project::scenes;

use crate::language::Text;

/// The most letters in a name. Every system takes so many.
const LONGEST: usize = 80;

/// How many names a copy tries, when nobody knows which ones are taken.
const COPIES: usize = 100;

/// What is in the way of a name.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::scenes) enum Problem {
    Empty,
    TooLong,
    /// A file cannot have it on one of the systems.
    Sign,
    /// Such as `con`, which Windows keeps for itself.
    KeptByWindows,
    Folder,
    Taken,
}

impl Problem {
    pub(in crate::scenes) const fn words(self) -> Text {
        match self {
            Self::Empty => Text::new("scene_file.problem.empty"),
            Self::TooLong => Text::new("scene_file.problem.too_long"),
            Self::Sign => Text::new("scene_file.problem.sign"),
            Self::KeptByWindows => Text::new("scene_file.problem.windows"),
            Self::Folder => Text::new("scene_file.problem.folder"),
            Self::Taken => Text::new("scene_file.problem.taken"),
        }
    }
}

/// Returns the name of a scene without its ending and its folder.
pub(in crate::scenes) fn of(scene: &PathInProject) -> &str {
    let path = scene.as_str();
    let file = path.rsplit('/').next().unwrap_or(path);
    file.rsplit_once('.').map_or(file, |(name, _)| name)
}

/// Returns the folder of a scene inside the assets, which is empty for the assets themselves.
pub(in crate::scenes) fn folder(scene: &PathInProject) -> &str {
    let inside = scene.as_str().strip_prefix(scenes::ASSETS);
    let inside = inside.and_then(|path| path.strip_prefix('/')?.rsplit_once('/'));
    inside.map_or("", |(folder, _)| folder)
}

/// Returns the scene with this name in this folder below the assets.
pub(in crate::scenes) fn scene(
    folder: &str,
    name: &str,
    taken: &[PathInProject],
) -> Result<PathInProject, Problem> {
    let name = name.trim();
    let ending = format!(".{}", scenes::ENDING);
    let name = name.strip_suffix(ending.as_str()).unwrap_or(name);
    if name.is_empty() {
        return Err(Problem::Empty);
    }
    check(name)?;
    let folder = folder.trim().replace('\\', "/");
    let parts: Vec<_> = folder.split('/').filter(|part| !part.is_empty()).collect();
    if parts.iter().any(|part| check(part).is_err()) {
        return Err(Problem::Folder);
    }
    let mut path = scenes::ASSETS.to_owned();
    for part in parts {
        path = format!("{path}/{part}");
    }
    let scene = PathInProject::try_from(format!("{path}/{name}{ending}"));
    let scene = scene.map_err(|_error| Problem::Sign)?;
    // Most disks of Windows and macOS make no difference between large and small letters.
    let small = scene.as_str().to_lowercase();
    if taken.iter().any(|it| it.as_str().to_lowercase() == small) {
        return Err(Problem::Taken);
    }
    Ok(scene)
}

/// Returns the first name that is free, such as `level-2`.
pub(in crate::scenes) fn free(folder: &str, name: &str, taken: &[PathInProject]) -> String {
    let numbered = (2_u32..).map(|number| format!("{name}-{number}"));
    let mut names = std::iter::once(name.to_owned()).chain(numbered);
    let is_free = |name: &String| scene(folder, name, taken) != Err(Problem::Taken);
    names.find(is_free).unwrap_or_default()
}

/// Returns names for a copy of a scene, such as `level-2`, without those that are known to be taken.
pub(super) fn copies(
    of_scene: &PathInProject,
    taken: &[PathInProject],
) -> Result<Vec<PathInProject>, Problem> {
    let (folder, own) = (folder(of_scene), of(of_scene));
    let names = (2_u32..).map(|number| scene(folder, &format!("{own}-{number}"), taken));
    let free = names.filter(|name| *name != Err(Problem::Taken));
    free.take(COPIES).collect()
}

/// NOTE: Microsoft, Naming Files, Paths, and Namespaces. `#` begins the part of a file for Bevy, and `"` ends a text
/// in a scene.
fn check(name: &str) -> Result<(), Problem> {
    const DEVICES: [&str; 4] = ["con", "prn", "aux", "nul"];
    let is_wrong = |sign: char| sign.is_control() || r#"/\:*?"<>|#"#.contains(sign);
    if name.chars().count() > LONGEST {
        return Err(Problem::TooLong);
    }
    if name.contains(is_wrong) || name.starts_with(['.', ' ']) || name.ends_with(['.', ' ']) {
        return Err(Problem::Sign);
    }
    let small = name.to_lowercase();
    let stem = small.split('.').next().unwrap_or_default().trim_end();
    let is_port = |port: &str| {
        let number = stem.strip_prefix(port).map(str::as_bytes);
        matches!(number, Some([b'1'..=b'9']))
    };
    if DEVICES.contains(&stem) || is_port("com") || is_port("lpt") {
        return Err(Problem::KeptByWindows);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use wrensmith_link::message::PathInProject;

    use super::{Problem, copies, folder, free, of, scene};

    fn path(path: &str) -> PathInProject {
        PathInProject::try_from(path.to_owned()).unwrap()
    }

    #[test]
    fn a_name_works_on_every_system_or_is_refused() {
        let taken = [path("assets/scenes/First.bsn")];
        let named = |folder, name| scene(folder, name, &taken);
        assert_eq!(
            named("scenes", " level 2 "),
            Ok(path("assets/scenes/level 2.bsn"))
        );
        assert_eq!(named("", "level.bsn"), Ok(path("assets/level.bsn")));
        assert_eq!(named("a\\b/", "level"), Ok(path("assets/a/b/level.bsn")));
        assert_eq!(named("scenes", "first"), Err(Problem::Taken));
        assert_eq!(named("scenes", ".bsn"), Err(Problem::Empty));
        for name in ["a/b", "a:b", "a#b", "a\"b", ".hidden", "end.", "a\nb"] {
            assert_eq!(named("", name), Err(Problem::Sign), "{name}");
        }
        for name in ["CON", "com1", "nul.level"] {
            assert_eq!(named("", name), Err(Problem::KeptByWindows), "{name}");
        }
        assert!(named("", "comet").is_ok() && named("", "com10").is_ok());
        for folder in ["..", "a/../b", "c:"] {
            assert_eq!(named(folder, "level"), Err(Problem::Folder), "{folder}");
        }
        assert_eq!(named("", &"a".repeat(81)), Err(Problem::TooLong));
    }

    #[test]
    fn a_free_name_counts_on() {
        let taken = [
            path("assets/scenes/first.bsn"),
            path("assets/scenes/first-2.bsn"),
        ];
        assert_eq!(free("scenes", "first", &taken), "first-3");
        assert_eq!(free("", "first", &taken), "first");
        assert_eq!((folder(&taken[0]), of(&taken[1])), ("scenes", "first-2"));
        assert_eq!(folder(&path("assets/a.bsn")), "");
    }

    /// Nobody knows what a slow disk has, and then the names of a copy still begin behind the scene itself.
    #[test]
    fn a_copy_never_gets_the_name_of_its_scene() {
        let first = path("assets/scenes/first.bsn");
        let second = path("assets/scenes/first-2.bsn");
        let names = |taken: &[_]| copies(&first, taken).unwrap();
        assert_eq!(names(&[])[0], second);
        assert_eq!(names(&[second])[0], path("assets/scenes/first-3.bsn"));
        let of_windows = path("assets/a:b.bsn");
        assert_eq!(copies(&of_windows, &[]), Err(Problem::Sign));
    }
}

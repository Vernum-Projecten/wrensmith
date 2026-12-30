// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};

use super::manifest::{BuildScript, Dependency, Manifest, Source};
use super::members::{self, MANIFEST, Member, Members};
use super::read::{self, FileProblem, FileProblemKind, LOCK, WRITTEN};
use super::version::{self, BevyInUse, Locked};
use crate::path::{ProjectPath, ProjectRoot};

/// What stands in a folder.
#[derive(Clone, Debug)]
pub struct Look {
    /// The folder.
    pub root: ProjectRoot,
    /// Whether it holds a game.
    pub found: Found,
    /// The code of the project that runs while Cargo builds it.
    pub code: LocalCode,
    /// The files that could not be read. What they say is missing from the rest.
    pub problems: Vec<FileProblem>,
    /// Whether the project has more packages than were looked at.
    pub incomplete: bool,
    /// The folders of its packages, from the folder of the project.
    pub(crate) packages: Vec<PathBuf>,
}

/// Whether a folder holds a game.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Found {
    /// There is no `Cargo.toml`.
    NoCargoProject,
    /// The `Cargo.toml` of the folder cannot be used.
    Broken(FileProblemKind),
    /// The folder belongs to a workspace that starts higher up. Offer to open that one.
    PartOf {
        /// The folder of the workspace.
        workspace: PathBuf,
    },
    /// It is a Cargo project without a game.
    NoGame(NoGame),
    /// One package is the game.
    Game(Game),
    /// More than one package can be the game, so ask the user.
    Several(Vec<Game>),
}

/// Why a Cargo project holds no game.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NoGame {
    /// No package uses Bevy.
    WithoutBevy,
    /// Packages use Bevy, and none of them makes a program. It is a library.
    WithoutProgram,
}

/// A package that uses Bevy and makes a program.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Game {
    /// The name of the package. It comes from the project, so only show it.
    pub name: String,
    /// Its `Cargo.toml`.
    pub manifest: ProjectPath,
    /// The names of its programs.
    pub programs: Vec<String>,
    /// The program that `cargo run` starts, when that is clear.
    pub default_program: Option<String>,
    /// The Bevy that it uses.
    pub bevy: BevyInUse,
}

/// The code of a project that runs on the computer while Cargo builds it.
///
/// The crates that the project downloads can have such code too. That is not in here.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct LocalCode {
    /// The build scripts, from the folder of the project.
    pub build_scripts: Vec<PathBuf>,
    /// The folders of packages that make macros.
    pub macros: Vec<PathBuf>,
    /// Folders outside the project whose packages it uses. They were not looked at.
    pub outside: Vec<PathBuf>,
}

pub(super) fn look(root: ProjectRoot) -> Look {
    let mut look = Look {
        found: Found::NoCargoProject,
        root,
        code: LocalCode::default(),
        problems: Vec::new(),
        incomplete: false,
        packages: Vec::new(),
    };
    let workspace = match read::toml(&look.root, Path::new(MANIFEST), WRITTEN) {
        Ok(Some(document)) => Manifest::new(document),
        Ok(None) => return look,
        Err(kind) => {
            look.found = Found::Broken(kind);
            return look;
        }
    };
    let members = members::find(&look.root, &workspace);
    look.code = local_code(&look.root, &members);
    look.incomplete = members.incomplete;
    look.packages = members.packages.keys().cloned().collect();
    look.found = match workspace_above(&look.root, &workspace) {
        Some(workspace) => Found::PartOf { workspace },
        None => choose(&look.root, &workspace, &members, &mut look.problems),
    };
    look.problems.extend(members.problems);
    look
}

fn choose(
    root: &ProjectRoot,
    workspace: &Manifest,
    members: &Members,
    problems: &mut Vec<FileProblem>,
) -> Found {
    let locked = match read::toml(root, Path::new("Cargo.lock"), LOCK) {
        Ok(lock) => lock.map_or_default(|lock| version::locked(&lock)),
        Err(kind) => {
            let file = "Cargo.lock".into();
            problems.push(FileProblem { file, kind });
            Vec::new()
        }
    };
    let mut without_program = false;
    let mut games = Vec::new();
    for (folder, member) in &members.packages {
        let Some(bevy) = bevy_of(folder, workspace, members, &locked) else {
            continue;
        };
        if !member.belongs {
            continue;
        }
        match game(root, folder, member, bevy) {
            Some(game) => games.push((folder.as_path(), game)),
            None => without_program = true,
        }
    }
    // `cargo run` takes the package of the folder itself, or else the default members.
    if let Some(place) = games
        .iter()
        .position(|(folder, _)| folder.as_os_str().is_empty())
    {
        return Found::Game(games.swap_remove(place).1);
    }
    let defaults = workspace.workspace_list("default-members");
    let is_default = |folder: &Path| defaults.iter().any(|one| Path::new(one) == folder);
    let mut chosen = games.iter().filter(|(folder, _)| is_default(folder));
    if let (Some((_, game)), None) = (chosen.next(), chosen.next()) {
        return Found::Game(game.clone());
    }
    let mut games: Vec<Game> = games.into_iter().map(|(_, game)| game).collect();
    match (games.pop(), games.is_empty()) {
        (Some(game), true) => Found::Game(game),
        (Some(game), false) => {
            games.push(game);
            Found::Several(games)
        }
        (None, _) if without_program => Found::NoGame(NoGame::WithoutProgram),
        (None, _) => Found::NoGame(NoGame::WithoutBevy),
    }
}

/// Finds the Bevy of a package, also when it comes through another package of the project.
fn bevy_of(
    folder: &Path,
    workspace: &Manifest,
    members: &Members,
    locked: &[Locked],
) -> Option<BevyInUse> {
    let mut seen = BTreeSet::new();
    let mut waiting = vec![folder.to_owned()];
    let mut all: Vec<Dependency> = Vec::new();
    while let Some(folder) = waiting.pop() {
        let Some(member) = members.packages.get(&folder) else {
            continue;
        };
        if !seen.insert(folder.clone()) {
            continue;
        }
        for dependency in member.manifest.dependencies(workspace) {
            if let Source::Folder(named) = &dependency.source {
                let from = if dependency.of_the_workspace {
                    Path::new("")
                } else {
                    &folder
                };
                waiting.extend(read::inside(from, named));
            }
            all.push(dependency);
        }
    }
    version::in_use(&all, &workspace.replacements(), locked)
}

fn game(root: &ProjectRoot, folder: &Path, member: &Member, bevy: BevyInUse) -> Option<Game> {
    let manifest = &member.manifest;
    let name = manifest.name()?;
    let programs = programs(root, folder, manifest, name);
    let default_program = manifest
        .default_program()
        .map(ToOwned::to_owned)
        .or_else(|| match programs.as_slice() {
            [one] => Some(one.clone()),
            _ => None,
        });
    (!programs.is_empty()).then_some(Game {
        name: name.to_owned(),
        manifest: root.resolve(folder.join(MANIFEST)).ok()?,
        programs,
        default_program,
        bevy,
    })
}

/// Follows <https://doc.rust-lang.org/cargo/reference/cargo-targets.html#target-auto-discovery>.
fn programs(root: &ProjectRoot, folder: &Path, manifest: &Manifest, name: &str) -> Vec<String> {
    let mut programs = manifest.listed_programs();
    if manifest.finds_programs() {
        if is_file(root, &folder.join("src/main.rs")) && programs.is_empty() {
            programs.push(name.to_owned());
        }
        let more = folder.join("src/bin");
        let entries = root.resolve(&more).ok();
        let entries = entries.and_then(|more| more.absolute().read_dir().ok());
        for entry in entries.into_iter().flatten().flatten() {
            let file = entry.path();
            let is_program = if file.is_dir() {
                file.join("main.rs").is_file()
            } else {
                file.extension() == Some(OsStr::new("rs"))
            };
            if let Some(stem) = file.file_stem().filter(|_| is_program) {
                programs.push(stem.to_string_lossy().into_owned());
            }
        }
    }
    programs.sort();
    programs.dedup();
    programs
}

fn is_file(root: &ProjectRoot, file: &Path) -> bool {
    root.resolve(file)
        .is_ok_and(|file| file.absolute().is_file())
}

fn local_code(root: &ProjectRoot, members: &Members) -> LocalCode {
    let mut code = LocalCode {
        outside: members.outside.clone(),
        ..LocalCode::default()
    };
    for (folder, member) in &members.packages {
        match member.manifest.build_script() {
            BuildScript::Off => {}
            BuildScript::Usual => {
                let file = folder.join("build.rs");
                // A link that leads out of the project is followed by Cargo, so it counts.
                if root.folder().join(&file).symlink_metadata().is_ok() {
                    code.build_scripts.push(file);
                }
            }
            BuildScript::Named(files) => {
                code.build_scripts
                    .extend(files.iter().map(|file| folder.join(file)));
            }
        }
        if member.manifest.is_macro() {
            code.macros.push(folder.clone());
        }
    }
    code
}

/// Finds the workspace that Cargo would use in place of this folder.
fn workspace_above(root: &ProjectRoot, manifest: &Manifest) -> Option<PathBuf> {
    if manifest.is_workspace() {
        return None;
    }
    if let Some(named) = manifest.named_workspace() {
        // It only names a folder for the user, so nothing in there is read.
        let mut folder = root.folder().to_owned();
        for part in named.components() {
            match part {
                Component::ParentDir => drop(folder.pop()),
                Component::CurDir => {}
                part => folder.push(part),
            }
        }
        return Some(crate::readable(&folder).into_owned());
    }
    root.folder().ancestors().skip(1).find_map(|above| {
        let text = read::text_at(&above.join(MANIFEST), WRITTEN).ok()??;
        let manifest = Manifest::new(read::parse(&text).ok()?);
        let folder = root.folder().strip_prefix(above).ok()?;
        let listed = |name| {
            manifest
                .workspace_list(name)
                .iter()
                .any(|one| folder.starts_with(Path::new(one)))
        };
        let is_excluded = listed("exclude") && !listed("members");
        (manifest.is_workspace() && !is_excluded).then(|| crate::readable(above).into_owned())
    })
}

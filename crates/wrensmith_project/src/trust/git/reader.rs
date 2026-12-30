// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};

use gix_config::File;
use gix_config::file::{Metadata, init};

use super::super::origin::{Origin, Remote, shown};
use super::super::programs::{ProgramSetting, SettingKind, beside};
use super::super::question::OwnFolders;
use super::Repository;
use super::kind::kind_for_git;
use crate::look::budget::Budget;
use crate::look::read::{self, FileProblemKind, WRITTEN};
use crate::nearby::leads_to_another_computer;
use crate::path::ProjectRoot;
use crate::{Foreign, readable};

/// The parts of a repository that hold thousands of files and no other repository.
const PARTS: [&str; 7] = [
    "objects",
    "refs",
    "logs",
    "hooks",
    "info",
    "worktrees",
    "lfs",
];

/// Why a file or folder was read. One can be read for more than one reason.
#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
enum What {
    Repository,
    Settings,
    Modules,
    Submodule,
}

/// Reads one repository with its submodules.
///
/// Everything has to stay in its folder. The exception is a repository elsewhere that says itself
/// that this folder belongs to it.
pub(super) struct Reader<'a> {
    root: &'a ProjectRoot,
    /// The project, or a folder above it.
    folder: &'a Path,
    own: &'a OwnFolders,
    budget: &'a Budget<'a>,
    /// Folders elsewhere that belong to this repository.
    belongs: Vec<PathBuf>,
    /// Working folders whose list of submodules has to be read.
    trees: Vec<PathBuf>,
    /// Folders that hold the repositories of submodules.
    modules: Vec<PathBuf>,
    /// What was read already, by its real path.
    seen: BTreeSet<(What, PathBuf)>,
    programs: Vec<ProgramSetting>,
    outside: Vec<(PathBuf, String)>,
}

impl<'a> Reader<'a> {
    pub(super) fn new(
        root: &'a ProjectRoot,
        folder: &'a Path,
        own: &'a OwnFolders,
        budget: &'a Budget<'a>,
    ) -> Self {
        Self {
            root,
            folder,
            own,
            budget,
            belongs: Vec::new(),
            trees: Vec::new(),
            modules: Vec::new(),
            seen: BTreeSet::new(),
            programs: Vec::new(),
            outside: Vec::new(),
        }
    }

    /// Reads the submodules too, because Git works in them for a command in the project.
    pub(super) fn finish(mut self, origin: Origin) -> Repository {
        loop {
            // The working folders come first, because only they tell where a relative hook lies.
            if let Some(tree) = self.trees.pop() {
                self.submodules_of(&tree);
            } else if let Some(folder) = self.modules.pop() {
                self.repositories_in(folder);
            } else {
                break;
            }
        }
        Repository {
            origin,
            programs: self.programs,
            outside: self.outside,
        }
    }

    fn label(&self, path: &Path) -> PathBuf {
        let short = path.strip_prefix(self.folder).unwrap_or(path);
        readable(short).into_owned()
    }

    /// Notes something that we do not know, so it can start a program.
    fn unknown(&mut self, path: &Path) {
        let file = self.label(path).into();
        self.programs.push(ProgramSetting {
            file,
            key: Foreign::default(),
            value: Foreign::default(),
            kind: SettingKind::Unreadable,
        });
    }

    /// Says whether a path lies in this repository, also where that is somewhere else.
    fn is_ours(&self, path: &Path) -> bool {
        path.starts_with(self.folder) || self.belongs.iter().any(|place| path.starts_with(place))
    }

    /// Returns where a path really is, or nothing when it leaves the folder or cannot be read.
    fn real(&self, path: &Path) -> Option<PathBuf> {
        if path.starts_with(self.root.folder()) {
            return Some(self.root.resolve(path).ok()?.absolute().to_owned());
        }
        if leads_to_another_computer(self.folder, path) {
            return None;
        }
        path.canonicalize().ok()
    }

    fn text(&self, path: &Path) -> Result<Option<String>, FileProblemKind> {
        if path.starts_with(self.root.folder()) {
            read::text(self.root, path, WRITTEN)
        } else {
            read::text_above(self.folder, path, WRITTEN)
        }
    }

    /// Returns the path that a file of Git names, seen from the folder that really holds the file.
    ///
    /// The system follows a link before it goes up with `..`, so the text alone does not tell it.
    fn named(&self, file: &Path, named: &Path) -> Option<PathBuf> {
        if named.as_os_str().is_empty() {
            return None;
        }
        let mut path = self.real(file)?.parent()?.to_owned();
        for part in named.components() {
            match part {
                Component::CurDir => {}
                Component::ParentDir => {
                    path = self.real(&path)?;
                    path.pop();
                }
                part => path.push(part),
            }
        }
        Some(path)
    }

    /// Reads a file that names a folder, such as `.git` in a worktree.
    fn pointer(&self, file: &Path, start: &str) -> Option<PathBuf> {
        let text = self.text(file).ok()??;
        let named = text.trim_end_matches(['\n', '\r']).strip_prefix(start)?;
        self.named(file, Path::new(named.trim_start()))
    }

    /// Says whether a repository elsewhere names the folder that `git` stands in.
    ///
    /// Any project can name the repository of somebody else, and only a real one names it back:
    /// a worktree with its file `gitdir`, and a submodule with `core.worktree`.
    /// <https://git-scm.com/docs/gitrepository-layout>
    fn names_us(&self, place: &Path, git: &Path) -> bool {
        let is = |named: Option<PathBuf>, ours: Option<&Path>| {
            let named = named.and_then(|named| self.real(&named));
            named.is_some() && named == ours.and_then(|ours| self.real(ours))
        };
        if is(self.pointer(&place.join("gitdir"), ""), Some(git)) {
            return true;
        }
        let config = place.join("config");
        let text = self.text(&config).ok().flatten();
        let tree = text
            .and_then(|text| parse(&text))
            .and_then(|file| file.section("core", None).ok()?.body().value("worktree"));
        tree.is_some_and(|tree| {
            let tree = self.named(&config, Path::new(&tree.to_string()));
            is(tree, git.parent())
        })
    }

    /// Reads what `.git` stands for: a folder, or a file that names one.
    pub(super) fn repository(&mut self, git: &Path) -> Origin {
        let is_folder = |place: &Path| self.real(place).is_some_and(|real| real.is_dir());
        let place = if is_folder(git) {
            Some(git.to_owned())
        } else {
            self.pointer(git, "gitdir:")
                .filter(|place| is_folder(place))
                .filter(|place| self.is_ours(place) || self.names_us(place, git))
        };
        let Some(place) = place else {
            self.unknown(git);
            return Origin::Unknown;
        };
        if !self.is_ours(&place) {
            self.belongs.push(place.clone());
        }
        let tree = git.parent();
        if let Some(tree) = tree {
            self.trees.push(tree.to_owned());
        }
        self.inside_of_git(&place, tree)
    }

    /// Reads a folder that looks like the inside of `.git`. `tree` is its working folder.
    pub(super) fn inside_of_git(&mut self, place: &Path, tree: Option<&Path>) -> Origin {
        let is_new = self
            .real(place)
            .is_none_or(|real| self.seen.insert((What::Repository, real)));
        if !is_new {
            return Origin::Unknown;
        }
        // The settings and hooks of a worktree stand in the repository that it belongs to.
        let shared = place.join("commondir");
        let common = if shared.symlink_metadata().is_ok() {
            self.pointer(&shared, "").filter(|common| {
                self.is_ours(common)
                    || self
                        .real(place)
                        .is_some_and(|real| real.starts_with(common))
            })
        } else {
            Some(place.to_owned())
        };
        let Some(common) = common else {
            self.unknown(&shared);
            return Origin::Unknown;
        };
        if !self.is_ours(&common) {
            self.belongs.push(common.clone());
        }
        self.hooks(&common.join("hooks"));
        let mut remotes = Vec::new();
        let is_known = self.settings(&common.join("config"), tree, &mut remotes);
        // Git reads it only with `extensions.worktreeConfig`, which can come later.
        for folder in [&*common, place] {
            let file = folder.join("config.worktree");
            if file.symlink_metadata().is_ok() {
                self.settings(&file, tree, &mut remotes);
            }
            self.modules.push(folder.join("modules"));
        }
        if is_known {
            Origin::Git(remotes)
        } else {
            Origin::Unknown
        }
    }

    /// Reads the repositories of submodules. The name of a submodule can be anything, and can have
    /// folders of its own.
    fn repositories_in(&mut self, start: PathBuf) {
        if start.symlink_metadata().is_err() {
            return;
        }
        let mut waiting = vec![(start, false)];
        while let Some((folder, is_part)) = waiting.pop() {
            let has = |name: &str| {
                let file = folder.join(name);
                file.symlink_metadata().is_ok() && !file.is_dir()
            };
            // The folder `logs` of a repository has a file `HEAD` too.
            let is_repository = if is_part {
                has("config") && has("HEAD")
            } else {
                has("config") || has("HEAD")
            };
            if is_repository {
                self.inside_of_git(&folder, None);
            }
            if is_part && !is_repository {
                continue;
            }
            let real = self.real(&folder);
            let entries = real.as_ref().and_then(|real| real.read_dir().ok());
            let (Some(real), Some(entries)) = (real, entries) else {
                self.unknown(&folder);
                continue;
            };
            // A folder can lead back to one above it.
            if !self.seen.insert((What::Modules, real)) {
                continue;
            }
            for entry in entries.flatten() {
                if !self.budget.step() {
                    return self.unknown(&folder);
                }
                let name = entry.file_name();
                let path = folder.join(&name);
                let leads_on = entry.file_type().is_ok_and(|kind| {
                    kind.is_dir()
                        || kind.is_symlink() && self.real(&path).is_none_or(|real| real.is_dir())
                });
                if leads_on && !(is_repository && name == "modules") {
                    let is_part = is_repository && PARTS.iter().any(|part| name == *part);
                    waiting.push((path, is_part));
                }
            }
        }
    }

    /// Reads the submodules that a working folder lists. The repository of one lies in its own folder
    /// or where the file `.git` there says.
    fn submodules_of(&mut self, tree: &Path) {
        let list = tree.join(".gitmodules");
        let text = match self.text(&list) {
            Ok(None) => return,
            Ok(Some(text)) => text,
            Err(_problem) => return self.unknown(&list),
        };
        let Some(file) = parse(&text) else {
            return self.unknown(&list);
        };
        for section in file.sections() {
            for (key, path) in section.body() {
                if !self.budget.step() {
                    return self.unknown(&list);
                }
                if !key.eq_ignore_ascii_case("path") {
                    continue;
                }
                let git = beside(&list, 1, &path.to_string()).map(|folder| folder.join(".git"));
                if let Some(git) = git.filter(|git| self.is_ours(git) && *git != tree.join(".git"))
                    && git.symlink_metadata().is_ok()
                    && self.seen.insert((What::Submodule, git.clone()))
                {
                    self.repository(&git);
                }
            }
        }
    }

    /// Reads a settings file with all files that it includes, and says whether it can be read.
    fn settings(&mut self, config: &Path, tree: Option<&Path>, remotes: &mut Vec<Remote>) -> bool {
        let mut waiting = vec![config.to_owned()];
        let mut is_known = true;
        while let Some(path) = waiting.pop() {
            let is_first = path == config;
            // Git passes over a missing file that another one includes.
            let text = match self.text(&path) {
                Ok(None) if !is_first => continue,
                Ok(Some(text)) if self.budget.step() => Some(text),
                Ok(_) | Err(_) => None,
            };
            let Some((text, file)) = text.and_then(|text| parse(&text).map(|file| (text, file)))
            else {
                self.unknown(&path);
                is_known &= !is_first;
                continue;
            };
            let real = self.real(&path);
            if real.is_some_and(|real| !self.seen.insert((What::Settings, real))) {
                continue;
            }
            let may_show = self.is_ours(&path);
            for section in file.sections() {
                let header = section.header();
                let name = header.name().to_string().to_ascii_lowercase();
                let part = header.subsection_name().map(ToString::to_string);
                for (key, value) in section.body() {
                    if !self.budget.step() {
                        self.unknown(&path);
                        return false;
                    }
                    let setting = Setting {
                        section: &name,
                        part: part.as_deref(),
                        key,
                        value: value.to_string(),
                    };
                    if setting.is("include", "path") || setting.is("includeif", "path") {
                        match self.included(&path, &setting.value) {
                            Some(file) => waiting.push(file),
                            None => self.unknown(&path),
                        }
                    }
                    if may_show {
                        self.take(&path, tree, setting, remotes);
                    }
                }
            }
            if !may_show {
                let label = self.label(&path);
                self.outside.push((label, text));
            }
        }
        is_known
    }

    fn take(
        &mut self,
        file: &Path,
        tree: Option<&Path>,
        setting: Setting<'_>,
        remotes: &mut Vec<Remote>,
    ) {
        if setting.is("remote", "url") {
            remotes.push(Remote {
                name: setting.part.unwrap_or_default().to_owned().into(),
                address: shown(&setting.value).into(),
            });
        }
        // Git sees the folder for hooks from the working folder, and it can come with a pull.
        if setting.is("core", "hookspath")
            && let Some(hooks) = tree.and_then(|tree| beside(&tree.join(".git"), 1, &setting.value))
            && self.is_ours(&hooks)
        {
            self.hooks(&hooks);
        }
        let key = setting.key.to_ascii_lowercase();
        let kind = kind_for_git(setting.section, setting.part, &key, &setting.value);
        let Some(kind) = kind else {
            return;
        };
        let part = setting.part.map_or_default(|part| format!("{part}."));
        let file = self.label(file).into();
        self.programs.push(ProgramSetting {
            file,
            key: format!("{}.{part}{}", setting.section, setting.key).into(),
            value: setting.value.into(),
            kind,
        });
    }

    /// Finds a file that the settings include.
    ///
    /// <https://git-scm.com/docs/git-config#_includes>
    fn included(&self, file: &Path, named: &str) -> Option<PathBuf> {
        let from_home = named.strip_prefix("~/");
        if let Some(rest) = from_home {
            return Some(self.own.home.as_ref()?.join(rest));
        }
        // The home folder of another user, or the folder where Git is installed.
        if named.starts_with('~') || named.starts_with("%(") {
            return None;
        }
        self.named(file, Path::new(named))
    }

    /// Lists what Git runs from the folder for hooks. The examples of Git end in `.sample`.
    fn hooks(&mut self, folder: &Path) {
        if folder.symlink_metadata().is_err() {
            return;
        }
        let entries = self.real(folder).and_then(|real| real.read_dir().ok());
        let Some(entries) = entries else {
            return self.unknown(folder);
        };
        for entry in entries.flatten() {
            if !self.budget.step() {
                return self.unknown(folder);
            }
            let hook = folder.join(entry.file_name());
            if entry.file_type().is_ok_and(|kind| !kind.is_dir())
                && hook.extension() != Some(OsStr::new("sample"))
            {
                let file = self.label(&hook).into();
                self.programs.push(ProgramSetting {
                    file,
                    key: Foreign::default(),
                    value: Foreign::default(),
                    kind: SettingKind::Program,
                });
            }
        }
    }
}

/// One setting. The section is in small letters.
struct Setting<'a> {
    section: &'a str,
    part: Option<&'a str>,
    key: String,
    value: String,
}

impl Setting<'_> {
    fn is(&self, section: &str, key: &str) -> bool {
        self.section == section && self.key.eq_ignore_ascii_case(key)
    }
}

fn parse(text: &str) -> Option<File> {
    // NOTE: `gix-config` 0.63; this form reads no other file and starts no program.
    let options = init::Options::default();
    File::from_bytes_no_includes(text.as_bytes(), Metadata::api(), options).ok()
}

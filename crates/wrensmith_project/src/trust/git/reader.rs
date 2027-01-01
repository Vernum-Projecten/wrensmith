// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::io;
use std::path::{Component, Path, PathBuf};

use gix_config::File;
use gix_config::file::{Metadata, init};

use super::super::origin::{Origin, Remote, shown};
use super::super::programs::{ProgramSetting, SettingKind, beside};
use super::super::question::OwnFolders;
use super::kind::kind_for_git;
use super::place::{GitPlace, GitTree, Value, is_head, is_on, last};
use crate::Foreign;
use crate::look::budget::Budget;
use crate::look::read::{self, FileProblemKind, WRITTEN};
use wrensmith_place::ProjectRoot;
use wrensmith_place::leads_to_another_computer;
use wrensmith_place::{is_clear, readable};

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

/// More hooks than Git has, by far. A folder with more files is for something else, and reading all of them
/// before each command would take long. The window names this number too.
const MOST_HOOKS: usize = 100;

/// Why a file or folder was read. One can be read for more than one reason.
#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
enum What {
    Repository,
    Settings,
    Modules,
    Submodule,
}

/// What came of reading one repository.
pub(super) struct Read {
    pub(super) origin: Origin,
    pub(super) place: Option<GitPlace>,
    /// Whether Git takes this for no repository and looks further up.
    pub(super) git_goes_on: bool,
}

impl Read {
    /// For something that Git may take, and that we cannot read.
    const UNKNOWN: Self = Self {
        origin: Origin::Unknown,
        place: None,
        git_goes_on: false,
    };
}

/// Reads one repository with its submodules.
///
/// Everything has to stay in its folder. The exception is a repository elsewhere that says itself
/// that this folder belongs to it.
pub(super) struct Reader<'a> {
    root: &'a ProjectRoot,
    /// The project, or a folder above it.
    folder: &'a Path,
    /// The folder where Git would run.
    asked: &'a Path,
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
    outside: Vec<(PathBuf, Vec<u8>)>,
}

impl<'a> Reader<'a> {
    pub(super) fn new(
        root: &'a ProjectRoot,
        folder: &'a Path,
        asked: &'a Path,
        own: &'a OwnFolders,
        budget: &'a Budget<'a>,
    ) -> Self {
        Self {
            root,
            folder,
            asked,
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
    pub(super) fn finish(mut self) -> (Vec<ProgramSetting>, Vec<(PathBuf, Vec<u8>)>) {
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
        (self.programs, self.outside)
    }

    fn label(&self, path: &Path) -> PathBuf {
        let short = path.strip_prefix(self.folder).unwrap_or(path);
        readable(short).into_owned()
    }

    /// Says whether a link on the way leads to another computer. Ask it before everything that follows a link.
    /// Windows can sign the person in there, long before they trust anything.
    fn is_far(&self, path: &Path) -> bool {
        leads_to_another_computer(self.folder, path)
    }

    /// Notes something that we do not know, so it can start a program.
    fn unknown(&mut self, path: &Path) {
        // From then on nothing is read, so it says nothing about this file.
        let kind = if self.budget.is_spent() {
            SettingKind::NotReached
        } else {
            SettingKind::Unreadable
        };
        self.nobody_knows(path, kind);
    }

    fn nobody_knows(&mut self, path: &Path, kind: SettingKind) {
        let file = self.label(path).into();
        self.programs.push(ProgramSetting {
            file,
            key: Foreign::default(),
            value: Foreign::default(),
            kind,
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
        if self.is_far(path) {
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

    /// Returns the path that a file of Git names, seen from the folder where that file stands. When the
    /// file is a link, that is the folder of the link.
    ///
    /// macOS and Linux follow a link before they go up with `..`, and Windows works out the text first:
    /// <https://doc.rust-lang.org/std/path/fn.absolute.html>. Git also asks for the real path in some
    /// places. So on Windows nothing comes back when the two ways lead to different places.
    fn named(&self, file: &Path, named: &Path) -> Option<PathBuf> {
        if named.as_os_str().is_empty() || !is_clear(named) {
            return None;
        }
        let mut path = self.real(file.parent()?)?;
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
        let goes_up = named.components().any(|part| part == Component::ParentDir);
        if cfg!(windows) && goes_up && self.real(&self.by_text(file, named)?) != self.real(&path) {
            return None;
        }
        Some(path)
    }

    /// Returns the path that Windows makes of a name before it looks at the disk.
    fn by_text(&self, file: &Path, named: &Path) -> Option<PathBuf> {
        // In the form with `\\?\` Windows would work out nothing.
        let path = std::path::absolute(readable(file.parent()?).join(named)).ok()?;
        let inside = path.strip_prefix(readable(self.folder));
        let inside = inside.map(|inside| self.folder.join(inside));
        Some(inside.unwrap_or(path))
    }

    /// Reads a file that names a folder, such as `.git` in a worktree.
    fn pointer(&self, file: &Path, start: &str) -> Option<PathBuf> {
        // Every sign counts here, also a space at the start of a name.
        let text = read::exact(self.root, self.folder, file, WRITTEN).ok()??;
        let named = text.trim_end_matches(['\n', '\r']).strip_prefix(start)?;
        self.named(file, Path::new(named))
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
        let tree = self.last(&config, "core", "worktree").flatten();
        tree.is_some_and(|tree| is(self.named(&config, Path::new(&tree)), git.parent()))
    }

    /// Returns the last value of a setting in one file, without the files that it includes.
    fn last(&self, config: &Path, section: &str, key: &str) -> Option<Value> {
        let text = self.text(config).ok()??;
        last(&parse(&text)?, section, key)
    }

    /// Says whether Git takes a folder for a repository. Otherwise it looks further up.
    fn is_repository(&self, place: &Path, common: &Path) -> bool {
        let head = place.join("HEAD");
        let is_head = head.read_link().map_or_else(
            |_no_link| {
                let text = read::exact(self.root, self.folder, &head, WRITTEN);
                text.ok().flatten().is_some_and(|text| is_head(&text))
            },
            |link| link.starts_with("refs"),
        );
        // A folder that nobody may enter does not count.
        let may_enter = |name: &str| common.join(name).join(".").metadata().is_ok();
        is_head && may_enter("objects") && may_enter("refs")
    }

    /// Returns the folders where Git can work with this repository. It sees a relative folder for hooks from there.
    ///
    /// A working folder in the settings counts when Git runs inside it, and otherwise Git stays where it is.
    /// It also does so without a working folder, and some of its commands go into the repository then.
    /// <https://github.com/git/git/blob/v2.98.0/setup.c>
    fn works_in(&mut self, place: &Path, common: &Path, tree: Option<&Path>) -> Vec<PathBuf> {
        if let (GitTree::At(_), Some(tree)) = (self.tree(place, common, tree), tree) {
            return vec![tree.to_owned()];
        }
        let mut folders = vec![self.asked.to_owned(), place.to_owned()];
        folders.extend(tree.map(Path::to_owned));
        for file in [common.join("config"), place.join("config.worktree")] {
            let Some(Some(named)) = self.last(&file, "core", "worktree") else {
                continue;
            };
            // Git sees it from the repository, whichever file says it.
            match self.named(&place.join("config"), Path::new(&named)) {
                Some(folder) => folders.push(folder),
                None => self.unknown(&file),
            }
        }
        folders
    }

    /// Says which working folder Git finds for this repository.
    fn tree(&self, place: &Path, common: &Path, tree: Option<&Path>) -> GitTree {
        let Some(tree) = tree else {
            return GitTree::None;
        };
        let config = common.join("config");
        // NOTE: no page says it; Git 2.54 passes over both settings when there is no version.
        if self
            .last(&config, "core", "repositoryformatversion")
            .is_none()
        {
            return GitTree::At(readable(tree).into_owned());
        }
        let mut files = Vec::new();
        // A worktree does not take these two from the settings of the whole repository. For Git it is
        // one when this file is there, also when that names the same folder.
        if place.join("commondir").symlink_metadata().is_err() {
            files.push(config.clone());
        }
        if is_on(self.last(&config, "extensions", "worktreeConfig").as_ref()) {
            files.push(place.join("config.worktree"));
        }
        let last = |key| {
            let mut files = files.iter().rev();
            files.find_map(|file| self.last(file, "core", key))
        };
        if last("worktree").is_some() || is_on(last("bare").as_ref()) {
            GitTree::InItsSettings
        } else {
            GitTree::At(readable(tree).into_owned())
        }
    }

    /// Reads what `.git` stands for: a folder, or a file that names one.
    pub(super) fn repository(&mut self, git: &Path) -> Read {
        let is_folder = |place: &Path| self.real(place).is_some_and(|real| real.is_dir());
        let is_file = !is_folder(git);
        let place = if is_file {
            self.pointer(git, "gitdir: ")
                .filter(|place| is_folder(place))
                .filter(|place| self.is_ours(place) || self.names_us(place, git))
        } else {
            Some(git.to_owned())
        };
        let Some(place) = place else {
            self.unknown(git);
            return Read::UNKNOWN;
        };
        if !self.is_ours(&place) {
            self.belongs.push(place.clone());
        }
        let tree = git.parent();
        if let Some(tree) = tree {
            self.trees.push(tree.to_owned());
        }
        let read = self.inside_of_git(&place, tree);
        if is_file && read.git_goes_on {
            // Git ends with an error here, and never looks further up.
            self.unknown(git);
            return Read::UNKNOWN;
        }
        read
    }

    /// Reads a folder that looks like the inside of `.git`. `tree` is its working folder.
    pub(super) fn inside_of_git(&mut self, place: &Path, tree: Option<&Path>) -> Read {
        let is_new = self
            .real(place)
            .is_none_or(|real| self.seen.insert((What::Repository, real)));
        if !is_new {
            return Read::UNKNOWN;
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
        let Some(common) = common.filter(|common| !self.is_far(common)) else {
            self.unknown(&shared);
            return Read::UNKNOWN;
        };
        if !self.is_ours(&common) {
            self.belongs.push(common.clone());
        }
        // Git goes into both to see whether this is a repository.
        for part in ["objects", "refs"].map(|name| common.join(name)) {
            if self.is_far(&part) {
                self.unknown(&part);
                return Read::UNKNOWN;
            }
        }
        self.hooks(&common.join("hooks"));
        let works_in = self.works_in(place, &common, tree);
        self.hooks_of_the_user(&works_in);
        let mut remotes = Vec::new();
        let is_known = self.settings(&common.join("config"), &works_in, &mut remotes);
        // Git reads it only with `extensions.worktreeConfig`, which can come later.
        for folder in [&*common, place] {
            let file = folder.join("config.worktree");
            if file.symlink_metadata().is_ok() {
                self.settings(&file, &works_in, &mut remotes);
            }
            self.modules.push(folder.join("modules"));
        }
        let is_repository = self.is_repository(place, &common);
        Read {
            origin: if is_known {
                Origin::Git(remotes)
            } else {
                Origin::Unknown
            },
            place: is_repository.then(|| GitPlace {
                folder: readable(place).into_owned(),
                tree: self.tree(place, &common, tree),
                common: readable(&common).into_owned(),
            }),
            git_goes_on: !is_repository,
        }
    }

    /// Reads the settings that the user has for every project, only for their folder for hooks. The
    /// rest of them is known to the user, and a change there is no change in the project.
    fn hooks_of_the_user(&mut self, works_in: &[PathBuf]) {
        let mut waiting = self.own.git.clone();
        let mut seen = BTreeSet::new();
        while let Some(path) = waiting.pop() {
            let text = match self.text(&path) {
                Ok(None) => continue,
                Ok(Some(text)) if self.budget.step() => Some(text),
                Ok(Some(_)) | Err(_) => None,
            };
            let Some(file) = text.and_then(|text| parse(&text)) else {
                self.unknown(&path);
                continue;
            };
            if !seen.insert(path.clone()) {
                continue;
            }
            for (section, key, value) in all(&file) {
                if !self.budget.step() {
                    return self.unknown(&path);
                }
                if section == "core" && key.eq_ignore_ascii_case("hookspath") {
                    // The user knows where their own setting leads.
                    let _is_known = self.hooks_elsewhere(&path, works_in, &value, Whose::User);
                } else if section.starts_with("include") && key.eq_ignore_ascii_case("path") {
                    match self.included(&path, &value) {
                        Some(file) => waiting.push(file),
                        None => self.unknown(&path),
                    }
                }
            }
        }
    }

    /// Lists the hooks in a folder that a setting names, when it lies in the project, where it can come with a
    /// pull. Returns whether the setting leads somewhere else. Git sees the folder from one of `works_in`.
    fn hooks_elsewhere(
        &mut self,
        setting: &Path,
        works_in: &[PathBuf],
        named: &str,
        said_by: Whose,
    ) -> bool {
        // NOTE: `git_config_pathname` of Git 2.54 and 2.56 takes this word off. An older Git reads the whole
        // value as a name, which Windows allows for no folder.
        let optional = named.strip_prefix(":(optional)");
        let whole = (optional.is_none() || !cfg!(windows)).then_some(named);
        let mut leads_out = false;
        for named in [whole, optional].into_iter().flatten() {
            if named.is_empty() {
                continue;
            }
            let goes_up = Path::new(named)
                .components()
                .any(|part| part == Component::ParentDir);
            if named.starts_with("%(prefix)/") && !goes_up {
                // The folder where Git is installed lies in no project.
                leads_out = true;
                continue;
            }
            for from in works_in {
                match self.included(&from.join(".git"), named) {
                    Some(folder)
                        if self.is_ours(&folder)
                            || self.real(&folder).is_some_and(|real| self.is_ours(&real)) =>
                    {
                        self.hooks(&folder);
                    }
                    Some(folder) => {
                        leads_out = true;
                        if said_by == Whose::Project {
                            self.hooks_outside(&folder);
                        }
                    }
                    None => self.unknown(setting),
                }
            }
        }
        leads_out
    }

    /// Takes what Git can run in a folder outside the repository, to notice a change. It is not shown, because
    /// nobody asked us to look there. Another project can fill that folder.
    fn hooks_outside(&mut self, folder: &Path) {
        if self.is_far(folder) {
            return self.unknown(folder);
        }
        let entries = match folder.read_dir() {
            Ok(entries) => entries,
            // Git passes over it too.
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                ) =>
            {
                return;
            }
            Err(_) => return self.unknown(folder),
        };
        let mut count = 0_usize;
        for entry in entries {
            count = count.saturating_add(1);
            let Ok(entry) = entry else {
                return self.unknown(folder);
            };
            if count > MOST_HOOKS {
                return self.nobody_knows(folder, SettingKind::TooMany);
            }
            if !self.budget.step() {
                return self.unknown(folder);
            }
            let hook = entry.path();
            if hook.extension() == Some(OsStr::new("sample")) {
                continue;
            }
            if self.is_far(&hook) {
                return self.unknown(folder);
            }
            if hook.is_dir() {
                continue;
            }
            match read::bytes_above(self.folder, &hook, WRITTEN) {
                Ok(Some(mut program)) => {
                    // Git runs only what may run.
                    program.push(u8::from(may_run(&hook)));
                    self.outside.push((hook, program));
                }
                // A link that leads nowhere.
                Ok(None) => {}
                Err(_) => return self.unknown(folder),
            }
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
            if self.is_far(&folder) {
                self.unknown(&folder);
                continue;
            }
            let has = |name: &str| {
                let file = folder.join(name);
                file.symlink_metadata().is_ok() && (self.is_far(&file) || !file.is_dir())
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
        // After a merge the file can have the versions of both sides.
        let file = parse(&text).or_else(|| parse(&both_sides(&text)?));
        let Some(file) = file else {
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
                let Some(folder) = beside(&list, 1, &path.to_string()) else {
                    self.unknown(&list);
                    continue;
                };
                let git = folder.join(".git");
                if !self.is_ours(&git) || git == tree.join(".git") {
                    continue;
                }
                if self.is_far(&git) {
                    self.unknown(&git);
                    continue;
                }
                if git.symlink_metadata().is_ok()
                    && self.seen.insert((What::Submodule, git.clone()))
                {
                    self.repository(&git);
                }
            }
        }
    }

    /// Reads a settings file with all files that it includes, and says whether it can be read.
    fn settings(&mut self, config: &Path, works_in: &[PathBuf], remotes: &mut Vec<Remote>) -> bool {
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
                    let mut leads_out = false;
                    if setting.is("include", "path") || setting.is("includeif", "path") {
                        match self.included(&path, &setting.value) {
                            Some(file) => {
                                leads_out = !self.is_ours(&file);
                                waiting.push(file);
                            }
                            None => self.unknown(&path),
                        }
                    }
                    if setting.is("core", "hookspath") {
                        leads_out =
                            self.hooks_elsewhere(&path, works_in, &setting.value, Whose::Project);
                    }
                    if may_show {
                        self.take(&path, setting, leads_out, remotes);
                    }
                }
            }
            if !may_show {
                let label = self.label(&path);
                self.outside.push((label, text.into_bytes()));
            }
        }
        is_known
    }

    fn take(
        &mut self,
        file: &Path,
        setting: Setting<'_>,
        leads_out: bool,
        remotes: &mut Vec<Remote>,
    ) {
        if setting.is("remote", "url") {
            remotes.push(Remote {
                name: setting.part.unwrap_or_default().to_owned().into(),
                address: shown(&setting.value).into(),
            });
        }
        let key = setting.key.to_ascii_lowercase();
        let kind = kind_for_git(setting.section, setting.part, &key, &setting.value);
        let Some(kind) = kind else {
            return;
        };
        let kind = if leads_out {
            SettingKind::Outside
        } else {
            kind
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

    /// Finds a file or folder that a setting names, seen from the folder of `file`.
    ///
    /// <https://git-scm.com/docs/git-config#_includes>
    fn included(&self, file: &Path, named: &str) -> Option<PathBuf> {
        let from_home = named.strip_prefix("~/");
        if let Some(rest) = from_home {
            let home = self.own.home.as_ref()?;
            return self.named(&home.join(".gitconfig"), Path::new(rest));
        }
        // The home folder of another user, or the folder where Git is installed.
        if named.starts_with('~') || named.starts_with("%(") {
            return None;
        }
        self.named(file, Path::new(named))
    }

    /// Lists what Git runs from the folder for hooks. The examples of Git end in `.sample`.
    fn hooks(&mut self, folder: &Path) {
        if self.is_far(folder) {
            return self.unknown(folder);
        }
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

/// Whose setting names a folder for hooks. The user knows where their own one leads.
#[derive(Clone, Copy, Eq, PartialEq)]
enum Whose {
    Project,
    User,
}

#[cfg(unix)]
fn may_run(file: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    file.metadata()
        .is_ok_and(|found| found.permissions().mode() & 0o111 != 0)
}

/// Windows has no such right, and Git asks for none there.
#[cfg(windows)]
const fn may_run(_: &Path) -> bool {
    true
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

/// Lists every setting as section, name and value. The section is in small letters.
fn all(file: &File) -> impl Iterator<Item = (String, String, String)> {
    file.sections().flat_map(|part| {
        let section = part.header().name().to_string().to_ascii_lowercase();
        let values = part.body().into_iter();
        values.map(move |(key, value)| (section.clone(), key, value.to_string()))
    })
}

/// Takes the marks of a conflict out of a settings file, so that what both sides name is there.
///
/// Nothing comes back when a mark could be a part of something else, because nobody knows then what the file
/// names: a line that goes on in the next one with a `\` at its end, a line end in the middle of a mark,
/// or a setting before the first section.
/// <https://git-scm.com/docs/gitmergeconflicts#markers>
#[must_use]
pub fn both_sides(text: &str) -> Option<String> {
    let is_mark = |line: &str| {
        let sides = ["<<<<<<< ", "||||||| ", ">>>>>>> "];
        line == "=======" || line == "|||||||" || sides.iter().any(|side| line.starts_with(side))
    };
    let mut both = String::new();
    let (mut goes_on, mut has_section) = (false, false);
    for line in text.lines() {
        if is_mark(line) {
            if goes_on || line.contains('\r') {
                return None;
            }
            continue;
        }
        let start = line.trim_start();
        has_section |= start.starts_with('[');
        if !has_section && !start.is_empty() && !start.starts_with(['#', ';']) {
            return None;
        }
        goes_on = line.ends_with('\\');
        both.push_str(line);
        both.push('\n');
    }
    Some(both)
}

/// Reads a settings file of Git. One with a zero is not read, because Git ends a value there.
pub(super) fn parse(text: &str) -> Option<File> {
    if text.contains('\0') {
        return None;
    }
    // NOTE: `gix-config` 0.63; this form reads no other file and starts no program.
    let options = init::Options::default();
    File::from_bytes_no_includes(text.as_bytes(), Metadata::api(), options).ok()
}

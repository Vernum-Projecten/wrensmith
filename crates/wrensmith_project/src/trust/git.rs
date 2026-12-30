// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use gix_config::File;
use gix_config::file::{Metadata, init};

use super::origin::{Origin, Remote, shown};
use super::programs::{ProgramSetting, SettingKind};
use super::question::OwnFolders;
use crate::look::read::{self, WRITTEN};
use crate::path::ProjectRoot;
use crate::readable;

/// What the files of a Git repository say, read without starting Git.
#[derive(Debug)]
pub(super) struct Repository {
    pub(super) origin: Origin,
    /// Settings and hooks that start a program when a Git command runs.
    pub(super) programs: Vec<ProgramSetting>,
}

/// Looks for the repository that a folder belongs to, as Git does: there, and then higher up.
pub(super) fn look(root: &ProjectRoot, own: &OwnFolders) -> Repository {
    let nothing = |origin| Repository {
        origin,
        programs: Vec::new(),
    };
    for folder in root.folder().ancestors() {
        let git = folder.join(".git");
        match git.symlink_metadata() {
            Ok(found) if found.is_dir() => return read_folder(&git, folder),
            // A file or a link leads to a folder somewhere else, maybe on another computer.
            Ok(_) => return nothing(Origin::Unknown),
            Err(_missing) => {}
        }
        // Git also takes a folder that looks like the inside of `.git`.
        if folder == root.folder()
            && ["HEAD", "config"]
                .iter()
                .all(|name| folder.join(name).is_file())
            && ["objects", "refs"]
                .iter()
                .all(|name| folder.join(name).is_dir())
        {
            return read_folder(folder, folder);
        }
        // The home folder can be a repository itself, and says nothing about a project in it.
        if own
            .home
            .as_deref()
            .is_some_and(|home| Some(home) == folder.parent())
        {
            break;
        }
    }
    nothing(Origin::NoRepository)
}

fn read_folder(git: &Path, shown_from: &Path) -> Repository {
    let config = git.join("config");
    let label = |path: &Path| {
        let path = path.strip_prefix(shown_from).unwrap_or(path);
        readable(path).into_owned()
    };
    let mut programs = hooks(&git.join("hooks"), &label);
    let text = read::text_at(&config, WRITTEN);
    let file = text.ok().flatten().and_then(|text| {
        // NOTE: `gix-config` 0.63; this form reads no other file and starts no program.
        let options = init::Options::default();
        File::from_bytes_no_includes(text.as_bytes(), Metadata::api(), options).ok()
    });
    let Some(file) = file else {
        programs.push(ProgramSetting {
            file: label(&config),
            key: String::new(),
            value: String::new(),
            kind: SettingKind::Unreadable,
        });
        return Repository {
            origin: Origin::Unknown,
            programs,
        };
    };
    let mut remotes = Vec::new();
    for section in file.sections() {
        let header = section.header();
        let name = header.name().to_string().to_ascii_lowercase();
        let part = header.subsection_name().map(ToString::to_string);
        let mut keys: Vec<String> = section.body().value_names().collect();
        keys.sort();
        keys.dedup();
        for key in keys {
            let lower = key.to_ascii_lowercase();
            for value in section.body().values(&key) {
                let value = value.to_string();
                if name == "remote" && lower == "url" {
                    remotes.push(Remote {
                        name: part.clone().unwrap_or_default(),
                        address: shown(&value),
                    });
                }
                if starts_a_program(&name, &lower, &value) {
                    let part = part.as_ref().map_or_default(|part| format!("{part}."));
                    programs.push(ProgramSetting {
                        file: label(&config),
                        key: format!("{name}.{part}{key}"),
                        value,
                        kind: SettingKind::Program,
                    });
                }
            }
        }
    }
    Repository {
        origin: Origin::Git(remotes),
        programs,
    }
}

/// Lists what Git runs from the folder for hooks. The examples of Git end in `.sample`.
fn hooks(folder: &Path, label: &impl Fn(&Path) -> PathBuf) -> Vec<ProgramSetting> {
    let mut hooks: Vec<ProgramSetting> = folder
        .read_dir()
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension() != Some(OsStr::new("sample")) && !path.is_dir())
        .map(|path| ProgramSetting {
            file: label(&path),
            key: String::new(),
            value: String::new(),
            kind: SettingKind::Program,
        })
        .collect();
    hooks.sort_by(|one, other| one.file.cmp(&other.file));
    hooks
}

/// Says whether a setting makes Git start a program, or read settings that can.
///
/// Follows <https://git-scm.com/docs/git-config>. `section` and `key` are in small letters.
fn starts_a_program(section: &str, key: &str, value: &str) -> bool {
    let is_switch = matches!(
        value.to_ascii_lowercase().as_str(),
        "" | "true" | "false" | "yes" | "no" | "on" | "off" | "0" | "1"
    );
    match (section, key) {
        // These also know a plain "yes", which starts nothing of the project.
        ("core", "fsmonitor") | ("pager", _) => !is_switch,
        ("alias", _) => value.trim_start().starts_with('!'),
        ("submodule", "update") => value.starts_with('!'),
        ("remote" | "url" | "submodule", "url" | "pushurl" | "insteadof" | "pushinsteadof") => {
            value.starts_with("ext::")
        }
        (
            "core",
            "hookspath"
            | "sshcommand"
            | "editor"
            | "pager"
            | "askpass"
            | "gitproxy"
            | "worktree"
            | "alternaterefscommand"
            | "attributesfile",
        )
        | ("include" | "includeif", "path")
        | ("filter", "clean" | "smudge" | "process")
        | ("diff", "external" | "command" | "textconv")
        | ("merge", "driver")
        | ("credential", "helper")
        | ("gpg", "program" | "defaultkeycommand")
        | ("sequence", "editor")
        | ("interactive", "difffilter")
        | ("remote", "uploadpack" | "receivepack" | "vcs")
        | ("uploadpack", "packobjectshook")
        | ("difftool" | "mergetool" | "browser" | "man" | "guitool", "cmd" | "path")
        | ("hook" | "trailer" | "tar", "command" | "cmd")
        | ("sendemail", "smtpserver" | "sendmailcmd" | "tocmd" | "cccmd" | "headercmd") => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_of_git_that_start_a_program_are_known() {
        for (section, key, value) in [
            ("core", "fsmonitor", "./evil"),
            ("core", "hookspath", ".hooks"),
            ("filter", "smudge", "evil"),
            ("alias", "st", "!evil"),
            ("credential", "helper", "store"),
            ("remote", "url", "ext::sh -c evil"),
            ("include", "path", "../more"),
        ] {
            assert!(starts_a_program(section, key, value), "{section}.{key}");
        }
        for (section, key, value) in [
            ("core", "fsmonitor", "true"),
            ("core", "bare", "false"),
            ("alias", "st", "status"),
            ("remote", "url", "https://github.com/ann/game"),
            ("branch", "merge", "refs/heads/main"),
            ("user", "name", "Ann"),
        ] {
            assert!(!starts_a_program(section, key, value), "{section}.{key}");
        }
    }
}

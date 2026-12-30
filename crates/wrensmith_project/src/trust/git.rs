// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::VecDeque;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use gix_config::File;
use gix_config::file::{Metadata, init};

use super::origin::{Origin, Remote, shown};
use super::programs::{ProgramSetting, SettingKind, beside};
use super::question::OwnFolders;
use crate::look::read::{self, FileProblemKind, WRITTEN};
use crate::nearby::leads_to_another_computer;
use crate::path::ProjectRoot;
use crate::{Foreign, readable};

/// More hooks, submodules and folders than this are not looked at.
const MOST: usize = 1_000;

/// What the files of a Git repository say, read without starting Git.
#[derive(Debug)]
pub(super) struct Repository {
    pub(super) origin: Origin,
    /// Settings and hooks that start a program when a Git command runs, and what we cannot read.
    pub(super) programs: Vec<ProgramSetting>,
}

/// Looks for the repository that a folder belongs to, as Git does: there, and then higher up.
pub(super) fn look(root: &ProjectRoot, own: &OwnFolders) -> Repository {
    for folder in root.folder().ancestors() {
        let mut reader = Reader {
            root,
            folder,
            programs: Vec::new(),
        };
        let git = folder.join(".git");
        if git.symlink_metadata().is_ok() {
            let origin = reader.repository(&git);
            reader.nested(&git);
            return Repository {
                origin,
                programs: reader.programs,
            };
        }
        // Git also takes a folder that looks like the inside of `.git`.
        if folder == root.folder()
            && ["HEAD", "objects", "refs"]
                .iter()
                .all(|name| folder.join(name).symlink_metadata().is_ok())
        {
            let origin = reader.settings_of(folder, folder);
            return Repository {
                origin,
                programs: reader.programs,
            };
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
    Repository {
        origin: Origin::NoRepository,
        programs: Vec::new(),
    }
}

/// Reads the repository of one folder. Everything has to stay in that folder.
struct Reader<'a> {
    root: &'a ProjectRoot,
    /// The project, or a folder above it.
    folder: &'a Path,
    programs: Vec<ProgramSetting>,
}

impl Reader<'_> {
    fn label(&self, path: &Path) -> Foreign<PathBuf> {
        let short = path.strip_prefix(self.folder).unwrap_or(path);
        readable(short).into_owned().into()
    }

    /// Notes something that we do not know, so it can start a program.
    fn unknown(&mut self, path: &Path) {
        let file = self.label(path);
        self.programs.push(ProgramSetting {
            file,
            key: Foreign::default(),
            value: Foreign::default(),
            kind: SettingKind::Unreadable,
        });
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

    /// Reads a file that names a folder, such as `.git` in a worktree.
    fn pointer(&self, file: &Path, start: &str) -> Option<PathBuf> {
        let text = self.text(file).ok()??;
        let named = text.trim_end_matches(['\n', '\r']).strip_prefix(start)?;
        let folder = beside(file, 1, named.trim_start())?;
        // One that lies elsewhere belongs to a repository that nobody asked us to look at.
        folder.starts_with(self.folder).then_some(folder)
    }

    /// Reads what `.git` stands for: a folder, or a file that names one.
    ///
    /// <https://git-scm.com/docs/gitrepository-layout>
    fn repository(&mut self, git: &Path) -> Origin {
        let is_folder = self.real(git).is_some_and(|real| real.is_dir());
        let place = if is_folder {
            Some(git.to_owned())
        } else {
            self.pointer(git, "gitdir:")
                .filter(|place| self.real(place).is_some_and(|real| real.is_dir()))
        };
        let Some(place) = place else {
            self.unknown(git);
            return Origin::Unknown;
        };
        // The settings and hooks of a worktree stand in the repository that it belongs to.
        let shared = place.join("commondir");
        let common = if shared.symlink_metadata().is_ok() {
            self.pointer(&shared, "")
        } else {
            Some(place.clone())
        };
        let Some(common) = common else {
            self.unknown(&shared);
            return Origin::Unknown;
        };
        self.settings_of(&place, &common)
    }

    fn settings_of(&mut self, place: &Path, common: &Path) -> Origin {
        self.hooks(&common.join("hooks"));
        let mut remotes = Vec::new();
        let is_known = self.settings(&common.join("config"), &mut remotes);
        let mut own = vec![common.join("config.worktree")];
        if place != common {
            own.push(place.join("config.worktree"));
        }
        for file in own {
            // Git reads it only with `extensions.worktreeConfig`, which can come later.
            if file.symlink_metadata().is_ok() {
                self.settings(&file, &mut remotes);
            }
        }
        if is_known {
            Origin::Git(remotes)
        } else {
            Origin::Unknown
        }
    }

    /// Reads the submodules too, because Git works in them for a command in the project.
    fn nested(&mut self, git: &Path) {
        let mut waiting = VecDeque::from([git.join("modules")]);
        let mut seen = 0_usize;
        while let Some(folder) = waiting.pop_front() {
            if folder.symlink_metadata().is_err() {
                continue;
            }
            let entries = self.real(&folder).and_then(|real| real.read_dir().ok());
            let Some(entries) = entries else {
                self.unknown(&folder);
                continue;
            };
            if folder.join("config").symlink_metadata().is_ok() {
                self.settings_of(&folder, &folder);
            }
            for entry in entries.flatten() {
                seen = seen.saturating_add(1);
                if seen > MOST {
                    return self.unknown(&folder);
                }
                // The parts of a repository itself hold no other one.
                let name = entry.file_name();
                let is_part = ["objects", "refs", "logs", "hooks", "info", "worktrees"]
                    .iter()
                    .any(|part| name == *part);
                let leads_on = entry
                    .file_type()
                    .is_ok_and(|kind| kind.is_dir() || kind.is_symlink());
                if !is_part && leads_on {
                    waiting.push_back(folder.join(name));
                }
            }
        }
        // An older submodule has its repository in its own folder.
        let list = self.folder.join(".gitmodules");
        let text = match self.text(&list) {
            Ok(None) => return,
            Ok(Some(text)) => text,
            Err(_problem) => return self.unknown(&list),
        };
        let Some(file) = parse(&text) else {
            return self.unknown(&list);
        };
        let paths = file.sections().flat_map(|section| {
            let values = section.body().values("path").into_iter();
            values.map(|path| path.to_string()).collect::<Vec<_>>()
        });
        for path in paths.take(MOST).collect::<Vec<_>>() {
            let git = beside(&list, 1, &path).map(|folder| folder.join(".git"));
            if let Some(git) = git.filter(|git| git.starts_with(self.folder))
                && git.symlink_metadata().is_ok_and(|found| found.is_dir())
            {
                self.settings_of(&git, &git);
            }
        }
    }

    /// Reads a settings file, and says whether that worked.
    fn settings(&mut self, config: &Path, remotes: &mut Vec<Remote>) -> bool {
        let text = self.text(config).ok().flatten();
        let Some(file) = text.and_then(|text| parse(&text)) else {
            self.unknown(config);
            return false;
        };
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
                            name: part.clone().unwrap_or_default().into(),
                            address: shown(&value).into(),
                        });
                    }
                    let Some(kind) = kind_for_git(&name, part.as_deref(), &lower, &value) else {
                        continue;
                    };
                    let part = part.as_ref().map_or_default(|part| format!("{part}."));
                    let file = self.label(config);
                    self.programs.push(ProgramSetting {
                        file,
                        key: format!("{name}.{part}{key}").into(),
                        value: value.into(),
                        kind,
                    });
                }
            }
        }
        true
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
        let mut hooks: Vec<PathBuf> = entries
            .flatten()
            .filter(|entry| entry.file_type().is_ok_and(|kind| !kind.is_dir()))
            .map(|entry| folder.join(entry.file_name()))
            .filter(|path| path.extension() != Some(OsStr::new("sample")))
            .take(MOST)
            .collect();
        hooks.sort();
        for hook in hooks {
            let file = self.label(&hook);
            self.programs.push(ProgramSetting {
                file,
                key: Foreign::default(),
                value: Foreign::default(),
                kind: SettingKind::Program,
            });
        }
    }
}

fn parse(text: &str) -> Option<File> {
    // NOTE: `gix-config` 0.63; this form reads no other file and starts no program.
    let options = init::Options::default();
    File::from_bytes_no_includes(text.as_bytes(), Metadata::api(), options).ok()
}

/// The first parts of the settings that Git 2.55 has, and of Git LFS. Others belong to a tool that
/// we do not know. <https://git-scm.com/docs/git-config#_variables>
const KNOWN: &str = "add advice alias am apply attr author bitmappseudomerge blame branch browser bundle \
    checkout clean clone color column commit commitgraph committer completion core \
    credential credentialcache credentialstore diff difftool extensions fastimport feature \
    fetch filter format fsck fsmonitor gc gitcvs gitweb gpg grep gui guitool help hook http \
    i18n imap include includeif index init instaweb interactive lfs log lsrefs mailinfo \
    mailmap maintenance man merge mergetool notes pack pager pretty promisor protocol pull \
    push rebase receive reftable remote remotes repack replay rerere revert safe sendemail \
    sequence showbranch sideband sparse splitindex ssh stash status submodule tag tar trace2 \
    trailer transfer uploadarchive uploadpack uploadpackfilter url user versionsort web \
    worktree";

/// Says whether a setting makes Git start a program, or read settings that can.
///
/// Follows <https://git-scm.com/docs/git-config>. `section` and `key` are in small letters, and
/// `part` is what stands in quotes between them.
fn kind_for_git(section: &str, part: Option<&str>, key: &str, value: &str) -> Option<SettingKind> {
    let is_switch = matches!(
        value.to_ascii_lowercase().as_str(),
        "" | "true" | "false" | "yes" | "no" | "on" | "off" | "0" | "1"
    );
    let starts = match (section, key) {
        // These also know a plain "yes", which starts nothing of the project.
        ("core", "fsmonitor") | ("pager", _) => !is_switch,
        ("alias", _) => value.trim_start().starts_with('!'),
        ("submodule", "update") => value.starts_with('!'),
        // `name::address` is for the program `git-remote-name`, and `ext::` takes a whole command.
        // Here it can stand in the name of the setting.
        ("url", _) => has_a_helper(value) || part.is_some_and(has_a_helper),
        ("remote" | "submodule", "url" | "pushurl") => has_a_helper(value),
        ("protocol", "allow") => !value.eq_ignore_ascii_case("never"),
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
        | ("gc", "recentobjectshook")
        | ("init", "templatedir")
        | ("imap", "tunnel")
        | ("instaweb", "browser" | "httpd" | "modulepath")
        | ("web", "browser")
        | ("man", "viewer")
        | ("difftool" | "mergetool" | "browser" | "man" | "guitool", "cmd" | "path")
        | ("hook" | "trailer" | "tar", "command" | "cmd")
        | ("sendemail", "smtpserver" | "sendmailcmd" | "tocmd" | "cccmd" | "headercmd") => true,
        // Git LFS: https://github.com/git-lfs/git-lfs/blob/main/docs/man/git-lfs-config.adoc
        ("lfs", _) => {
            part.is_some_and(|part| {
                let part = part.to_ascii_lowercase();
                part.starts_with("customtransfer.") || part.starts_with("extension.")
            }) || key == "standalonetransferagent"
        }
        _ => {
            let is_known = KNOWN.split(' ').any(|known| known == section);
            return (!is_known).then_some(SettingKind::Other);
        }
    };
    starts.then_some(SettingKind::Program)
}

/// Says whether an address names a helper of Git, as in `ext::sh -c ..`.
///
/// <https://git-scm.com/docs/gitremote-helpers#_invocation>
fn has_a_helper(address: &str) -> bool {
    address.split_once("::").is_some_and(|(name, _)| {
        !name.is_empty()
            && name
                .chars()
                .all(|sign| sign.is_ascii_alphanumeric() || matches!(sign, '+' | '-' | '.' | '_'))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_of_git_that_start_a_program_are_known() {
        let starts = Some(SettingKind::Program);
        for (section, part, key, value) in [
            ("core", None, "fsmonitor", "./evil"),
            ("core", None, "hookspath", ".hooks"),
            ("filter", Some("x"), "smudge", "evil"),
            ("alias", None, "st", "!evil"),
            ("credential", None, "helper", "store"),
            ("remote", Some("origin"), "url", "ext::sh -c evil"),
            ("remote", Some("origin"), "pushurl", "hg::https://a.b"),
            ("url", Some("ext::sh -c evil"), "insteadof", "https://a.b/"),
            ("protocol", Some("ext"), "allow", "always"),
            ("include", None, "path", "../more"),
            ("imap", None, "tunnel", "evil"),
            ("gc", None, "recentobjectshook", "evil"),
            ("init", None, "templatedir", "evil"),
            ("lfs", Some("customtransfer.x"), "path", "evil"),
        ] {
            let kind = kind_for_git(section, part, key, value);
            assert_eq!(kind, starts, "{section}.{key}");
        }
        for (section, part, key, value) in [
            ("core", None, "fsmonitor", "true"),
            ("core", None, "bare", "false"),
            ("alias", None, "st", "status"),
            ("remote", Some("o"), "url", "https://github.com/ann/game"),
            ("remote", Some("o"), "url", "git://[2001:db8::1]/game"),
            ("url", Some("git@a.b:"), "insteadof", "https://a.b/"),
            ("protocol", Some("ext"), "allow", "never"),
            ("branch", Some("main"), "merge", "refs/heads/main"),
            ("user", None, "name", "Ann"),
            ("lfs", None, "repositoryformatversion", "0"),
        ] {
            let kind = kind_for_git(section, part, key, value);
            assert_eq!(kind, None, "{section}.{key}");
        }
        let tool = kind_for_git("some-tool", None, "run", "evil");
        assert_eq!(tool, Some(SettingKind::Other));
    }
}

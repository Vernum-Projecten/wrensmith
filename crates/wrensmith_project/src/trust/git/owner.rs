// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Decides whether Git would work in a repository, by the rules of Git 2.98.
//!
//! Git looks at this only when it finds the repository itself, and we tell it where that is. So these
//! rules follow `ensure_valid_ownership` and `get_allowed_bare_repo`:
//! <https://github.com/git/git/blob/v2.98.0/setup.c>

use std::path::{Path, PathBuf};

use icu_properties::CodePointSetData;
use icu_properties::props::GraphemeExtend;

use super::super::question::OwnFolders;
use super::reader::parse;
use crate::Foreign;
use crate::look::read::{self, WRITTEN};
use crate::readable::readable;

/// Why Git itself does not work in a repository. The app then runs no Git there either.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum GitRefuses {
    /// It belongs to another user of the computer, who could make Git start programs.
    AnotherOwner(Stranger),
    /// The folder looks like the inside of `.git`, and the user turned such repositories off with
    /// `safe.bareRepository`.
    BareRepository,
}

/// A folder or file of a repository that does not belong to the user.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Stranger {
    /// The folder or file.
    pub path: Foreign<PathBuf>,
    /// Who it belongs to.
    pub owner: Owner,
    /// The folder that has to be allowed.
    repository: PathBuf,
}

/// The owner of a folder, as far as the system says.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Owner {
    /// Another user, by name.
    Named(Foreign<String>),
    /// A user without a name on this computer, as on a disk that comes from another one.
    Number(u32),
    /// The disk keeps no owners, such as one with FAT or exFAT on Windows.
    NotKept,
    /// The folder lies on another computer or in WSL, and Git for Windows does not ask there.
    Elsewhere,
    /// The system does not tell. Windows gives a name only through a call that no safe library offers.
    NotTold,
}

impl Stranger {
    /// Returns the command with which the user allows Git to work in the repository.
    ///
    /// Show it, and never run it: the settings of Git belong to the user. Git gives the same command in
    /// its own message. Nothing comes back when the name of the folder has another sign than letters,
    /// digits, spaces and a few that mean nothing between quotes in any shell.
    #[must_use]
    pub fn command(&self) -> Option<String> {
        let folder = readable(&self.repository);
        let folder = folder.to_str()?;
        let folder = if cfg!(windows) {
            folder.replace('\\', "/")
        } else {
            folder.to_owned()
        };
        // Every shell has other signs with a meaning, and PowerShell also takes the round quotes. So only
        // signs without one get through, and none that hides or turns the text.
        let is_seen = Foreign::<String>::from(&*folder).to_string() == folder;
        if !is_seen || !folder.chars().all(is_plain) {
            return None;
        }
        let quoted = if !cfg!(windows) {
            format!("'{folder}'")
        } else if folder.starts_with("//") {
            // Git for Windows writes a share like this, because Git Bash changes `//` at the start.
            format!("\"%(prefix)/{folder}\"")
        } else {
            format!("\"{folder}\"")
        };
        Some(format!("git config --global --add safe.directory {quoted}"))
    }
}

/// Says whether a sign stays as it is between quotes, in every shell.
fn is_plain(sign: char) -> bool {
    sign.is_alphanumeric()
        || " /._-+,=@:()[]#&~".contains(sign)
        // An accent can be a sign of its own.
        || CodePointSetData::new::<GraphemeExtend>().contains(sign)
}

/// What Git looks at when it found a repository.
pub(super) struct Found<'a> {
    /// The file `.git`, when it is one.
    pub(super) file: Option<&'a Path>,
    /// The working folder, unless there is none.
    pub(super) tree: Option<&'a Path>,
    /// The repository itself.
    pub(super) folder: &'a Path,
}

/// Says why Git would not work in this repository, or nothing when it would. `asked` is the folder where
/// Git would run.
pub(super) fn refuses(found: &Found<'_>, asked: &Path, own: &OwnFolders) -> Option<GitRefuses> {
    if found.tree.is_none() && !is_part_of_another(found.folder) && !may_be_bare(own) {
        return Some(GitRefuses::BareRepository);
    }
    let parts = [found.file, found.tree, Some(found.folder)];
    let stranger = parts
        .into_iter()
        .flatten()
        .find(|part| !own.owner.owns(part, own.home.as_deref()))?;
    let repository = found.tree.unwrap_or(found.folder);
    if is_allowed(repository, asked, own) {
        return None;
    }
    Some(GitRefuses::AnotherOwner(Stranger {
        path: readable(stranger).into_owned().into(),
        owner: owner_of(stranger),
        repository: repository.to_owned(),
    }))
}

/// Says why Git would not work in a repository that a folder does not have yet.
pub(in crate::trust) fn refuses_new(folder: &Path, own: &OwnFolders) -> Option<GitRefuses> {
    let found = Found {
        file: None,
        tree: Some(folder),
        folder,
    };
    refuses(&found, folder, own)
}

/// Says whether a folder is the inside of `.git`, or of a worktree or submodule in one.
fn is_part_of_another(folder: &Path) -> bool {
    let names: Vec<_> = folder.iter().collect();
    folder.ends_with(".git")
        || names.windows(3).any(|names| {
            matches!(names, [git, part, _] if *git == ".git" && (*part == "worktrees" || *part == "modules"))
        })
}

fn may_be_bare(own: &OwnFolders) -> bool {
    values(own, "safe", "barerepository").is_some_and(|values| {
        // Git knows `all` and `explicit`, and ends with an error for another value.
        let is_known = |value: &String| value == "all" || value == "explicit";
        values.iter().all(is_known) && values.last().is_none_or(|last| last == "all")
    })
}

/// Says whether the user allowed a repository of somebody else with `safe.directory`.
///
/// Only the settings of the user and the computer count, never those of a repository.
fn is_allowed(repository: &Path, asked: &Path, own: &OwnFolders) -> bool {
    let (Some(values), Ok(real)) = (values(own, "safe", "directory"), repository.canonicalize())
    else {
        return false;
    };
    let mut is_allowed = false;
    for value in &values {
        // An empty value takes back what came before it.
        if value.is_empty() {
            is_allowed = false;
        } else if value == "*" {
            is_allowed = true;
        } else if value == "." {
            is_allowed |= asked.canonicalize().is_ok_and(|asked| asked == real);
        } else if let Some(folder) = expanded(value, own) {
            // The `/` stays, because `C:` without one is the current folder of that disk.
            let above = folder
                .strip_suffix('*')
                .filter(|above| above.ends_with('/'));
            is_allowed |= match above {
                Some(above) => Path::new(above)
                    .canonicalize()
                    .is_ok_and(|above| real != above && real.starts_with(above)),
                None => Path::new(&folder)
                    .canonicalize()
                    .is_ok_and(|folder| folder == real),
            };
        }
    }
    is_allowed
}

/// Returns the full path of a value, or nothing for one that Git passes over.
pub(super) fn expanded(value: &str, own: &OwnFolders) -> Option<String> {
    let value = value.strip_prefix(":(optional)").unwrap_or(value);
    // NOTE: only a full path counts here; one below the folder of Git allows nothing of ours.
    let value = value.strip_prefix("%(prefix)/").unwrap_or(value);
    let full = match value.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => {
            format!("{}{rest}", readable(own.home.as_ref()?).to_str()?)
        }
        // The home folder of another user, which allows nothing here.
        Some(_) => return None,
        None => value.to_owned(),
    };
    Path::new(&full).is_absolute().then_some(full)
}

/// Reads every value of a setting, named in small letters, from the files that Git calls protected.
/// Nothing comes back when one of them cannot be read.
///
/// <https://git-scm.com/docs/git-config#SCOPES>
pub(super) fn values(own: &OwnFolders, section: &str, key: &str) -> Option<Vec<String>> {
    let mut found = Vec::new();
    for file in &own.git {
        add_file(file, own, (section, key), 0, &mut found)?;
    }
    Some(found)
}

/// Adds the values of a file. What it includes comes in the place where it says so.
fn add_file(
    file: &Path,
    own: &OwnFolders,
    wanted: (&str, &str),
    depth: usize,
    found: &mut Vec<String>,
) -> Option<()> {
    /// Git ends with an error after this many files that include each other.
    const DEEPEST: usize = 10;
    let above = file.parent().filter(|_| depth <= DEEPEST)?;
    let Some(text) = read::text_above(above, file, WRITTEN).ok()? else {
        return Some(());
    };
    let settings = parse(&text)?;
    // Git knows no repository yet, so `includeIf` does not count here either.
    let sections = settings
        .sections()
        .filter(|part| part.header().subsection_name().is_none());
    for part in sections {
        let name = part.header().name().to_string().to_ascii_lowercase();
        for (key, value) in part.body() {
            let value = value.to_string();
            if name == wanted.0 && key.eq_ignore_ascii_case(wanted.1) {
                found.push(value);
            } else if name == "include" && key.eq_ignore_ascii_case("path") {
                let named = match value.strip_prefix("~/") {
                    Some(rest) => own.home.as_ref()?.join(rest),
                    None if value.is_empty() || value.starts_with(['~', '%', ':']) => return None,
                    None => above.join(&value),
                };
                add_file(
                    &readable(&named),
                    own,
                    wanted,
                    depth.saturating_add(1),
                    found,
                )?;
            }
        }
    }
    Some(())
}

/// Who counts as the user.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(in crate::trust) enum User {
    /// The user that the app runs as.
    #[default]
    OfTheApp,
    /// The same, and `sudo` started the app for the user with this number.
    ThroughSudo(u32),
    /// Nobody, so that everything belongs to somebody else.
    Nobody,
    /// The user that the app runs as, except for these paths.
    AllBut(Vec<PathBuf>),
}

impl User {
    /// Says whether a test gave this path to somebody else.
    fn is_told_otherwise(&self, path: &Path) -> bool {
        match self {
            Self::OfTheApp | Self::ThroughSudo(_) => false,
            Self::Nobody => true,
            Self::AllBut(others) => others.iter().any(|other| readable(other) == readable(path)),
        }
    }
}

#[cfg(unix)]
impl User {
    /// Says whether a file, folder or link belongs to the user.
    fn owns(&self, path: &Path, _home: Option<&Path>) -> bool {
        use std::os::unix::fs::MetadataExt as _;
        if self.is_told_otherwise(path) {
            return false;
        }
        let user = nix::unistd::geteuid().as_raw();
        path.symlink_metadata()
            .is_ok_and(|found| self.is(user, found.uid()))
    }

    /// Follows <https://github.com/git/git/blob/v2.98.0/git-compat-util.h>.
    fn is(&self, user: u32, owner: u32) -> bool {
        const ROOT: u32 = 0;
        match self {
            Self::Nobody => false,
            Self::OfTheApp | Self::AllBut(_) => owner == user,
            // The number only counts for the administrator, because anyone can set a variable.
            Self::ThroughSudo(before) => owner == user || user == ROOT && owner == *before,
        }
    }
}

#[cfg(windows)]
impl User {
    /// Says whether a file, folder or link belongs to the user.
    ///
    /// It follows the same rules as Git: the group of administrators counts when the user is in it, and
    /// so does the home folder. A folder on another computer never does, because asking there signs the
    /// user in. <https://github.com/git-for-windows/git/blob/v2.56.1.windows.2/compat/mingw.c>
    fn owns(&self, path: &Path, home: Option<&Path>) -> bool {
        if self.is_told_otherwise(path) {
            return false;
        }
        // `gix-sec` and Git compare the home folder by its text, so without `\\?\`.
        let path = &*readable(path);
        if home.is_some_and(|home| readable(home) == path) {
            return true;
        }
        if is_elsewhere(path) {
            return false;
        }
        // NOTE: our own design; what the system does not tell counts as another owner, as in Git.
        gix_sec::identity::is_path_owned_by_current_user(path).unwrap_or(false)
    }
}

#[cfg(unix)]
fn owner_of(path: &Path) -> Owner {
    use nix::unistd::{Uid, User as Account};
    use std::os::unix::fs::MetadataExt as _;
    let Ok(found) = path.symlink_metadata() else {
        return Owner::NotTold;
    };
    match Account::from_uid(Uid::from_raw(found.uid())) {
        Ok(Some(account)) => Owner::Named(account.name.into()),
        // A user of another computer has only a number here.
        Ok(None) | Err(_) => Owner::Number(found.uid()),
    }
}

/// Says whether a path starts with the name of a computer, or with something else than a disk.
#[cfg(windows)]
fn is_elsewhere(path: &Path) -> bool {
    use std::path::{Component, Prefix};
    match path.components().next() {
        Some(Component::Prefix(start)) => {
            !matches!(start.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
        }
        _ => false,
    }
}

#[cfg(windows)]
fn owner_of(path: &Path) -> Owner {
    use std::path::{Component, MAIN_SEPARATOR};
    if is_elsewhere(path) {
        return Owner::Elsewhere;
    }
    let Some(Component::Prefix(disk)) = path.components().next() else {
        return Owner::NotTold;
    };
    let mut disk = disk.as_os_str().to_string_lossy().into_owned();
    disk.push(MAIN_SEPARATOR);
    let mut flags = winsafe::co::FILE_VOL::default();
    match winsafe::GetVolumeInformation(Some(&disk), None, None, None, Some(&mut flags), None) {
        Ok(()) if !flags.has(winsafe::co::FILE_VOL::PERSISTENT_ACLS) => Owner::NotKept,
        Ok(()) | Err(_) => Owner::NotTold,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_of_the_system_belongs_to_somebody_else() {
        let ours = tempfile::tempdir().expect("a folder");
        assert!(User::OfTheApp.owns(ours.path(), None));
        assert!(!User::OfTheApp.owns(&ours.path().join("nothing"), None));
        let system = Path::new(if cfg!(windows) { r"C:\Windows" } else { "/" });
        #[cfg(unix)]
        if nix::unistd::geteuid().is_root() {
            return;
        }
        assert!(!User::OfTheApp.owns(system, None));
        let expected = if cfg!(windows) {
            Owner::NotTold
        } else {
            Owner::Named("root".into())
        };
        assert_eq!(owner_of(system), expected);
    }

    #[cfg(unix)]
    #[test]
    fn the_number_of_sudo_counts_only_for_the_administrator() {
        for (user, now, owner, expected) in [
            (User::OfTheApp, 501, 501, true),
            (User::OfTheApp, 501, 502, false),
            (User::OfTheApp, 0, 0, true),
            (User::OfTheApp, 0, 501, false),
            (User::ThroughSudo(501), 0, 501, true),
            (User::ThroughSudo(501), 0, 0, true),
            (User::ThroughSudo(501), 0, 502, false),
            (User::ThroughSudo(501), 502, 501, false),
            (User::Nobody, 501, 501, false),
        ] {
            assert_eq!(user.is(now, owner), expected, "{user:?} {now} {owner}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_folder_on_another_computer_is_not_asked_about() {
        // Asking would take long, because there is no such computer.
        let share = Path::new(r"\\wrensmith.invalid\games\a");
        assert!(!User::OfTheApp.owns(share, None));
        assert!(User::OfTheApp.owns(share, Some(share)));
        assert_eq!(owner_of(share), Owner::Elsewhere);
    }

    #[test]
    fn a_command_keeps_the_name_of_the_folder_together() {
        let stranger = |repository: &str| Stranger {
            path: PathBuf::from(repository).into(),
            owner: Owner::NotTold,
            repository: repository.into(),
        };
        let start = "git config --global --add safe.directory ";
        let cases = if cfg!(windows) {
            [
                (r"C:\my game (2)", r#""C:/my game (2)""#),
                (r"\\server\games\a", r#""%(prefix)///server/games/a""#),
                (r"C:\spelletje één", r#""C:/spelletje één""#),
            ]
        } else {
            [
                ("/my game (2)", "'/my game (2)'"),
                ("/games/a_b-c.d", "'/games/a_b-c.d'"),
                // macOS can write an accent as a sign of its own.
                ("/spelletje e\u{301}\u{e9}n", "'/spelletje e\u{301}\u{e9}n'"),
            ]
        };
        for (folder, quoted) in cases {
            let command = stranger(folder).command();
            assert_eq!(command, Some(format!("{start}{quoted}")));
        }
        // PowerShell takes the round quotes for `"` and `'`, and fish reads `\'` in every text.
        let mut wrong = Vec::new();
        for sign in "\"'`$%!^*?<>|;\n\r\t\u{7f}\u{a0}\u{2028}\u{202e}\u{feff}"
            .chars()
            .chain('\u{2010}'..='\u{203f}')
            .chain((!cfg!(windows)).then_some('\\'))
        {
            let folder = format!("/games/a{sign}b");
            if let Some(command) = stranger(&folder).command() {
                wrong.push(format!("{sign:?}: {command}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn a_link_belongs_to_whoever_made_it() {
        #[cfg(unix)]
        use std::os::unix::fs::symlink;
        #[cfg(windows)]
        use std::os::windows::fs::symlink_dir as symlink;
        let ours = tempfile::tempdir().expect("a folder");
        let link = ours.path().join("link");
        symlink(if cfg!(windows) { r"C:\Windows" } else { "/" }, &link).expect("a link");
        assert!(User::OfTheApp.owns(&link, None));
    }

    #[cfg(windows)]
    #[test]
    fn the_home_folder_is_ours_in_every_form() {
        let forms = [r"C:\Windows", r"\\?\C:\Windows"].map(Path::new);
        for folder in forms {
            for home in forms {
                assert!(
                    User::OfTheApp.owns(folder, Some(home)),
                    "{folder:?} {home:?}"
                );
            }
            assert!(!User::OfTheApp.owns(folder, Some(Path::new(r"C:\Users"))));
        }
        let form = Path::new(r"\\?\UNC\wrensmith.invalid\a\b");
        assert!(User::OfTheApp.owns(form, Some(Path::new(r"\\wrensmith.invalid\a\b"))));
    }
}

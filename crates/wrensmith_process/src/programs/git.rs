// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use wrensmith_project::readable;
use wrensmith_project::trust::GitTree;

use crate::environment::Environment;
use crate::request::{Checked, Folder};

/// The variables that lead Git to another repository or to other parts of one.
///
/// Git takes the same ones out when it goes to a submodule: `git rev-parse --local-env-vars`. Those with
/// settings of the user stay.
const LEAD_ELSEWHERE: [&str; 12] = [
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
    "GIT_DIR",
    "GIT_GRAFT_FILE",
    "GIT_IMPLICIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_NO_REPLACE_OBJECTS",
    "GIT_OBJECT_DIRECTORY",
    "GIT_PREFIX",
    "GIT_REPLACE_REF_BASE",
    "GIT_SHALLOW_FILE",
    "GIT_WORK_TREE",
];

/// Makes Git work in the repository that was checked, so it does not look for one by itself.
///
/// <https://git-scm.com/docs/git#_the_git_repository>
pub(super) fn point_to(checked: &Checked, environment: &mut Environment, folder: &Folder) {
    if *checked == Checked::NotForGit {
        return;
    }
    for name in LEAD_ELSEWHERE {
        environment.remove(name);
    }
    match checked {
        Checked::NotForGit | Checked::NewRepository => {}
        Checked::In(Some(place)) => {
            environment.set("GIT_DIR", place.folder());
            match place.tree() {
                GitTree::At(tree) => environment.set("GIT_WORK_TREE", tree),
                GitTree::InItsSettings => {}
                // Git would take the current folder.
                GitTree::None => environment.set("GIT_IMPLICIT_WORK_TREE", "0"),
            }
        }
        // There is no repository, so Git says so instead of finding one that nobody looked at.
        Checked::In(None) => {
            let project = folder.project_root().unwrap_or(folder.path());
            environment.set("GIT_DIR", readable(project).join(".git"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_a_repository_git_finds_none_by_itself() {
        let project = std::env::temp_dir().join("game");
        let folder = Folder::elsewhere(&project).expect("a full path");
        let mut environment = Environment::default();
        environment.set("GIT_DIR", "elsewhere");
        point_to(&Checked::NotForGit, &mut environment, &folder);
        assert_eq!(environment.get("GIT_DIR"), Some("elsewhere".as_ref()));
        point_to(&Checked::In(None), &mut environment, &folder);
        let none = project.join(".git");
        assert_eq!(environment.get("GIT_DIR"), Some(none.as_os_str()));
        point_to(&Checked::NewRepository, &mut environment, &folder);
        assert_eq!(environment.get("GIT_DIR"), None);
    }
}

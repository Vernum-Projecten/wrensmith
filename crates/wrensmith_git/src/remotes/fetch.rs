// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use wrensmith_process::Word;
use wrensmith_project::Foreign;

use super::server::is_here;
use crate::branches::Place;
use crate::names::{BranchName, CommitId, RemoteName, RepoPath};
use crate::problem::{GitError, Problem};
use crate::repository::Repository;
use crate::run::{Done, Order, Watch};
use crate::state::{Apart, Change, GoingOn, what_goes_on};

/// What to do with the copies of branches that are gone from the server.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Gone {
    /// Keep them. Their commits can be nowhere else.
    Keep,
    /// Forget them, so the list shows only what the server has.
    Forget,
}

/// How to join new commits of the server with own ones, when both have some.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Join {
    /// As the settings of Git say (`pull.rebase` and `pull.ff`). Without a setting that is
    /// [`Problem::Diverged`], and the person chooses.
    AsSet,
    /// With a commit that has both.
    Merge,
    /// The own commits are made again on top of those of the server, with new numbers.
    Rebase,
    /// Like [`Rebase`](Self::Rebase), and merges among the own commits stay merges.
    RebaseMerges,
}

/// What a pull did.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Pulled {
    /// There was nothing new.
    Nothing,
    /// The branch went forward to the commits of the server.
    Forward,
    /// The two were joined.
    Joined,
    /// Both changed the same lines in these files. [`State::going_on`](crate::State::going_on) says what
    /// goes on, and nothing is lost.
    Conflicts(Vec<RepoPath>),
}

impl Repository {
    /// Gets the new commits of a server, and changes no file. Without a name it takes the server of the
    /// open branch.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::NoRemote`], [`Problem::SignIn`], [`Problem::Unreachable`] or another problem.
    pub fn fetch(
        &self,
        from: Option<&RemoteName>,
        gone: Gone,
        watch: &Watch<'_>,
    ) -> Result<(), GitError> {
        let from = match from {
            Some(from) => from.clone(),
            None => self.server_of_the_open_branch(watch)?,
        };
        self.check_server(&from, false, watch)?;
        let order = Order::work(&["fetch", "--progress", "--no-recurse-submodules"]);
        let order = match gone {
            Gone::Keep => order,
            Gone::Forget => order.fixed("--prune"),
        };
        let done = self.run(order.word(Word::name(from.foreign())?), watch)?;
        if !done.ended.went_well() {
            return Err(GitError::after(done));
        }
        Ok(())
    }

    fn server_of_the_open_branch(&self, watch: &Watch<'_>) -> Result<RemoteName, GitError> {
        let state = self.plain_state(false, watch)?;
        let tracked = match state.head.branch() {
            Some(branch) => self.tracked(branch, watch)?.remote,
            None => None,
        };
        match tracked.filter(|server| !is_here(server)) {
            Some(server) => Ok(server),
            None => self.usual_server(watch),
        }
    }

    /// Gets the new commits for the open branch and joins them with it.
    ///
    /// It can be stopped while it talks to the server. The step after that goes to its end.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::Diverged`] when the person has to choose how to join, [`Problem::NoUpstream`],
    /// [`Problem::WouldOverwrite`], [`Problem::HasChanges`] or another problem. The branch and the files are
    /// as they were then.
    pub fn pull(&self, join: Join, watch: &Watch<'_>) -> Result<Pulled, GitError> {
        let state = self.plain_state(false, watch)?;
        if let Some(going_on) = state.going_on {
            return Err(Problem::GoingOn(going_on).into());
        }
        let branch = state.head.branch().ok_or(Problem::NoUpstream)?.clone();
        let tracked = self.tracked(&branch, watch)?;
        let (Some(upstream), Some(server)) = (tracked.upstream, tracked.remote) else {
            return Err(Problem::NoUpstream.into());
        };
        if !is_here(&server) {
            self.fetch(Some(&server), Gone::Keep, watch)?;
        }
        let upstream = Foreign::from(upstream);
        let to = self.commit_at(Word::name(&upstream)?, watch)?;
        let to = to.ok_or(Problem::NoUpstream)?;
        let from = self.last(watch)?;
        let apart = self.apart(&to, watch)?;
        if apart.behind == 0 {
            return Ok(Pulled::Nothing);
        }
        if apart.ahead == 0 {
            self.nothing_in_the_way(from.as_ref(), &to, None, watch)?;
            let done = self.merge("--ff-only", to.word(), &to, watch)?;
            return if done.ended.went_well() {
                Ok(Pulled::Forward)
            } else {
                Err(self.why_not(done, &Place::Commit(to), watch))
            };
        }
        let join = match join {
            Join::AsSet => self.join_as_set(&branch, watch)?.ok_or(Problem::Diverged {
                ahead: apart.ahead,
                behind: apart.behind,
            })?,
            join => join,
        };
        self.person(watch)?;
        let is_rebase = matches!(join, Join::Rebase | Join::RebaseMerges);
        if is_rebase {
            let changed = state.files.iter().filter(|file| {
                file.change != Change::New || file.index != crate::state::InIndex::Nothing
            });
            let changed: Vec<RepoPath> = changed.map(|file| file.path.clone()).collect();
            if !changed.is_empty() {
                return Err(Problem::HasChanges(changed).into());
            }
        }
        let also = from.as_ref().filter(|_| is_rebase);
        self.nothing_in_the_way(from.as_ref(), &to, also, watch)?;
        let done = if is_rebase {
            let order = Order::work(&["rebase", "--no-autostash", "--no-stat"]);
            let order = match join {
                Join::RebaseMerges => order.fixed("--rebase-merges"),
                _ => order,
            };
            self.run_on_files(order.word(to.word()), Some(&to), &watch.without_stop())?
        } else {
            // With the name, the message says which branch it was.
            self.merge("--ff", Word::name(&upstream)?, &to, watch)?
        };
        if done.ended.went_well() {
            return Ok(Pulled::Joined);
        }
        self.after_joining(done, to, watch)
    }

    fn merge(
        &self,
        how: &'static str,
        what: Word,
        to: &CommitId,
        watch: &Watch<'_>,
    ) -> Result<Done, GitError> {
        let order = Order::work(&[
            "merge",
            how,
            "--no-edit",
            "--no-stat",
            "--no-autostash",
            "--no-overwrite-ignore",
            "--progress",
        ]);
        self.run_on_files(order.word(what), Some(to), &watch.without_stop())
    }

    /// Finds out whether there are conflicts, or another problem.
    fn after_joining(
        &self,
        done: Done,
        to: CommitId,
        watch: &Watch<'_>,
    ) -> Result<Pulled, GitError> {
        if what_goes_on(self, watch)?.is_none() {
            return Err(self.why_not(done, &Place::Commit(to), watch));
        }
        let files = self.plain_state(false, watch)?.files.into_iter();
        let open = files.filter(|file| matches!(file.change, Change::Conflict(_)));
        let open: Vec<RepoPath> = open.map(|file| file.path).collect();
        if open.is_empty() {
            Err(GitError::after(done))
        } else {
            Ok(Pulled::Conflicts(open))
        }
    }

    /// Counts how far the open branch and another commit are apart.
    fn apart(&self, other: &CommitId, watch: &Watch<'_>) -> Result<Apart, GitError> {
        let range = Foreign::from(format!("...{other}"));
        let order = Order::look(&["rev-list", "--left-right", "--count"]);
        let line = self.line(order.word(Word::behind("HEAD", &range)), watch)?;
        let count = line.split_once('\t').and_then(|(ahead, behind)| {
            Some(Apart {
                ahead: ahead.parse().ok()?,
                behind: behind.parse().ok()?,
            })
        });
        Ok(count.ok_or(Problem::StrangeAnswer)?)
    }

    /// Reads how the person wants a pull to join. Nothing means that no setting says it.
    ///
    /// <https://git-scm.com/docs/git-config#Documentation/git-config.txt-pullrebase>
    fn join_as_set(
        &self,
        branch: &BranchName,
        watch: &Watch<'_>,
    ) -> Result<Option<Join>, GitError> {
        let order = Order::look(&["config", "-z", "--get-regexp", r"^(pull|branch)\."]);
        let done = self.run(order, watch)?;
        // Without any such setting, Git ends with a failure and without a word.
        let settings = String::from_utf8_lossy(&done.output);
        let own = format!("branch.{}.rebase", branch.foreign().raw());
        Ok(read_join(&settings, &own))
    }

    /// Goes on with a rebase, after the person chose in every file with a conflict.
    ///
    /// `solved` are those files. It returns the next conflicts, or [`Pulled::Joined`] at the end.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::Conflicts`] when a file is not solved, [`Problem::NothingGoesOn`] when there is
    /// no rebase, or another problem.
    pub fn go_on_with_rebase(
        &self,
        solved: &[RepoPath],
        watch: &Watch<'_>,
    ) -> Result<Pulled, GitError> {
        let state = self.plain_state(false, watch)?;
        if !matches!(state.going_on, Some(GoingOn::Rebase { .. })) {
            return Err(Problem::NothingGoesOn.into());
        }
        self.put_solved(&state, solved, watch)?;
        self.person(watch)?;
        let last = self.last(watch)?.ok_or(Problem::NoCommit)?;
        let order = Order::work(&["rebase", "--continue"]);
        let done = self.run_on_files(order, None, &watch.without_stop())?;
        if done.ended.went_well() {
            Ok(Pulled::Joined)
        } else {
            self.after_joining(done, last, watch)
        }
    }
}

/// Reads settings with a line break between the name and the value, and a zero behind each.
fn read_join(settings: &str, own: &str) -> Option<Join> {
    let (mut of_branch, mut of_all, mut only_forward) = (None, None, false);
    for setting in settings.split('\0') {
        // A name without a value is a switch that is on.
        let (name, value) = setting.split_once('\n').unwrap_or((setting, "true"));
        let how = match value.to_ascii_lowercase().as_str() {
            "false" | "no" | "off" | "0" | "" => Join::Merge,
            "merges" | "m" => Join::RebaseMerges,
            // `interactive` opens an editor in a terminal, to change the plan.
            _ => Join::Rebase,
        };
        if name == own {
            of_branch = Some(how);
        } else if name == "pull.rebase" {
            of_all = Some(how);
        } else if name == "pull.ff" {
            only_forward = value.eq_ignore_ascii_case("only");
        }
    }
    let how = of_branch.or(of_all);
    if only_forward && !matches!(how, Some(Join::Rebase | Join::RebaseMerges)) {
        None
    } else {
        how
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_say_how_to_join() {
        for (settings, expected) in [
            ("", None),
            ("pull.rebase\ntrue\0", Some(Join::Rebase)),
            ("pull.rebase\nmerges\0", Some(Join::RebaseMerges)),
            ("pull.rebase\ninteractive\0", Some(Join::Rebase)),
            ("pull.rebase\0", Some(Join::Rebase)),
            ("pull.rebase\nfalse\0", Some(Join::Merge)),
            ("pull.rebase\nfalse\0pull.ff\nonly\0", None),
            ("pull.ff\nfalse\0", None),
            (
                "pull.rebase\nfalse\0branch.a/b.rebase\ntrue\0",
                Some(Join::Rebase),
            ),
            ("branch.other.rebase\ntrue\0", None),
        ] {
            let read = read_join(settings, "branch.a/b.rebase");
            assert_eq!(read, expected, "{settings:?}");
        }
    }
}

// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use wrensmith_process::Word;
use wrensmith_project::Foreign;

use super::server::is_here;
use crate::names::{BranchName, CommitId, RemoteName};
use crate::problem::{GitError, Problem};
use crate::repository::Repository;
use crate::run::{Done, Order, Watch};

/// Where a push goes. Show it before the push, because it can be another place than the person thinks.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PushTarget {
    /// The branch here.
    pub branch: BranchName,
    /// Its last commit as the person sees it. The push gives this one and those before it.
    pub commit: CommitId,
    /// The server.
    pub server: RemoteName,
    /// The name of the branch there.
    pub there: BranchName,
    /// Where that branch is, as far as the last fetch knows. Nothing means that the push makes it.
    pub at: Option<CommitId>,
    /// Whether the branch here belongs to that one afterwards.
    pub becomes_upstream: bool,
}

/// Whether a push may take commits away from the server.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Force {
    /// It only adds commits.
    No,
    /// It can replace commits, for example after a rebase, as long as the branch on the server is still at
    /// this commit. Those are the ones that the person agreed to lose, so nobody else loses any.
    WhileItIsAt(CommitId),
}

/// What a push did.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Pushed {
    /// The server has the commits now.
    Done,
    /// The server had them already.
    Nothing,
}

impl Repository {
    /// Finds out where a push of a branch goes: where the settings of Git say, or the branch on the server that
    /// it belongs to, or a new one with the same name.
    ///
    /// A branch that belongs to one with another name does not go there by itself, as Git does it too.
    /// Otherwise the work on `feature/night` could land in `main`.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::NoRemote`] when the repository knows no server, or more than one and nothing says
    /// which. Then the person chooses from [`Repository::remotes`].
    pub fn push_target(
        &self,
        branch: &BranchName,
        watch: &Watch<'_>,
    ) -> Result<PushTarget, GitError> {
        let tracked = self.tracked(branch, watch)?;
        let is_upstream = |server: &RemoteName, there: &BranchName| {
            tracked.remote.as_ref() == Some(server) && tracked.there.as_ref() == Some(there)
        };
        let set = tracked
            .push_remote
            .as_ref()
            .zip(tracked.push_there.as_ref());
        let same = tracked.remote.as_ref().zip(tracked.there.as_ref());
        let same = same.filter(|(_, there)| *there == branch);
        let found = set.or(same).filter(|(server, _)| !is_here(server));
        let (server, there) = if let Some((server, there)) = found {
            (server.clone(), there.clone())
        } else {
            let known = tracked.push_remote.as_ref().or(tracked.remote.as_ref());
            let server = match known.filter(|server| !is_here(server)) {
                Some(server) => server.clone(),
                None => self.usual_server(watch)?,
            };
            (server, branch.clone())
        };
        let copy = format!("{}/{}", server.foreign().raw(), there.foreign().raw());
        let copy = Word::behind("refs/remotes/", &Foreign::from(copy));
        let own = self.commit_at(Word::behind("refs/heads/", branch.foreign()), watch)?;
        Ok(PushTarget {
            commit: own.ok_or(Problem::NoCommit)?,
            at: self.commit_at(copy, watch)?,
            becomes_upstream: tracked.upstream.is_none() && !is_upstream(&server, &there),
            branch: branch.clone(),
            server,
            there,
        })
    }

    /// Gives the commits of a branch to a server, up to the one that the person saw.
    ///
    /// The command names that commit and not the branch, so a hook `pre-push` gets its number too.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::ChangedMeanwhile`] when the branch has another last commit by now,
    /// [`Problem::ServerHasMore`] when the person has to pull first, [`Problem::ServerMoved`],
    /// [`Problem::ServerRefused`], [`Problem::SignIn`], [`Problem::Hook`] or another problem.
    /// [`Problem::Locked`] can also mean that only the settings of the branch could not be written.
    pub fn push(
        &self,
        target: &PushTarget,
        force: &Force,
        watch: &Watch<'_>,
    ) -> Result<Pushed, GitError> {
        self.check_server(&target.server, true, watch)?;
        let own = Word::behind("refs/heads/", target.branch.foreign());
        if self.commit_at(own, watch)?.as_ref() != Some(&target.commit) {
            return Err(Problem::ChangedMeanwhile(Vec::new()).into());
        }
        let there = target.there.foreign().raw();
        let words = [
            "push",
            "--porcelain",
            "--progress",
            "--no-recurse-submodules",
        ];
        let mut order = Order::work(&words);
        if let Force::WhileItIsAt(commit) = force {
            // https://git-scm.com/docs/git-push#Documentation/git-push.txt---force-with-leaserefnameexpect
            let lease = Foreign::from(format!("{there}:{commit}"));
            order = order.word(Word::behind("--force-with-lease=refs/heads/", &lease));
        }
        let what = Foreign::<String>::from(format!("{}:refs/heads/{there}", target.commit));
        let order = order
            .word(Word::name(target.server.foreign())?)
            .word(Word::name(&what)?);
        let done = self.run(order, watch)?;
        let answer = String::from_utf8_lossy(&done.output).into_owned();
        let pushed = read(&answer, done)?;
        if target.becomes_upstream {
            self.belong_to(target, &watch.without_stop())?;
        }
        Ok(pushed)
    }

    /// Lets the branch belong to the one on the server, as `git push --set-upstream` does for a branch.
    fn belong_to(&self, target: &PushTarget, watch: &Watch<'_>) -> Result<(), GitError> {
        let (server, there) = (target.server.foreign().raw(), target.there.foreign().raw());
        let copy = Foreign::<String>::from(format!("{server}/{there}"));
        let order = Order::work(&["branch", "--quiet"])
            .word(Word::behind("--set-upstream-to=", &copy))
            .word(Word::name(target.branch.foreign())?);
        if self.run(order, watch)?.ended.went_well() {
            return Ok(());
        }
        // Git keeps no copy of this branch here, as after getting a single one.
        let there = format!("refs/heads/{there}");
        for (key, value) in [("remote", server.clone()), ("merge", there)] {
            let key = format!("{}.{key}", target.branch.foreign().raw());
            let order = Order::work(&["config"]).word(Word::behind("branch.", &Foreign::from(key)));
            let value = Foreign::<String>::from(value);
            self.ask(order.word(Word::name(&value)?), watch)?;
        }
        Ok(())
    }
}

/// Reads `<flag> \t <from>:<to> \t <summary> (<reason>)`.
///
/// <https://git-scm.com/docs/git-push#_output>
fn read(answer: &str, done: Done) -> Result<Pushed, GitError> {
    let mut lines = answer.lines().filter_map(|line| {
        let mut fields = line.split('\t');
        let (flag, _names, summary) = (fields.next()?, fields.next()?, fields.next()?);
        Some((flag.trim(), summary))
    });
    let Some((flag, summary)) = lines.next() else {
        // Git did not come so far, or a hook here said no.
        return if done.ended.went_well() {
            Err(GitError::with_words(Problem::StrangeAnswer, done.words))
        } else {
            Err(GitError::after(done))
        };
    };
    if flag != "!" {
        return match (done.ended.went_well(), flag) {
            (true, "=") => Ok(Pushed::Nothing),
            (true, _) => Ok(Pushed::Done),
            (false, _) => Err(GitError::after(done)),
        };
    }
    let reason = summary
        .rsplit_once(" (")
        .and_then(|(_, reason)| reason.strip_suffix(')'))
        .unwrap_or(summary);
    if summary.starts_with("[remote rejected]") {
        // The words of the server can say more, as for a file that is too large.
        let error = GitError::after(Done {
            failed_hook: None,
            ..done
        });
        return Err(match error.problem() {
            Problem::FileTooLarge | Problem::DiskFull => error,
            _ => GitError::with_words(Problem::ServerRefused(reason.into()), error.words().clone()),
        });
    }
    let problem = match reason {
        "fetch first" | "non-fast-forward" | "needs force" => Problem::ServerHasMore,
        "stale info" | "remote ref updated since checkout" => Problem::ServerMoved,
        _ => return Err(GitError::after(done)),
    };
    Err(GitError::with_words(problem, done.words))
}

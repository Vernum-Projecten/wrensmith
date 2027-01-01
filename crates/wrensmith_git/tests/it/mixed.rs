// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Random steps of Git, and a person who solves some and throws others away in random ways.
//!
//! Each commit adds a file of its own and has an author of its own. So the end can say for each one whether the
//! history has it, with its author and message, or whether the app told that it is gone.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;

use proptest::prelude::*;
use wrensmith_git::{
    Change, Choice, GitError, OpenStep, Problem, RepoPath, Repository, StepIs, WentOn,
};

use crate::support::{Answer, App, Game, new_commit, quiet, throw, time_is_over, told};
use crate::throwing::Everything;

const COUNT: usize = 4;

/// What Git does with the commits.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Kind {
    Rebase,
    /// The other way of Git to do it, without a list.
    Apply,
    Pick,
    Revert,
}

/// How the person leaves a step that stopped.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Does {
    Solves,
    SolvesInTheApp,
    TakesOurs,
    CommitsByHand,
    ResetsHard,
    Restores,
    ReadsTheTree,
    ThrowsInTheApp,
    Stashes,
    StashesAndPops,
    ResetsAndAdds,
    /// Only the file that both sides changed stays.
    TakesAPartBack,
}

#[derive(Clone, Debug)]
struct Step {
    number: usize,
    word: &'static str,
    /// Whether it also changes the file that both sides have.
    conflicts: bool,
    /// Whether its message begins with the sign of a comment.
    is_comment: bool,
}

impl Step {
    fn title(&self) -> String {
        let sign = if self.is_comment { "#" } else { "" };
        format!("{sign}Step {}", self.number)
    }

    fn joins(&self) -> bool {
        matches!(self.word, "squash" | "fixup")
    }
}

#[derive(Clone, Debug)]
struct Plan {
    kind: Kind,
    steps: Vec<Step>,
    /// Whether the other branch gave the folder of the files another name.
    renames: bool,
    does: Vec<(Does, bool)>,
}

fn plan() -> impl Strategy<Value = Plan> {
    let kinds = vec![
        Kind::Rebase,
        Kind::Rebase,
        Kind::Apply,
        Kind::Pick,
        Kind::Revert,
    ];
    let words = vec!["pick", "pick", "squash", "fixup", "edit", "reword", "drop"];
    let does = vec![
        Does::Solves,
        Does::SolvesInTheApp,
        Does::TakesOurs,
        Does::CommitsByHand,
        Does::ResetsHard,
        Does::Restores,
        Does::ReadsTheTree,
        Does::ThrowsInTheApp,
        Does::Stashes,
        Does::StashesAndPops,
        Does::ResetsAndAdds,
        Does::TakesAPartBack,
    ];
    let step = (
        prop::sample::select(words),
        prop::bool::weighted(0.6),
        prop::bool::weighted(0.2),
    );
    let does = (prop::sample::select(does), any::<bool>());
    (
        prop::sample::select(kinds),
        prop::collection::vec(step, COUNT),
        prop::bool::weighted(0.3),
        prop::collection::vec(does, 5),
    )
        .prop_map(|(kind, steps, renames, does)| {
            let steps = steps.into_iter().enumerate();
            let steps = steps.map(|(number, (word, conflicts, is_comment))| Step {
                number,
                // The first one has nothing to join, and only a list has other words.
                word: if number == 0 || kind != Kind::Rebase {
                    "pick"
                } else {
                    word
                },
                conflicts,
                is_comment,
            });
            Plan {
                kind,
                steps: steps.collect(),
                renames,
                does,
            }
        })
}

/// Makes the two branches and lets Git begin.
fn begin(game: &Game<'_>, plan: &Plan) -> Answer {
    let text = |at: usize| format!("{at}\n").repeat(9);
    game.write("both", "0\n")?;
    for at in 0..COUNT {
        game.write(format!("old/{at}"), text(at))?;
    }
    game.save("Before")?;
    game.git(&["switch", "--quiet", "--create", "other"])?;
    for step in &plan.steps {
        let at = step.number;
        game.write(format!("own {at}"), "1\n")?;
        game.write(format!("old/{at}"), text(at) + "changed\n")?;
        if step.conflicts {
            game.write("both", format!("theirs {at}\n"))?;
        }
        game.git(&["add", "--all"])?;
        let author = format!("--author=Step {at} <{at}@example.org>");
        let words = ["commit", "--quiet", "--cleanup=verbatim", "--message"];
        game.git(&[&words[..], &[&step.title(), &author]].concat())?;
    }
    if plan.kind == Kind::Revert {
        game.write("both", "ours\n")?;
        game.save("Ours")?;
        // The newest one first, as `git revert` needs it.
        drop(game.git(&["revert", "--no-edit", "HEAD~5..HEAD~1"]));
        return Ok(());
    }
    game.git(&["switch", "--quiet", "main"])?;
    game.write("both", "ours\n")?;
    if plan.renames {
        game.git(&["mv", "old", "new"])?;
    }
    game.save("Ours")?;
    if plan.kind == Kind::Pick {
        drop(game.git(&["cherry-pick", "main~1..other"]));
        return Ok(());
    }
    game.git(&["switch", "--quiet", "other"])?;
    if plan.kind == Kind::Apply {
        drop(game.git(&["rebase", "--apply", "main"]));
        return Ok(());
    }
    let numbers = game.git(&["log", "--reverse", "--format=%H", "main..other"])?;
    let list = plan.steps.iter().zip(numbers.lines());
    let list: Vec<String> = list
        .map(|(step, number)| format!("{} {number}\n", step.word))
        .collect();
    game.write(".git/my-list", list.concat())?;
    let editor = "sequence.editor=cp .git/my-list";
    drop(game.git(&["-c", editor, "rebase", "--interactive", "main"]));
    Ok(())
}

fn solve(game: &Game<'_>) -> Answer {
    game.write("both", "solved\n")?;
    game.git(&["add", "--all"])?;
    Ok(())
}

/// The person leaves the step in this way.
fn leave_it(game: &Game<'_>, repository: &Repository, does: Does) -> Answer {
    match does {
        Does::Solves => solve(game)?,
        Does::SolvesInTheApp => {}
        Does::TakesOurs => {
            game.git(&["checkout", "HEAD", "--", "both"])?;
            game.git(&["add", "--all"])?;
        }
        Does::CommitsByHand => {
            solve(game)?;
            // Nothing can be left of it.
            drop(game.git(&["commit", "--quiet", "--message", "By hand"]));
        }
        Does::ResetsHard => drop(game.git(&["reset", "--quiet", "--hard"])?),
        Does::Restores => {
            let words = ["restore", "--source=HEAD", "--staged", "--worktree", "."];
            game.git(&words)?;
        }
        Does::ReadsTheTree => drop(game.git(&["read-tree", "--reset", "-u", "HEAD"])?),
        Does::ThrowsInTheApp => {
            solve(game)?;
            let files = repository.state(&quiet())?.files;
            let all: Vec<Choice> = files
                .iter()
                .map(|file| Choice::Whole(file.path.clone()))
                .collect();
            if !all.is_empty() {
                throw(repository, &all, true, &Everything).map_err(|error| told(&error))?;
            }
        }
        Does::Stashes | Does::StashesAndPops => {
            solve(game)?;
            let has_changes = !game.git(&["status", "--porcelain"])?.is_empty();
            if has_changes {
                game.git(&["stash", "--quiet"])?;
                if does == Does::StashesAndPops {
                    game.git(&["stash", "pop", "--quiet", "--index"])?;
                }
            }
        }
        Does::TakesAPartBack => {
            solve(game)?;
            let words = [
                "restore",
                "--source=HEAD",
                "--staged",
                "--worktree",
                "--",
                "own *",
            ];
            game.git(&words)?;
        }
        Does::ResetsAndAdds => {
            game.git(&["reset", "--quiet"])?;
            solve(game)?;
        }
    }
    Ok(())
}

/// What the app told, and what the person did by hand.
#[derive(Debug, Default)]
struct Book {
    /// Every answer in its order, to find out what went wrong.
    said: Vec<String>,
    /// Steps that the app named as gone, or asked about and heard that they are over.
    told: BTreeSet<String>,
    /// The files of the person, and whether a commit of the app has them.
    own: BTreeMap<String, bool>,
}

impl Book {
    /// Writes down what the app said, and which steps it named.
    fn hears(&mut self, went_on: &Result<WentOn, GitError>) {
        self.said.push(match went_on {
            Ok(went_on) => format!("{went_on:?}"),
            Err(error) => format!("{:?}", error.problem()),
        });
        if let Ok(WentOn::ToTheEnd(left_out)) = went_on {
            let titles = left_out.iter().map(|one| one.commit.title.raw().clone());
            self.told.extend(titles);
        }
    }

    /// The person leaves the step, and can put another file into the index.
    fn leaves(
        &mut self,
        game: &Game<'_>,
        repository: &Repository,
        (what, stages): (Does, bool),
    ) -> Answer {
        self.said.push(format!("{what:?} {stages}"));
        leave_it(game, repository, what)?;
        let throws_away = [
            Does::ResetsHard,
            Does::Restores,
            Does::ReadsTheTree,
            Does::ThrowsInTheApp,
            Does::Stashes,
        ];
        if stages && throws_away.contains(&what) {
            let name = format!("mine {}", self.own.len());
            game.write(&name, "mine\n")?;
            game.git(&["add", &name])?;
            self.own.insert(name, false);
        }
        Ok(())
    }

    /// The person knows their own work, and lets the app make everything else.
    fn answers(
        &mut self,
        game: &Game<'_>,
        repository: &Repository,
        step: &OpenStep,
    ) -> Result<Result<WentOn, GitError>, Box<dyn Error>> {
        let is_missing = step.waiting.is_empty() && !is_by_hand(game, step)?;
        let title = step.title.raw().clone();
        self.said
            .push(format!("asks about {title}, {:?}", step.waiting));
        let answer = if is_missing {
            StepIs::Missing
        } else {
            self.told.insert(title);
            StepIs::Done
        };
        Ok(repository.go_on_after(step, answer, &quiet()))
    }

    /// The person makes a commit of the files that the app named.
    fn commits(&mut self, repository: &Repository, files: &[RepoPath]) -> Answer {
        let what = files.iter().cloned().map(Choice::Whole).collect();
        let made = repository.commit(&new_commit("Mine", what), &quiet());
        made.map_err(|error| format!("{files:?} cannot be committed: {}", told(&error)))?;
        for (name, has_commit) in &mut self.own {
            *has_commit |= files.iter().any(|file| file.to_string() == *name);
        }
        Ok(())
    }

    fn skips(&mut self, repository: &Repository) -> Result<WentOn, Box<dyn Error>> {
        let passes = repository.to_skip(&quiet())?.commit;
        self.told
            .extend(passes.map(|commit| commit.title.raw().clone()));
        let went_on = repository.skip(true, &Everything, &quiet());
        self.hears(&went_on);
        Ok(went_on.map_err(|error| told(&error))?)
    }
}

/// Goes on until nothing is left, and writes down everything that the app says.
fn go_through(game: &Game<'_>, plan: &Plan, book: &mut Book) -> Answer {
    let repository = game.open()?;
    let mut does = plan.does.iter();
    for _ in 0..30 {
        let state = repository.state(&quiet())?;
        if state.going_on.is_none() {
            return Ok(());
        }
        let conflicts = state.files.iter();
        let conflicts = conflicts.filter(|file| matches!(file.change, Change::Conflict(_)));
        let conflicts: Vec<RepoPath> = conflicts.map(|file| file.path.clone()).collect();
        let mut solved = Vec::new();
        if !conflicts.is_empty() {
            let does = does.next().copied().unwrap_or((Does::Solves, false));
            let present = repository.to_skip(&quiet())?.commit;
            book.leaves(game, &repository, does)?;
            if does.0 == Does::SolvesInTheApp {
                game.write("both", "solved\n")?;
                solved = conflicts;
            } else if repository.state(&quiet())?.going_on.is_none() {
                // In a terminal, a commit or a reset at the last one ends it, and the app hears nothing of it.
                let title = present.map(|commit| commit.title.raw().clone());
                book.told.extend(title);
                return Ok(());
            }
        }
        let mut went_on = repository.go_on(&solved, false, &quiet());
        if let Err(error) = &went_on
            && let Problem::IsItDone(step) = error.problem()
        {
            went_on = book.answers(game, &repository, step)?;
        }
        book.hears(&went_on);
        if let Err(error) = went_on {
            match error.problem() {
                Problem::HasChanges(files) => book.commits(&repository, files)?,
                Problem::NothingToCommit => drop(book.skips(&repository)?),
                _ => return Err(told(&error).into()),
            }
        }
    }
    Err("it never ends".into())
}

/// Says whether the person committed this step in a terminal.
fn is_by_hand(game: &Game<'_>, step: &OpenStep) -> Result<bool, Box<dyn Error>> {
    let last = game.git(&["log", "-1", "--format=%s", "--name-only"])?;
    let own = step.files.iter().map(ToString::to_string);
    let mut own = own.filter(|file| file.starts_with("own "));
    Ok(last.starts_with("By hand") && own.all(|file| last.contains(&file)))
}

/// Says when a step is gone or in the wrong commit without a word of the app.
fn is_whole(game: &Game<'_>, plan: &Plan, step: &Step, book: &Book) -> Answer {
    let at = step.number;
    let title = step.title();
    let has = |name: &str| {
        game.git(&["cat-file", "-e", &format!("HEAD:{name}")])
            .is_ok()
    };
    let own = format!("own {at}");
    if plan.kind == Kind::Revert {
        let was_told = book.told.contains(&format!("Revert \"{title}\""));
        if has(&own) && !was_told && !book.told.contains(&title) {
            return Err(format!("{title} is not undone").into());
        }
        return Ok(());
    }
    let was_told = book.told.contains(&title);
    if step.word == "drop" || !has(&own) && was_told {
        return Ok(());
    }
    if !has(&own) {
        return Err(format!("{title} is gone").into());
    }
    let is_changed = |folder: &str| {
        let content = game.git(&["show", &format!("HEAD:{folder}/{at}")]);
        content.is_ok_and(|content| content.ends_with("changed"))
    };
    if !was_told && !is_changed("old") && !is_changed("new") {
        return Err(format!("a part of {title} is gone").into());
    }
    let (author, message) = made_in(game, &own)?;
    if begins_by_hand(&message) {
        // A rebase removes `CHERRY_PICK_HEAD` at a conflict, so the commit belongs to the person who makes it. For a
        // picked commit it stays, and gives the author.
        // <https://github.com/git/git/blob/v2.56.1/sequencer.c#L529-L539>
        let expected = match plan.kind {
            Kind::Pick => format!("Step {at}"),
            Kind::Rebase | Kind::Apply | Kind::Revert => "Ann".to_owned(),
        };
        if author != expected {
            return Err(
                format!("{title} was committed by hand, and has the author {author}").into(),
            );
        }
        return Ok(());
    }
    // It goes into the last commit before it that has one of its own.
    let before = plan.steps.iter().take(at + 1).rev();
    let first = before.filter(|step| !step.joins() && step.word != "drop");
    let first = first.map(|step| step.number).next().unwrap_or(at);
    let is_of_a_person = author == "Ann" || !book.told.is_empty();
    if author != format!("Step {first}") && !(step.joins() && is_of_a_person) {
        return Err(format!("{title} has the author {author}").into());
    }
    // Git takes such a title for a comment when it joins the next commit with this one.
    let mut next = plan.steps.iter().skip(at + 1);
    let next = next.find(|step| step.word != "drop");
    let loses_it = step.is_comment && next.is_some_and(Step::joins);
    if !step.joins() && !loses_it && !message.contains(&title) {
        return Err(format!("{title} has the message {message:?}").into());
    }
    Ok(())
}

/// Says whether the person began this commit in a terminal. A step that joins commits adds its own message behind that.
///
/// Git puts two lines of its own before both, and takes them out with the last step that joins. They stay when that
/// one goes into another commit, because the person threw it away and made a commit first.
/// <https://github.com/git/git/blob/v2.56.1/sequencer.c#L2069>
fn begins_by_hand(message: &str) -> bool {
    let is_of_git = |line: &&str| {
        line.is_empty()
            || line.starts_with("# This is a combination of ")
            || *line == "# This is the 1st commit message:"
    };
    message.lines().find(|line| !is_of_git(line)) == Some("By hand")
}

/// Returns the author and the message of the commit that brought this file.
fn made_in(game: &Game<'_>, name: &str) -> Result<(String, String), Box<dyn Error>> {
    let words = ["log", "-1", "--diff-filter=A", "--format=%an%n%B", "--"];
    let about = game.git(&[&words[..], &[name]].concat())?;
    let (author, message) = about.split_once('\n').unwrap_or((&about, ""));
    Ok((author.to_owned(), message.trim().to_owned()))
}

/// Says when a file of the person went into the commit of a step.
fn is_of_the_person(game: &Game<'_>, plan: &Plan, name: &str, has_commit: bool) -> Answer {
    let (author, message) = made_in(game, name)?;
    // The step was over before the app had to do anything, so the file still waits for its commit.
    if author.is_empty() && !has_commit && game.read(name)? == "mine\n" {
        return Ok(());
    }
    // A step that joins commits goes into the one before it, also when that is one of the person.
    let joins = plan.steps.iter().any(Step::joins) && author == "Ann";
    if has_commit && (joins || (author.as_str(), message.as_str()) == ("Ann", "Mine")) {
        return Ok(());
    }
    Err(format!("{name} is in {message:?} of {author}").into())
}

/// Returns the tree, and the author and message of each commit. The number of an undone commit has the day in it.
fn result(game: &Game<'_>) -> Result<(String, Vec<String>), Box<dyn Error>> {
    let log = game.git(&["log", "-8", "--format=%an%n%B"])?;
    let lines = log
        .lines()
        .filter(|line| !line.starts_with("This reverts commit"));
    Ok((
        game.git(&["rev-parse", "HEAD^{tree}"])?,
        lines.map(str::to_owned).collect(),
    ))
}

/// Lets Git alone go on with the same solution, as in a terminal.
fn with_git_alone(plan: &Plan) -> Result<(String, Vec<String>), Box<dyn Error>> {
    let app = App::new()?;
    let game = app.game()?;
    begin(&game, plan)?;
    let what = match plan.kind {
        Kind::Rebase | Kind::Apply => "rebase",
        Kind::Pick => "cherry-pick",
        Kind::Revert => "revert",
    };
    for _ in 0..12 {
        if game.open()?.state(&quiet())?.going_on.is_none() {
            break;
        }
        if !game.git(&["ls-files", "--unmerged"])?.is_empty() {
            solve(&game)?;
        }
        if game
            .git(&["-c", "core.editor=true", what, "--continue"])
            .is_err()
            && game.git(&["ls-files", "--unmerged"])?.is_empty()
        {
            drop(game.git(&[what, "--skip"]));
        }
    }
    result(&game)
}

fn runs(plan: &Plan) -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    begin(&game, plan)?;
    let mut book = Book::default();
    let done = go_through(&game, plan, &mut book).and_then(|()| {
        for step in &plan.steps {
            is_whole(&game, plan, step, &book)?;
        }
        for (name, has_commit) in &book.own {
            is_of_the_person(&game, plan, name, *has_commit)?;
        }
        let is_plain = |does: &(Does, bool)| matches!(does.0, Does::Solves | Does::SolvesInTheApp);
        // Git alone leaves out a line that looks like a comment.
        let has_comment = plan.steps.iter().any(|step| step.is_comment);
        if plan.does.iter().all(is_plain) && !has_comment {
            let (ours, git) = (result(&game)?, with_git_alone(plan)?);
            if ours != git {
                return Err(format!("Git alone gives {git:?}, and not {ours:?}").into());
            }
        }
        Ok(())
    });
    done.map_err(|error| {
        let log = game.git(&["log", "--format=%an|%s", "--name-only"]);
        format!("{error}\n{book:#?}\n{}", log.unwrap_or_default()).into()
    })
}

/// Two steps go into a commit that the person made by hand, and the person throws the second one away.
fn joins_one_by_hand() -> Plan {
    let step = |number, word, conflicts| Step {
        number,
        word,
        conflicts,
        is_comment: false,
    };
    let does = [
        Does::ThrowsInTheApp,
        Does::ResetsHard,
        Does::ReadsTheTree,
        Does::CommitsByHand,
        Does::Stashes,
    ];
    Plan {
        kind: Kind::Rebase,
        steps: vec![
            step(0, "pick", true),
            step(1, "squash", false),
            step(2, "squash", true),
            step(3, "reword", true),
        ],
        renames: false,
        does: does.map(|does| (does, true)).to_vec(),
    }
}

#[test]
fn a_step_that_joins_one_by_hand_can_be_thrown_away() -> Answer {
    runs(&joins_one_by_hand())
}

/// Git alone gives a commit by hand to the person, and any other author is found.
#[test]
fn a_commit_by_hand_belongs_to_the_person() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    let plan = joins_one_by_hand();
    begin(&game, &plan)?;
    solve(&game)?;
    game.git(&["commit", "--quiet", "--message", "By hand"])?;
    // It joins the next one, and stops at the one after that.
    drop(game.git(&["rebase", "--continue"]));
    game.git(&["reset", "--quiet", "--hard"])?;
    let (author, message) = made_in(&game, "own 0")?;
    assert_eq!(author, "Ann");
    assert!(message.starts_with("# This is a combination of 2 commits."));
    let mut book = Book::default();
    book.told.insert("Step 0".to_owned());
    for step in &plan.steps[..2] {
        is_whole(&game, &plan, step, &book)?;
    }
    for wrong in ["Step 0", "Step 1", "Step 2", "Somebody"] {
        let author = format!("--author={wrong} <wrong@example.org>");
        game.git(&["commit", "--quiet", "--amend", "--no-edit", &author])?;
        for step in &plan.steps[..2] {
            let found = is_whole(&game, &plan, step, &book);
            assert!(found.is_err(), "{wrong} is taken for the author");
        }
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 6, max_shrink_iters: 0, ..ProptestConfig::default() })]

    #[test]
    fn no_step_is_gone_without_a_word(plan in plan()) {
        if time_is_over() {
            return Ok(());
        }
        runs(&plan).map_err(|error| TestCaseError::fail(error.to_string()))?;
    }

    /// Without anything unusual, the app gives what Git gives.
    #[test]
    fn the_app_ends_as_git_does(plan in plan()) {
        if time_is_over() {
            return Ok(());
        }
        let does = [(Does::Solves, false), (Does::SolvesInTheApp, false)].repeat(3);
        let steps = plan.steps.iter().cloned();
        let steps = steps.map(|step| Step { is_comment: false, ..step }).collect();
        let plan = Plan { steps, does, ..plan };
        runs(&plan).map_err(|error| TestCaseError::fail(error.to_string()))?;
    }
}

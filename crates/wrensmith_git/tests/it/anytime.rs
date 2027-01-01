// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Another program writes and commits at any moment while the app works. Whatever it did is still
//! somewhere afterwards.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use proptest::prelude::*;
use wrensmith_git::{Choice, ChosenLines, GitError, InCheckpoint, Problem, Repository};

use crate::changes::changes_of;
use crate::support::{Answer, App, Game, new_commit, quiet, throw, time_is_over, told, whole};

/// The files as they were in one moment, with a comparison as the real checkpoints have to do it.
struct Recorded {
    files: BTreeMap<PathBuf, Vec<u8>>,
    /// What another program does after so many answers of this.
    then: Option<(usize, Late)>,
    asked: Cell<usize>,
    late: RefCell<Option<(PathBuf, String)>>,
}

/// What another program does right after a file was compared.
#[derive(Clone, Copy, Debug)]
enum Late {
    /// It saves the file.
    Saves(Saves),
    /// It had the file open before that, and writes into it, wherever the file is now.
    HadItOpen,
}

impl Recorded {
    fn now(files: &[PathBuf]) -> Self {
        let read = |file: &PathBuf| Some((file.clone(), fs::read(file).ok()?));
        Self {
            files: files.iter().filter_map(read).collect(),
            then: None,
            asked: Cell::default(),
            late: RefCell::default(),
        }
    }
}

impl InCheckpoint for Recorded {
    fn holds(&self, file: &Path, now: &Path) -> bool {
        let before = self.files.get(file);
        let holds = before.is_some_and(|before| fs::read(now).ok().as_ref() == Some(before));
        self.asked.set(self.asked.get() + 1);
        if let Some((_, late)) = self.then.filter(|(at, _)| *at == self.asked.get()) {
            let mark = "<late>\n";
            let written = match late {
                Late::Saves(how) => how.save(file, mark),
                Late::HadItOpen => Saves::AtTheEnd.save(now, mark),
            };
            assert!(written.is_ok(), "{written:?}");
            self.late.replace(Some((file.to_owned(), mark.to_owned())));
        }
        holds
    }
}

/// The ways in which programs save a file.
#[derive(Clone, Copy, Debug)]
enum Saves {
    /// The file gets new content.
    InPlace,
    /// A new file takes the place of the old one, as most editors do it.
    Replacing,
    /// Something comes at the end, as a log does.
    AtTheEnd,
}

impl Saves {
    fn save(self, place: &Path, mark: &str) -> std::io::Result<()> {
        match self {
            Self::InPlace => fs::write(place, mark),
            Self::Replacing => {
                let around = place.parent().unwrap_or(place);
                let new = tempfile::NamedTempFile::new_in(around)?;
                fs::write(new.path(), mark)?;
                new.persist(place).map(drop).map_err(Into::into)
            }
            Self::AtTheEnd => {
                let mut file = fs::OpenOptions::new()
                    .append(true)
                    .create(true)
                    .open(place)?;
                file.write_all(mark.as_bytes())
            }
        }
    }
}

#[derive(Clone, Debug)]
struct Write {
    file: &'static str,
    how: Saves,
    pause: u64,
}

fn writes() -> impl Strategy<Value = Vec<Write>> {
    let how = prop_oneof![
        Just(Saves::InPlace),
        Just(Saves::Replacing),
        Just(Saves::AtTheEnd)
    ];
    let write = (prop::sample::select(&FILES[..]), how, 0..150_u64);
    let write = write.prop_map(|(file, how, pause)| Write { file, how, pause });
    prop::collection::vec(write, 1..12)
}

/// One that Git knows, one of which lines go, one that is gone and comes back, and a new one.
const FILES: [&str; 4] = ["known", "lines", "gone", "new"];

/// Writes until it is told to end. It returns the last mark that it wrote into each file.
fn write_on(folder: &Path, writes: &[Write]) -> BTreeMap<PathBuf, String> {
    let mut last = BTreeMap::new();
    for (number, write) in writes.iter().enumerate() {
        thread::sleep(Duration::from_millis(write.pause));
        let mark = format!("<{number}>\n");
        let place = folder.join(write.file);
        let written = write.how.save(&place, &mark);
        // Windows lets nobody write while another program moves the file.
        if written.is_ok() {
            last.insert(place, mark);
        }
    }
    last
}

fn holds_mark(place: &Path, mark: &str) -> bool {
    fs::read(place).is_ok_and(|content| String::from_utf8_lossy(&content).contains(mark))
}

/// Changes four files in four ways, and chooses to throw all of it away.
fn chosen(repository: &Repository, game: &Game<'_>) -> Result<Vec<Choice>, Box<dyn Error>> {
    game.write("known", "other\n")?;
    game.write("lines", "A\nb\nc\n")?;
    game.write("new", "new\n")?;
    if game.folder.join("gone").exists() {
        fs::remove_file(game.folder.join("gone"))?;
    }
    let changes = changes_of(repository, "lines")?;
    let mut lines = ChosenLines::none_of(changes).ok_or("no lines")?;
    lines.choose_part(0, true);
    let mut what = whole(&repository.state(&quiet())?, &["known", "gone", "new"])?;
    what.push(Choice::Lines(lines));
    Ok(what)
}

fn before(game: &Game<'_>) -> Answer {
    for name in ["known", "lines", "gone"] {
        game.write(name, "a\nb\nc\n")?;
    }
    game.save("Before")
}

/// Looks for the last thing that somebody wrote into each file: on the disk, in the folder that the app
/// names, or in the checkpoint.
fn nothing_is_lost(
    top: &Path,
    checkpoint: &Recorded,
    last: &BTreeMap<PathBuf, String>,
    thrown: &Result<(), GitError>,
) -> Answer {
    let kept = match thrown.as_ref().map_err(GitError::problem) {
        Err(Problem::KeptElsewhere(folder)) => Some(folder.clone()),
        _ => None,
    };
    for (place, mark) in last {
        let inside = place.strip_prefix(top)?;
        let is_kept = kept
            .as_ref()
            .is_some_and(|kept| holds_mark(&kept.join("files").join(inside), mark));
        let recorded = checkpoint.files.get(place);
        let is_recorded = recorded
            .is_some_and(|content| String::from_utf8_lossy(content).contains(mark.as_str()));
        if !(holds_mark(place, mark) || is_kept || is_recorded) {
            let on_disk = fs::read_to_string(place);
            return Err(format!(
                "{} lost {mark:?}: {on_disk:?}, {thrown:?}",
                inside.display()
            )
            .into());
        }
    }
    let left_over = top.read_dir()?.flatten().filter(|entry| {
        let name = entry.file_name();
        name.to_string_lossy().starts_with(".wrensmith")
    });
    assert_eq!(left_over.count(), usize::from(kept.is_some()), "{thrown:?}");
    if let Some(kept) = kept {
        fs::remove_dir_all(kept)?;
    }
    Ok(())
}

fn throw_away_while_somebody_writes(writes: &[Write]) -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    before(&game)?;
    let repository = game.open()?;
    let what = chosen(&repository, &game)?;
    let top = repository.top();
    let checkpoint = Recorded::now(&FILES.map(|name| top.join(name)));
    let (thrown, last) = thread::scope(|scope| {
        let editor = scope.spawn(|| write_on(top, writes));
        let thrown = throw(&repository, &what, false, &checkpoint);
        (thrown, editor.join())
    });
    let last = last.map_err(|_panic| "the writer failed")?;
    nothing_is_lost(top, &checkpoint, &last, &thrown)
}

/// The moment after a comparison is the dangerous one, and luck does not find it. So the other program
/// writes after the first answer of the checkpoint, then after the second, until all had their turn.
#[test]
fn a_file_that_is_written_right_after_a_look_is_not_lost() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    before(&game)?;
    let repository = game.open()?;
    let top = repository.top();
    for late in [
        Late::Saves(Saves::InPlace),
        Late::Saves(Saves::Replacing),
        Late::Saves(Saves::AtTheEnd),
        Late::HadItOpen,
    ] {
        for at in 1..100 {
            let what = chosen(&repository, &game)?;
            let mut checkpoint = Recorded::now(&FILES.map(|name| top.join(name)));
            checkpoint.then = Some((at, late));
            let thrown = throw(&repository, &what, false, &checkpoint);
            let Some((place, mark)) = checkpoint.late.take() else {
                assert!(thrown.is_ok(), "{thrown:?}");
                assert!(at > 6, "only {at} answers");
                break;
            };
            let last = BTreeMap::from([(place, mark)]);
            nothing_is_lost(top, &checkpoint, &last, &thrown)
                .map_err(|error| format!("{late:?} after answer {at}: {error}"))?;
        }
    }
    Ok(())
}

/// Commits in a terminal, one after the other. An error only means that the other one was faster.
fn commit_on(game: &Game<'_>, pauses: &[u64], ends: &AtomicBool) -> Vec<String> {
    let mut made = Vec::new();
    for (number, pause) in pauses.iter().cycle().enumerate() {
        if ends.load(Ordering::Acquire) {
            break;
        }
        thread::sleep(Duration::from_millis(*pause));
        let name = format!("agent {number}");
        let done = game.write(&name, &name).is_ok()
            && game.git(&["add", &name]).is_ok()
            && game.git(&["commit", "--quiet", "--message", &name]).is_ok();
        if done {
            made.push(name);
        }
    }
    made
}

fn commit_while_somebody_commits(pauses: &[u64]) -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    let repository = game.open()?;
    let ends = AtomicBool::new(false);
    let (ours, theirs) = thread::scope(|scope| {
        let agent = scope.spawn(|| commit_on(&game, pauses, &ends));
        let ours = commit_some(&game, &repository);
        ends.store(true, Ordering::Release);
        (ours, agent.join())
    });
    let (ours, was_crossed) = ours?;
    let theirs = theirs.map_err(|_panic| "the agent failed")?;
    let history = game.git(&["log", "--format=", "--name-only", "--diff-filter=A"])?;
    let last = game.git(&["ls-tree", "--name-only", "-z", "HEAD"])?;
    let last: Vec<&str> = last.split('\0').collect();
    for name in ours.iter().chain(&theirs) {
        assert!(
            history.contains(name.as_str()),
            "{name} is in no commit: {history}"
        );
        assert!(game.folder.join(name).exists(), "{name} is not on the disk");
        // Whoever took it out of the last commit again was told.
        assert!(
            was_crossed || last.contains(&name.as_str()),
            "{name} was undone: {last:?}"
        );
    }
    game.git(&["fsck", "--strict", "--no-dangling"])?;
    Ok(())
}

/// Makes some commits in the app, and says whether one of them met another one.
fn commit_some(
    game: &Game<'_>,
    repository: &Repository,
) -> Result<(Vec<String>, bool), Box<dyn Error>> {
    let (mut made, mut was_crossed) = (Vec::new(), false);
    for number in 0..4 {
        let name = format!("ours {number}");
        game.write(&name, &name)?;
        let state = repository.state(&quiet())?;
        let new = new_commit(&name, whole(&state, &[&name])?);
        match repository.commit(&new, &quiet()) {
            Ok(committed) => {
                let left = committed.left.as_ref().map(GitError::problem);
                was_crossed |= matches!(left, Some(Problem::Crossed(_) | Problem::Locked));
                made.push(name);
            }
            // Git itself refuses when the branch moves while it works.
            Err(error) => match error.problem() {
                Problem::ChangedMeanwhile(_) | Problem::OthersKeepCommitting | Problem::Locked => {}
                _ => return Err(told(&error).into()),
            },
        }
    }
    Ok((made, was_crossed))
}

/// Git looks at the branch first and moves it at the end. A commit in between makes it stop, and the person
/// hears that something changed. The app does not try again by itself, because the choice was made from files
/// that can be others now.
#[test]
fn a_commit_while_git_makes_ours_is_told() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.hook(
        "commit-msg",
        "[ -z \"$THEIRS\" ] || exit 0\n\
         unset GIT_INDEX_FILE GIT_REFLOG_ACTION\n\
         THEIRS=1 git commit --quiet --allow-empty --message Theirs",
    )?;
    game.write("ours", "ours")?;
    let repository = game.open()?;
    let new = new_commit("Ours", whole(&repository.state(&quiet())?, &["ours"])?);
    let Err(error) = repository.commit(&new, &quiet()) else {
        return Err("both commits were made".into());
    };
    assert!(
        matches!(error.problem(), Problem::ChangedMeanwhile(_)),
        "{}",
        told(&error)
    );
    assert_eq!(game.git(&["log", "-1", "--format=%s"])?, "Theirs");
    assert_eq!(game.read("ours")?, "ours");
    Ok(())
}

/// Our work has many commands of Git, and luck finds the short gaps between them only now and then. So
/// the other commit comes before the first of them, then before the second, until all had their turn.
#[cfg(unix)]
#[test]
fn a_commit_between_any_two_commands_is_not_undone() -> Answer {
    let mut app = App::new()?;
    let folder = app.game()?.folder;
    let (count, at) = (app.path("count"), app.path("at"));
    app.between(&format!(
        "echo >> '{count}'\n\
         if [ \"$(wc -l < '{count}' | tr -d ' ')\" = \"$(cat '{at}')\" ]; then\n\
         (unset GIT_INDEX_FILE GIT_REFLOG_ACTION GIT_CONFIG_PARAMETERS\n\
         name=\"agent $(cat '{at}')\"; echo theirs > \"$name\"; \"$git\" add \"$name\"\n\
         \"$git\" commit --quiet --message \"$name\") > /dev/null\nfi",
        count = count.display(),
        at = at.display()
    ))?;
    let game = Game { app: &app, folder };
    fs::write(&at, "0")?;
    let repository = game.open()?;
    let (mut refused, mut crossed) = (0, 0);
    for number in 1..100 {
        let (ours, theirs) = (format!("ours {number}"), format!("agent {number}"));
        game.write(&ours, &ours)?;
        let new = new_commit(&ours, whole(&repository.state(&quiet())?, &[&ours])?);
        fs::write(&count, "")?;
        fs::write(&at, number.to_string())?;
        let committed = repository.commit(&new, &quiet());
        fs::write(&at, "0")?;
        if !game.folder.join(&theirs).exists() {
            assert!(number > 10 && refused > 0, "{number} {refused} {crossed}");
            return Ok(());
        }
        let has = |name: &str| game.committed(name).is_ok();
        match committed {
            Ok(committed) => match committed.left.as_ref().map(GitError::problem) {
                None => assert!(has(&ours) && has(&theirs), "command {number} lost one"),
                Some(Problem::Crossed(_)) => crossed += 1,
                Some(other) => return Err(format!("command {number}: {other:?}").into()),
            },
            Err(error) => {
                assert!(
                    matches!(
                        error.problem(),
                        Problem::ChangedMeanwhile(_) | Problem::OthersKeepCommitting
                    ),
                    "{}",
                    told(&error)
                );
                assert!(has(&theirs) && !has(&ours), "command {number}");
                refused += 1;
            }
        }
        assert_eq!(game.read(&ours)?, ours);
        // Both are committed in the end, whatever happened before.
        game.save("Go on")?;
    }
    Err("our commit has no end".into())
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 4, max_shrink_iters: 0, ..ProptestConfig::default() })]

    #[test]
    fn nothing_that_somebody_writes_is_lost_by_throwing_away(writes in writes()) {
        if time_is_over() {
            return Ok(());
        }
        let run = throw_away_while_somebody_writes(&writes);
        run.map_err(|error| TestCaseError::fail(error.to_string()))?;
    }

    #[test]
    fn no_commit_of_another_program_is_undone(pauses in prop::collection::vec(0..40_u64, 1..9)) {
        if time_is_over() {
            return Ok(());
        }
        let run = commit_while_somebody_commits(&pauses);
        run.map_err(|error| TestCaseError::fail(error.to_string()))?;
    }
}

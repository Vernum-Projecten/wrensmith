// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Throwing changes away, with a checkpoint before (T-6).

use std::cell::RefCell;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use wrensmith_git::{Choice, ChosenLines, GoingOn, InCheckpoint, LeftBehind, Problem, Repository};

use crate::changes::changes_of;
use crate::support::{Answer, App, Game, leave, listed, problem, quiet, throw, told, whole};

/// A checkpoint that has all files.
pub(crate) struct Everything;

impl InCheckpoint for Everything {
    fn holds(&self, _file: &Path, _now: &Path) -> bool {
        true
    }
}

/// A checkpoint that has all files but one, and notes what it was asked.
struct AllBut(PathBuf, RefCell<Vec<PathBuf>>);

impl InCheckpoint for AllBut {
    fn holds(&self, file: &Path, _now: &Path) -> bool {
        self.1.borrow_mut().push(file.to_owned());
        !file.ends_with(&self.0)
    }
}

#[test]
fn the_files_are_as_in_the_last_commit_again() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    for name in ["gone", "moved", "changed", "stays", "taken out"] {
        game.write(name, format!("the text of {name}\n").repeat(9))?;
    }
    game.save("More")?;
    for name in ["changed", "stays"] {
        game.write(name, "other")?;
    }
    fs::remove_file(game.folder.join("gone"))?;
    fs::rename(game.folder.join("moved"), game.folder.join("there"))?;
    game.git(&["rm", "--quiet", "--cached", "taken out"])?;
    game.write("new/file", "new")?;
    game.write("staged", "new")?;
    game.git(&["add", "staged", "changed"])?;
    let repository = game.open()?;
    let names = [
        "changed",
        "gone",
        "there",
        "new/file",
        "staged",
        "taken out",
    ];
    let what = whole(&repository.state(&quiet())?, &names)?;
    throw(&repository, &what, false, &Everything).map_err(|error| told(&error))?;
    let state = repository.state(&quiet())?;
    assert_eq!(listed(&state), ["stays Changed"]);
    assert_eq!(game.read("stays")?, "other");
    assert_eq!(game.git(&["diff", "--cached", "--name-only"])?, "");
    assert!(!game.folder.join("staged").exists() && !game.folder.join("new/file").exists());
    Ok(())
}

#[test]
fn single_lines_go_and_the_file_keeps_its_ends() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.write(".gitattributes", "file text eol=crlf\n")?;
    game.write("file", "a\r\nb\r\nc\r\n")?;
    game.save("More")?;
    game.write("file", "a\r\nB\r\nc\r\nd\r\n")?;
    let repository = game.open()?;
    let changes = changes_of(&repository, "file")?;
    let mut lines = ChosenLines::none_of(changes).ok_or("no lines")?;
    // `b` comes back, and `B` and `d` stay as they are, one after the other.
    lines.choose_line(0, 1, true);
    lines.choose_line(0, 2, true);
    let what = [Choice::Lines(lines)];
    throw(&repository, &what, false, &Everything).map_err(|error| told(&error))?;
    assert_eq!(game.read("file")?, "a\r\nb\r\nc\r\nd\r\n");
    // The file is another one now than the person saw.
    let again = throw(&repository, &what, false, &Everything);
    assert!(matches!(problem(again)?, Problem::ChangedMeanwhile(_)));
    assert_eq!(game.read("file")?, "a\r\nb\r\nc\r\nd\r\n");
    Ok(())
}

#[test]
fn what_the_checkpoint_does_not_have_stays() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.write("src/main.rs", "changed")?;
    game.write("large.bin", "too large for a checkpoint")?;
    let repository = game.open()?;
    let what = whole(&repository.state(&quiet())?, &["src/main.rs", "large.bin"])?;
    let checkpoint = AllBut("large.bin".into(), RefCell::default());
    let thrown = throw(&repository, &what, false, &checkpoint);
    let Problem::NotInCheckpoint(missing) = problem(thrown)? else {
        return Err("it is not in the checkpoint".into());
    };
    assert_eq!(missing.len(), 1);
    assert_eq!(game.read("src/main.rs")?, "changed");
    assert_eq!(game.read("large.bin")?, "too large for a checkpoint");
    assert!(
        checkpoint
            .1
            .borrow()
            .iter()
            .all(|asked| asked.is_absolute())
    );
    // The index has a version that no checkpoint sees.
    game.git(&["add", "src/main.rs"])?;
    game.write("src/main.rs", "again")?;
    let what = whole(&repository.state(&quiet())?, &["src/main.rs"])?;
    let thrown = throw(&repository, &what, false, &Everything);
    assert!(matches!(problem(thrown)?, Problem::IndexHasMore(_)));
    Ok(())
}

/// A folder became a link since the last look, and the file behind it is somebody else's.
#[cfg(unix)]
#[test]
fn nothing_outside_the_project_is_deleted_through_a_link() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.write("new/file", "mine")?;
    app.write("elsewhere/file", "not mine")?;
    let repository = game.open()?;
    let what = whole(&repository.state(&quiet())?, &["new/file"])?;
    fs::remove_dir_all(game.folder.join("new"))?;
    std::os::unix::fs::symlink(app.path("elsewhere"), game.folder.join("new"))?;
    let thrown = throw(&repository, &what, false, &Everything);
    assert!(matches!(problem(thrown)?, Problem::ChangedMeanwhile(_)));
    assert_eq!(fs::read_to_string(app.path("elsewhere/file"))?, "not mine");
    Ok(())
}

/// The way back brings a file that Git ignores by now, and somebody has one of their own there.
#[test]
fn leaving_writes_over_no_file() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    let first = game.git(&["rev-parse", "HEAD"])?;
    // The rebase stops at the first of these, and does not know the file of the second one yet.
    game.write("src/main.rs", "mine\n")?;
    game.save("Mine")?;
    game.write("notes.log", "in a commit")?;
    game.save("Notes")?;
    game.git(&["switch", "--quiet", "--create", "other", &first])?;
    game.write("src/main.rs", "theirs\n")?;
    game.save("Theirs")?;
    game.git(&["switch", "--quiet", "main"])?;
    game.write(".git/info/exclude", "*.log\n")?;
    let repository = game.open()?;
    for start in [
        ["rebase", "other"].as_slice(),
        &["bisect", "start", "HEAD", &first],
    ] {
        let started = game.git(start);
        if start.first() == Some(&"rebase") {
            assert!(started.is_err());
        } else {
            game.git(&["checkout", "--quiet", &first])?;
        }
        game.write("notes.log", "mine")?;
        let Problem::WouldOverwrite(files) = problem(leave(&repository, false, &Everything))?
        else {
            return Err(format!("{start:?} has a file in the way").into());
        };
        assert_eq!(files.len(), 1);
        assert_eq!(game.read("notes.log")?, "mine");
        fs::remove_file(game.folder.join("notes.log"))?;
        leave(&repository, false, &Everything).map_err(|error| told(&error))?;
        assert_eq!(game.read("notes.log")?, "in a commit");
        assert_eq!(game.git(&["branch", "--show-current"])?, "main");
    }
    Ok(())
}

#[test]
fn a_merge_is_left_with_a_checkpoint_only() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.git(&["switch", "--quiet", "--create", "other"])?;
    game.write("src/main.rs", "theirs\n")?;
    game.save("Theirs")?;
    game.git(&["switch", "--quiet", "main"])?;
    game.write("src/main.rs", "ours\n")?;
    game.save("Ours")?;
    let repository = game.open()?;
    let left = leave(&repository, false, &Everything);
    assert!(matches!(problem(left)?, Problem::NothingGoesOn));
    for (what, going_on) in [
        ("merge", GoingOn::Merge),
        ("cherry-pick", GoingOn::CherryPick),
    ] {
        assert!(game.git(&[what, "other"]).is_err());
        assert_eq!(repository.state(&quiet())?.going_on, Some(going_on));
        let checkpoint = AllBut("src/main.rs".into(), RefCell::default());
        let left = leave(&repository, false, &checkpoint);
        assert!(matches!(problem(left)?, Problem::NotInCheckpoint(_)));
        let what = whole(&repository.state(&quiet())?, &["src/main.rs"])?;
        let thrown = throw(&repository, &what, false, &Everything);
        assert!(matches!(problem(thrown)?, Problem::Conflicts(_)));
        leave(&repository, false, &Everything).map_err(|error| told(&error))?;
        let state = repository.state(&quiet())?;
        assert!(
            state.going_on.is_none() && state.files.is_empty(),
            "{state:?}"
        );
    }
    assert_eq!(game.read("src/main.rs")?, "ours\n");
    Ok(())
}

/// Files that Git does not know, or not any more, stand where others come back.
#[test]
fn what_stands_in_the_place_of_a_file_needs_the_checkpoint() -> Answer {
    // What the last commit has, what is on the disk now, and what is thrown away.
    for (old, now, chosen) in [
        (".env", ".env", ".env"),
        ("level", "level/one.txt", "level"),
        ("level/one.txt", "level", "level/one.txt"),
        (".env", ".env", ".env.example"),
    ] {
        let app = App::new()?;
        let game = app.game()?;
        let text = "KEY=example\nHOST=a\nPORT=b\nNAME=c\n";
        game.write(old, text)?;
        game.write(".gitignore", ".env\n")?;
        game.git(&["add", "--force", old])?;
        game.save("Before")?;
        if chosen != old {
            game.write(chosen, text)?;
            game.git(&["add", chosen])?;
        }
        game.git(&["rm", "--quiet", "--cached", old])?;
        fs::remove_file(game.folder.join(old))?;
        if old != now && old.contains('/') {
            fs::remove_dir(game.folder.join("level"))?;
        }
        game.write(now, "hours of work, and quite another text\n")?;
        let repository = game.open()?;
        let what = whole(&repository.state(&quiet())?, &[chosen])?;
        let checkpoint = AllBut(now.into(), RefCell::default());
        let thrown = throw(&repository, &what, true, &checkpoint);
        let Problem::NotInCheckpoint(missing) = problem(thrown)? else {
            return Err(format!("{now} is in no checkpoint").into());
        };
        assert_eq!(
            missing.iter().map(ToString::to_string).collect::<Vec<_>>(),
            [now]
        );
        assert_eq!(game.read(now)?, "hours of work, and quite another text\n");
        throw(&repository, &what, true, &Everything).map_err(|error| told(&error))?;
        assert_eq!(game.read(old)?, text, "{old} {now} {chosen}");
    }
    Ok(())
}

/// The other side took a file out and ignores it, and somebody made one of their own.
#[test]
fn leaving_needs_the_checkpoint_for_an_ignored_file() -> Answer {
    for what in ["merge", "cherry-pick"] {
        let app = App::new()?;
        let game = app.game()?;
        game.write(".env", "KEY=example\n")?;
        game.save("Before")?;
        game.git(&["switch", "--quiet", "--create", "other"])?;
        game.git(&["rm", "--quiet", ".env"])?;
        game.write(".gitignore", ".env\n")?;
        game.write("src/main.rs", "theirs\n")?;
        game.save("Theirs")?;
        game.git(&["switch", "--quiet", "main"])?;
        game.write("src/main.rs", "ours\n")?;
        game.save("Ours")?;
        assert!(game.git(&[what, "other"]).is_err());
        game.write(".env", "KEY=the real one\n")?;
        let repository = game.open()?;
        let checkpoint = AllBut(".env".into(), RefCell::default());
        let left = leave(&repository, false, &checkpoint);
        assert!(matches!(problem(left)?, Problem::NotInCheckpoint(files) if files.len() == 1));
        assert_eq!(game.read(".env")?, "KEY=the real one\n");
        leave(&repository, false, &Everything).map_err(|error| told(&error))?;
        assert_eq!(game.read(".env")?, "KEY=example\n");
    }
    Ok(())
}

/// An editor saves a file while Git still writes another one.
#[cfg(unix)]
#[test]
fn what_is_saved_while_throwing_away_stays() -> Answer {
    let mut app = App::new()?;
    let game = app.game()?;
    game.write("lines", "a\nb\nc\n")?;
    game.save("Before")?;
    let folder = game.folder.clone();
    let save = format!(
        "printf 'A\\nb\\nc\\nsaved\\n' > '{}/lines'",
        folder.display()
    );
    app.between(&format!(
        "case \"$*\" in *'restore --source'*|*checkout-index*) {save};; esac"
    ))?;
    let game = crate::support::Game { app: &app, folder };
    game.write("lines", "A\nb\nc\n")?;
    game.write("src/main.rs", "changed\n")?;
    let repository = game.open()?;
    let changes = changes_of(&repository, "lines")?;
    let mut lines = ChosenLines::none_of(changes).ok_or("no lines")?;
    lines.choose_part(0, true);
    let mut what = whole(&repository.state(&quiet())?, &["src/main.rs"])?;
    what.push(Choice::Lines(lines));
    let thrown = throw(&repository, &what, false, &Everything);
    assert!(matches!(problem(thrown)?, Problem::ChangedMeanwhile(files) if files.len() == 1));
    assert_eq!(game.read("lines")?, "A\nb\nc\nsaved\n");
    Ok(())
}

/// macOS and Windows take both names for the same file.
#[test]
fn a_name_that_changed_only_in_its_case_comes_back() -> Answer {
    for (old, new) in [("Rock.txt", "rock.txt"), ("Rocks/one", "rocks/one")] {
        let app = App::new()?;
        let game = app.game()?;
        game.write(old, "stone\n".repeat(9))?;
        game.save("A rock")?;
        game.git(&["mv", old, "between"])?;
        if old.contains('/') {
            fs::remove_dir(game.folder.join("Rocks"))?;
            fs::create_dir_all(game.folder.join("rocks"))?;
        }
        game.git(&["mv", "between", new])?;
        let repository = game.open()?;
        let what = whole(&repository.state(&quiet())?, &[new])?;
        let checkpoint = ByName(repository.top().join(new));
        throw(&repository, &what, false, &checkpoint).map_err(|error| told(&error))?;
        let first = old.split('/').next().ok_or("a name")?;
        let names = repository
            .top()
            .read_dir()?
            .flatten()
            .map(|entry| entry.file_name());
        let names: Vec<String> = names
            .map(|name| name.to_string_lossy().into_owned())
            .collect();
        assert!(names.iter().any(|name| name == first), "{names:?}");
        assert_eq!(listed(&repository.state(&quiet())?), [""; 0]);
    }
    Ok(())
}

/// Has a single file, by the name that it has on the disk.
struct ByName(PathBuf);

impl InCheckpoint for ByName {
    fn holds(&self, file: &Path, _now: &Path) -> bool {
        file == self.0
    }
}

/// Everything that goes has a name before the person says yes.
#[test]
fn the_question_names_every_file_that_goes() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.write("level", "old\n")?;
    game.save("A level")?;
    fs::remove_file(game.folder.join("level"))?;
    game.write("level/one", "hours of work\n")?;
    game.write("level/deep/two", "more\n")?;
    let repository = game.open()?;
    let what = whole(&repository.state(&quiet())?, &["level"])?;
    let question = repository.to_throw_away(what, false, &quiet())?;
    let names = |paths: &[wrensmith_git::RepoPath]| -> Vec<String> {
        paths.iter().map(ToString::to_string).collect()
    };
    assert_eq!(names(question.goes()), ["level/deep/two", "level/one"]);
    assert_eq!(names(question.comes_back()), ["level"]);
    // One more comes while the person reads the question.
    game.write("level/three", "and more\n")?;
    let thrown = repository.throw_away(&question, &Everything, &quiet());
    let Problem::ChangedMeanwhile(unseen) = problem(thrown)? else {
        return Err("nobody asked about that file".into());
    };
    assert_eq!(names(&unseen), ["level/three"]);
    assert_eq!(game.read("level/one")?, "hours of work\n");
    Ok(())
}

/// Ends the work in the middle, as a crash does.
struct EndsAt {
    answer: usize,
    asked: std::cell::Cell<usize>,
    /// Whether another program had `known` open and writes into it after it was compared.
    writes: bool,
}

impl InCheckpoint for EndsAt {
    fn holds(&self, file: &Path, now: &Path) -> bool {
        self.asked.set(self.asked.get() + 1);
        assert!(self.asked.get() != self.answer, "the app ends here");
        if self.writes && file != now && file.ends_with("known") {
            let content = fs::read_to_string(now).unwrap_or_default();
            assert!(fs::write(now, content + "late\n").is_ok());
        }
        true
    }
}

#[test]
fn files_come_back_after_the_app_ended_in_the_middle() -> Answer {
    let mut ended = 0;
    for (writes, answers) in [(false, 1..9), (true, 7..8)] {
        for answer in answers {
            let app = App::new()?;
            let game = app.game()?;
            game.write("known", "old\n")?;
            game.write("lines", "a\nb\nc\n")?;
            game.save("Before")?;
            game.write("known", "work\n")?;
            game.write("lines", "A\nb\nc\n")?;
            game.write("new/file", "more work\n")?;
            let repository = game.open()?;
            let changes = changes_of(&repository, "lines")?;
            let mut lines = ChosenLines::none_of(changes).ok_or("no lines")?;
            lines.choose_part(0, true);
            let mut what = whole(&repository.state(&quiet())?, &["known", "new/file"])?;
            what.push(Choice::Lines(lines));
            let what = repository.to_throw_away(what, false, &quiet())?;
            let checkpoint = EndsAt {
                answer,
                asked: std::cell::Cell::default(),
                writes,
            };
            let thrown = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                repository.throw_away(&what, &checkpoint, &quiet())
            }));
            if thrown.is_ok() {
                continue;
            }
            let state = repository.state(&quiet())?;
            let all = game.git(&["status", "--porcelain", "--untracked-files=all"])?;
            assert!(!all.contains("wrensmith"), "{all}");
            assert!(!listed(&state).iter().any(|file| file.contains("wrensmith")));
            let commits = state
                .files
                .iter()
                .map(|file| Choice::Whole(file.path.clone()));
            let commits: Vec<Choice> = commits.collect();
            let late = if writes { "late\n" } else { "" };
            let work = [
                ("known", format!("work\n{late}")),
                ("lines", "A\nb\nc\n".to_owned()),
                ("new/file", "more work\n".to_owned()),
            ];
            // The first three answers come before any file moves.
            let mut taken = Vec::new();
            if answer > 3 {
                let [left] = state.left_behind.as_slice() else {
                    return Err(format!("{answer}: {:?}", state.left_behind).into());
                };
                ended += 1;
                assert_eq!(left.files.len(), 3);
                // The older version is back when the app ended late, and stays until somebody looks.
                taken = repository.put_back(left, &quiet())?;
                assert_eq!(left.folder.exists(), !taken.is_empty());
                for path in &taken {
                    let (_, text) = work
                        .iter()
                        .find(|(name, _)| path.to_string() == *name)
                        .ok_or("a name")?;
                    let kept = left.folder.join("files").join(path.to_string());
                    assert_eq!(&fs::read_to_string(kept)?, text);
                }
            } else {
                assert_eq!(state.left_behind, []);
                assert_eq!(commits.len(), 3);
            }
            // After six answers the files of the last commit are back.
            assert_eq!(taken.len(), if answer > 6 { 2 } else { 0 }, "{answer}");
            for (name, text) in &work {
                if !taken.iter().any(|path| path.to_string() == *name) {
                    assert_eq!(&game.read(name)?, text);
                }
            }
            let named = repository.state(&quiet())?.left_behind;
            assert_eq!(named.len(), usize::from(!taken.is_empty()));
        }
    }
    assert_eq!(ended, 6);
    Ok(())
}

/// Somebody wrote the file again before the older one could come back.
#[test]
fn a_file_that_was_written_again_stays_beside_the_older_one() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.write("new", "older\n")?;
    let repository = game.open()?;
    let what = whole(&repository.state(&quiet())?, &["new"])?;
    let what = repository.to_throw_away(what, false, &quiet())?;
    let checkpoint = EndsAt {
        answer: 2,
        asked: std::cell::Cell::default(),
        writes: false,
    };
    let thrown = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        repository.throw_away(&what, &checkpoint, &quiet())
    }));
    assert!(thrown.is_err());
    game.write("new", "newer\n")?;
    let left = repository.state(&quiet())?.left_behind.remove(0);
    let taken = repository.put_back(&left, &quiet())?;
    assert_eq!(
        taken.iter().map(ToString::to_string).collect::<Vec<_>>(),
        ["new"]
    );
    assert_eq!(game.read("new")?, "newer\n");
    assert_eq!(
        fs::read_to_string(left.folder.join("files/new"))?,
        "older\n"
    );
    // The app goes on naming it, until the person looked at both and deletes one.
    assert_eq!(
        repository.state(&quiet())?.left_behind,
        std::slice::from_ref(&left)
    );
    fs::remove_file(left.folder.join("files/new"))?;
    assert_eq!(repository.state(&quiet())?.left_behind, []);
    assert!(!left.folder.exists());
    assert_eq!(app.notes()?, 0);
    Ok(())
}

/// Ends the app after the only file moved into our folder, and returns what is left.
pub(crate) fn left_with(
    game: &Game<'_>,
    name: &str,
) -> Result<(Repository, LeftBehind), Box<dyn Error>> {
    let repository = game.open()?;
    let what = whole(&repository.state(&quiet())?, &[name])?;
    let what = repository.to_throw_away(what, false, &quiet())?;
    let checkpoint = EndsAt {
        answer: 2,
        asked: std::cell::Cell::default(),
        writes: false,
    };
    let thrown = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        repository.throw_away(&what, &checkpoint, &quiet())
    }));
    assert!(thrown.is_err());
    let left = repository.state(&quiet())?.left_behind.remove(0);
    Ok((repository, left))
}

/// Threat T-10: a pull or another program can put a link where a folder was.
#[cfg(unix)]
#[test]
fn nothing_comes_back_through_a_link_or_into_a_repository() -> Answer {
    use std::os::unix::fs::symlink;
    let app = App::new()?;
    let game = app.game()?;
    let outside = app.path("outside");
    fs::create_dir_all(&outside)?;
    game.write("level/new", "mine\n")?;
    let (repository, left) = left_with(&game, "level/new")?;
    drop(fs::remove_dir(game.folder.join("level")));
    symlink(&outside, game.folder.join("level"))?;
    // Somebody can write into the folder as well.
    game.write(left.folder.join("files/.git/hooks/pre-commit"), "exit 1\n")?;
    game.write(left.folder.join("files/sub/.GIT/config"), "[core]\n")?;
    let taken = repository.put_back(&left, &quiet())?;
    assert_eq!(taken.len(), 3);
    assert_eq!(outside.read_dir()?.count(), 0);
    assert!(!game.folder.join(".git/hooks/pre-commit").exists());
    assert!(!game.folder.join("sub").exists());
    assert_eq!(repository.state(&quiet())?.left_behind[0].files.len(), 3);
    // The folder itself can be a link too.
    let elsewhere = app.path("elsewhere");
    fs::rename(&left.folder, &elsewhere)?;
    symlink(&elsewhere, &left.folder)?;
    assert_eq!(repository.state(&quiet())?.left_behind, []);
    assert!(repository.put_back(&left, &quiet()).is_err());
    assert_eq!(
        fs::read_to_string(elsewhere.join("files/level/new"))?,
        "mine\n"
    );
    Ok(())
}

/// A folder that Git has came with a commit, also when it has the name of one of ours.
#[test]
fn a_folder_that_git_has_is_not_ours() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.write("new", "mine\n")?;
    let (repository, left) = left_with(&game, "new")?;
    let name = left
        .folder
        .file_name()
        .ok_or("a name")?
        .to_string_lossy()
        .into_owned();
    game.git(&["add", "--force", &format!("{name}/files/new")])?;
    assert_eq!(repository.state(&quiet())?.left_behind, []);
    assert!(repository.put_back(&left, &quiet()).is_err());
    assert_eq!(fs::read_to_string(left.folder.join("files/new"))?, "mine\n");
    Ok(())
}

/// The app ended before a file moved, or a window still works there.
#[test]
fn an_empty_folder_goes_when_nobody_works_with_it() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.write("new", "mine\n")?;
    let (repository, left) = left_with(&game, "new")?;
    fs::rename(left.folder.join("files/new"), game.folder.join("new"))?;
    let note = app
        .folders()
        .data()
        .join("thrown-away")
        .join(left.folder.file_name().ok_or("a name")?);
    let lock = fs::File::open(&note)?;
    lock.lock()?;
    assert_eq!(repository.state(&quiet())?.left_behind, []);
    assert!(matches!(
        problem(repository.put_back(&left, &quiet()))?,
        Problem::Locked
    ));
    assert!(left.folder.exists());
    drop(lock);
    // A file that the person put there stays, and Git shows it.
    fs::write(left.folder.join("own"), "x")?;
    let first = repository.state(&quiet())?;
    assert!(!left.folder.join("files").exists());
    assert_eq!(first.left_behind, []);
    let state = listed(&repository.state(&quiet())?);
    assert!(
        state.iter().any(|file| file.ends_with("/own New")),
        "{state:?}"
    );
    assert_eq!(app.notes()?, 0);
    Ok(())
}

/// Which filter a file has stands in `.gitattributes`, and that can be thrown away with it or stay.
#[test]
fn files_come_back_with_the_filter_that_counts_afterwards() -> Answer {
    let app = App::new()?;
    app.settings("[filter \"up\"]\n\tsmudge = tr a-z A-Z\n\tclean = tr A-Z a-z")?;
    let game = app.game()?;
    let (with, without) = ("*.big filter=up\n", "# none\n");
    for (before, now, goes, expected) in [
        (with, without, true, "MODEL\n"),
        (without, with, true, "model\n"),
        (with, without, false, "model\n"),
        (without, with, false, "MODEL\n"),
    ] {
        game.write("models/.gitattributes", before)?;
        game.write("models/m.big", "model\n")?;
        game.save("Before")?;
        game.write("models/.gitattributes", now)?;
        game.write("models/m.big", "other\n")?;
        let repository = game.open()?;
        let mut names = vec!["models/m.big"];
        if goes {
            names.push("models/.gitattributes");
        }
        let what = whole(&repository.state(&quiet())?, &names)?;
        throw(&repository, &what, false, &Everything).map_err(|error| told(&error))?;
        assert_eq!(
            game.read("models/m.big")?,
            expected,
            "{before} {now} {goes}"
        );
    }
    Ok(())
}

/// It has every file when it is asked first, and none later, as when somebody writes in between.
struct OnlyAtFirst;

impl InCheckpoint for OnlyAtFirst {
    fn holds(&self, file: &Path, now: &Path) -> bool {
        file == now
    }
}

#[test]
fn a_new_folder_goes_as_a_whole_or_comes_back_as_it_was() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    for file in ["new/a", "new/in/b", "assets/new"] {
        game.write(file, file)?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(
            game.folder.join("new"),
            std::fs::Permissions::from_mode(0o700),
        )?;
    }
    let before = game.folder.join("new").metadata()?.permissions();
    let repository = game.open()?;
    let what = whole(
        &repository.state(&quiet())?,
        &["new/a", "new/in/b", "assets/new"],
    )?;
    let stopped = problem(throw(&repository, &what, false, &OnlyAtFirst))?;
    assert!(matches!(stopped, Problem::ChangedMeanwhile(files) if files.len() == 3));
    assert_eq!(game.read("new/in/b")?, "new/in/b");
    assert_eq!(game.folder.join("new").metadata()?.permissions(), before);

    throw(&repository, &what, false, &Everything).map_err(|error| told(&error))?;
    assert!(!game.folder.join("new").exists());
    assert!(game.folder.join("assets/rock.glb").exists());
    assert_eq!(repository.state(&quiet())?.files, []);
    Ok(())
}

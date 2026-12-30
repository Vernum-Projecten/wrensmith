// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Commits from chosen files and lines (GIT-1).

use std::fs;

use wrensmith_git::{Choice, ChosenLines, Content, InIndex, NextStep, Problem};

use crate::changes::changes_of;
use crate::support::{Answer, App, file, listed, new_commit, problem, quiet, told, whole};

#[test]
fn only_the_chosen_files_are_committed() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.write("old", "a file that moves\n".repeat(5))?;
    game.write("gone", "x")?;
    game.save("More")?;
    game.write("src/main.rs", "changed")?;
    game.write("wrensmith.toml", "changed")?;
    game.write("new/file", "new")?;
    game.write("new/other", "new")?;
    fs::remove_file(game.folder.join("gone"))?;
    fs::rename(game.folder.join("old"), game.folder.join("moved"))?;
    // Somebody put this one into the index, and did not choose it here.
    game.git(&["add", "wrensmith.toml"])?;
    let repository = game.open()?;
    let state = repository.state(&quiet())?;
    let what = whole(&state, &["src/main.rs", "new/file", "gone", "moved"])?;
    let message = "The first line\n\n# this line stays\nand \"this\" too: é\n";
    let committed = repository.commit(&new_commit(message, what), &quiet())?;
    assert!(committed.left.is_none(), "{committed:?}");
    assert_eq!(game.git(&["rev-parse", "HEAD"])?, committed.commit.as_str());
    let changed = game.git(&["show", "--format=", "--name-status", "--no-renames"])?;
    let expected = "D\tgone\nA\tmoved\nA\tnew/file\nD\told\nM\tsrc/main.rs";
    assert_eq!(changed, expected);
    assert_eq!(game.git(&["log", "-1", "--format=%B"])?, message.trim_end());
    let person = game.git(&["log", "-1", "--format=%an %ae %cn %ce"])?;
    assert_eq!(person, "Ann ann@example.org Ann ann@example.org");
    // The rest is as it was, also in the index.
    let state = repository.state(&quiet())?;
    assert_eq!(listed(&state), ["new/other New", "wrensmith.toml Changed"]);
    assert_eq!(file(&state, "wrensmith.toml")?.index, InIndex::Same);
    assert_eq!(
        game.git(&["diff", "--cached", "--name-only"])?,
        "wrensmith.toml"
    );
    game.git(&["fsck", "--strict"])?;
    Ok(())
}

#[test]
fn single_parts_and_lines_are_committed() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    let lines = |change: &[(usize, &str)]| -> String {
        (1..=30)
            .map(|number| {
                let changed = change.iter().find(|(at, _)| *at == number);
                changed.map_or_else(
                    || format!("line {number}\n"),
                    |(_, text)| format!("{text}\n"),
                )
            })
            .collect()
    };
    game.write("file", lines(&[]))?;
    game.save("More")?;
    game.write("file", lines(&[(3, "three"), (25, "25\nand more")]))?;
    let repository = game.open()?;
    let changes = changes_of(&repository, "file")?;
    assert!(matches!(&changes.content, Content::Text(parts) if parts.len() == 2));
    let mut chosen = ChosenLines::none_of(changes).ok_or("no lines")?;
    let nothing = new_commit("Nothing", vec![Choice::Lines(chosen.clone())]);
    assert!(matches!(
        problem(repository.commit(&nothing, &quiet()))?,
        Problem::NothingChosen
    ));
    chosen.choose_part(0, true);
    // What happens after the choice does not get into the commit.
    game.write(
        "file",
        lines(&[(3, "three"), (4, "later"), (25, "25\nand more")]),
    )?;
    let new = new_commit("Three", vec![Choice::Lines(chosen.clone())]);
    repository.commit(&new, &quiet())?;
    assert_eq!(game.committed("file")? + "\n", lines(&[(3, "three")]));
    // The same choice again belongs to a file that is not the last one any more.
    let again = repository.commit(&new, &quiet());
    assert!(matches!(problem(again)?, Problem::ChangedMeanwhile(_)));
    let rest = game.git(&["diff", "--stat"])?;
    assert!(rest.contains("3 insertions(+), 2 deletions(-)"), "{rest}");
    assert_eq!(game.git(&["diff", "--cached", "--name-only"])?, "");
    Ok(())
}

/// Git stores `\n` here, and the disk has `\r\n`. The committed lines must not get the ends of the disk.
#[test]
fn lines_of_a_file_with_ends_of_windows_are_committed_as_git_stores_them() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.write(".gitattributes", "file text eol=crlf\n")?;
    game.write("file", "a\r\nb\r\n")?;
    game.save("More")?;
    game.write("file", "A\r\nb\r\nc\r\n")?;
    let repository = game.open()?;
    let changes = changes_of(&repository, "file")?;
    let mut chosen = ChosenLines::none_of(changes).ok_or("no lines")?;
    chosen.choose_line(0, 0, true);
    chosen.choose_line(0, 1, true);
    repository.commit(&new_commit("A", vec![Choice::Lines(chosen)]), &quiet())?;
    let stored = game.git(&["cat-file", "blob", "HEAD:file"])?;
    assert_eq!(stored, "A\nb");
    Ok(())
}

#[test]
fn the_first_commit_and_a_changed_last_one() -> Answer {
    let app = App::new()?;
    let folder = app.path("game");
    fs::create_dir_all(&folder)?;
    app.git(&folder, &["init", "--quiet"])?;
    let game = crate::support::Game { app: &app, folder };
    game.write("a", "a\nb\n")?;
    game.write("b", "b")?;
    game.git(&["add", "b"])?;
    let repository = game.open()?;
    assert!(matches!(
        problem(repository.last_commit(&quiet()))?,
        Problem::NoCommit
    ));
    let mut some = ChosenLines::none_of(changes_of(&repository, "a")?).ok_or("no lines")?;
    some.choose_line(0, 1, true);
    let first = new_commit("First", vec![Choice::Lines(some)]);
    let committed = repository.commit(&first, &quiet());
    committed.map_err(|error| told(&error))?;
    assert_eq!(game.git(&["ls-tree", "--name-only", "HEAD"])?, "a");
    assert_eq!(game.committed("a")?, "b");

    let last = repository.last_commit(&quiet())?;
    assert_eq!(
        (last.message.raw().as_str(), last.is_on_a_server),
        ("First", false)
    );
    let mut new = new_commit("Better", Vec::new());
    new.replaces = Some(last.commit);
    repository.commit(&new, &quiet())?;
    assert_eq!(game.git(&["log", "--format=%s"])?, "Better");
    assert_eq!(game.committed("a")?, "b");
    new.what = whole(&repository.state(&quiet())?, &["a", "b"])?;
    new.replaces = Some(repository.last_commit(&quiet())?.commit);
    repository.commit(&new, &quiet())?;
    assert_eq!(game.git(&["rev-list", "--count", "HEAD"])?, "1");
    assert_eq!(game.committed("a")?, "a\nb");
    assert_eq!(repository.state(&quiet())?.files, []);
    game.with_server()?;
    assert!(repository.last_commit(&quiet())?.is_on_a_server);
    Ok(())
}

#[test]
fn a_hook_that_says_no_is_told_with_its_words() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.write("src/main.rs", "changed")?;
    for hook in ["pre-commit", "commit-msg"] {
        game.hook(
            hook,
            "echo 'fatal: no space left on device, says the hook' >&2\nexit 3",
        )?;
        let repository = game.open()?;
        let what = whole(&repository.state(&quiet())?, &["src/main.rs"])?;
        let index = fs::read(game.folder.join(".git/index"))?;
        let Err(error) = repository.commit(&new_commit("No", what), &quiet()) else {
            return Err("the hook said no".into());
        };
        assert!(
            matches!(error.problem(), Problem::Hook(name) if *name == hook),
            "{}",
            told(&error)
        );
        assert_eq!(error.problem().next_step(), NextStep::ReadTheWords);
        assert!(
            error.words().shown().contains("says the hook"),
            "{}",
            told(&error)
        );
        assert_eq!(fs::read(game.folder.join(".git/index"))?, index);
        assert_eq!(game.git(&["rev-list", "--count", "HEAD"])?, "1");
        fs::remove_file(game.folder.join(".git/hooks").join(hook))?;
    }
    Ok(())
}

/// Many projects have a hook that formats the code and adds it again.
#[test]
fn what_a_hook_adds_is_in_the_commit_and_in_the_index() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.write("src/main.rs", "changed")?;
    game.hook(
        "pre-commit",
        "echo formatted > src/main.rs\necho made > made\ngit add src/main.rs made\necho 'all fine' >&2",
    )?;
    let repository = game.open()?;
    let what = whole(&repository.state(&quiet())?, &["src/main.rs"])?;
    let committed = repository.commit(&new_commit("Format", what), &quiet())?;
    assert_eq!(committed.words.shown(), "all fine");
    assert_eq!(game.committed("src/main.rs")?, "formatted");
    assert_eq!(game.committed("made")?, "made");
    let state = repository.state(&quiet())?;
    assert!(state.files.is_empty(), "{:?}", listed(&state));
    Ok(())
}

#[test]
fn without_a_name_there_is_no_commit_and_a_way_to_help() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.write("src/main.rs", "changed")?;
    let repository = game.open()?;
    assert_eq!(repository.person(&quiet())?.name.raw(), "Ann");
    let what = whole(&repository.state(&quiet())?, &["src/main.rs"])?;
    for settings in [
        "",
        "[user]\n\tname = Ann\n",
        "[user]\n\temail = ann@example.org\n",
    ] {
        fs::write(app.path("home/.gitconfig"), settings)?;
        let Err(error) = repository.commit(&new_commit("Who", what.clone()), &quiet()) else {
            // Git takes the name of the account when only that is missing.
            assert!(settings.contains("email"), "{settings}");
            continue;
        };
        assert!(
            matches!(error.problem(), Problem::NoIdentity),
            "{}",
            told(&error)
        );
        assert_eq!(error.problem().next_step(), NextStep::SayWhoYouAre);
        assert_eq!(game.git(&["rev-list", "--count", "HEAD"])?, "1");
    }
    Ok(())
}

#[test]
fn a_commit_that_cannot_be_signed_is_none() -> Answer {
    let app = App::new()?;
    app.settings("[commit]\n\tgpgSign = true\n[gpg]\n\tprogram = git-no-such-program")?;
    let folder = app.path("game");
    fs::create_dir_all(&folder)?;
    app.git(&folder, &["init", "--quiet"])?;
    app.write("game/a", "a")?;
    let repository = app.program()?.repository(&app.trust(&folder)?)?;
    let what = whole(&repository.state(&quiet())?, &["a"])?;
    let Err(error) = repository.commit(&new_commit("Signed", what), &quiet()) else {
        return Err("nothing signed it".into());
    };
    assert!(
        matches!(error.problem(), Problem::Signing),
        "{}",
        told(&error)
    );
    assert_eq!(repository.state(&quiet())?.head.last(), None);
    Ok(())
}

#[test]
fn what_cannot_be_a_commit_says_why() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    let main = game.read("src/main.rs")?;
    game.write("src/main.rs", "in the index")?;
    game.git(&["add", "src/main.rs"])?;
    game.write("src/main.rs", "on the disk")?;
    let repository = game.open()?;
    let what = whole(&repository.state(&quiet())?, &["src/main.rs"])?;
    let no = |new| problem(repository.commit(&new, &quiet()));
    assert!(matches!(
        no(new_commit(" \n", what.clone()))?,
        Problem::NoMessage
    ));
    assert!(matches!(
        no(new_commit("x", Vec::new()))?,
        Problem::NothingChosen
    ));
    // The version in the index is nowhere else.
    let lost = no(new_commit("x", what.clone()))?;
    assert!(matches!(lost, Problem::IndexHasMore(files) if files.len() == 1));
    let mut new = new_commit("x", what.clone());
    new.index_can_go = true;
    repository.commit(&new, &quiet())?;
    assert_eq!(game.committed("src/main.rs")?, "on the disk");
    assert!(matches!(
        no(new_commit("x", what))?,
        Problem::ChangedMeanwhile(_)
    ));
    // Only the index differs from the last commit here, so there is nothing to commit from the disk.
    game.write("src/main.rs", main)?;
    game.git(&["add", "src/main.rs"])?;
    game.write("src/main.rs", "on the disk")?;
    let mut new = new_commit("x", whole(&repository.state(&quiet())?, &["src/main.rs"])?);
    new.index_can_go = true;
    assert!(matches!(no(new)?, Problem::NothingToCommit));
    Ok(())
}

#[test]
fn a_merge_ends_with_a_commit_of_all_of_it() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.git(&["switch", "--quiet", "--create", "other"])?;
    game.write("src/main.rs", "theirs\n")?;
    game.write("theirs", "x")?;
    game.save("Theirs")?;
    game.git(&["switch", "--quiet", "main"])?;
    game.write("src/main.rs", "ours\n")?;
    game.save("Ours")?;
    assert!(game.git(&["merge", "other"]).is_err());
    let repository = game.open()?;
    let what = whole(&repository.state(&quiet())?, &["src/main.rs"])?;
    let merge = |what| repository.commit(&new_commit("Both", what), &quiet());
    // The marks of Git are still in the file.
    assert!(matches!(problem(merge(what.clone()))?, Problem::HasMarks(files) if files.len() == 1));
    game.write("src/main.rs", "both\n")?;
    assert!(matches!(problem(merge(Vec::new()))?, Problem::Conflicts(_)));
    merge(what).map_err(|error| told(&error))?;
    assert_eq!(
        game.git(&["log", "-1", "--format=%p"])?.split(' ').count(),
        2
    );
    assert_eq!(game.committed("src/main.rs")?, "both");
    assert_eq!(game.committed("theirs")?, "x");
    let state = repository.state(&quiet())?;
    assert!(
        state.files.is_empty() && state.going_on.is_none(),
        "{state:?}"
    );
    Ok(())
}

/// Somebody holds the index for a moment, as an editor does that asks Git for the state.
#[test]
fn a_locked_index_is_waited_for_and_told() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.write("src/main.rs", "changed")?;
    let repository = game.open()?;
    let what = whole(&repository.state(&quiet())?, &["src/main.rs"])?;
    let lock = game.folder.join(".git/index.lock");
    fs::write(&lock, "")?;
    let committed = repository.commit(&new_commit("Locked", what), &quiet())?;
    let left = committed.left.ok_or("the index could not be written")?;
    assert!(matches!(left.problem(), Problem::Locked), "{}", told(&left));
    assert_eq!(game.committed("src/main.rs")?, "changed");
    fs::remove_file(lock)?;
    Ok(())
}

/// The hook runs when the commit is there already.
#[test]
fn a_commit_that_is_stopped_too_late_is_told_as_made() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.hook("post-commit", "touch reached; sleep 1000")?;
    game.write("src/main.rs", "changed\n")?;
    let repository = game.open()?;
    let what = whole(&repository.state(&quiet())?, &["src/main.rs"])?;
    let reached = game.folder.join("reached");
    let goes_on = || !reached.exists();
    let watch = wrensmith_git::Watch::new(&|_| {}, &goes_on);
    let committed = repository.commit(&new_commit("Late", what), &watch);
    let committed = committed.map_err(|error| told(&error))?;
    assert!(committed.left.is_none(), "{committed:?}");
    assert_eq!(game.git(&["rev-parse", "HEAD"])?, committed.commit.as_str());
    // The index knows it, so the next commit in a terminal does not undo it.
    assert_eq!(game.git(&["diff", "--cached", "--name-only"])?, "");
    Ok(())
}

/// A commit of a tool in the terminal. The variables for our own command do not count for it.
#[cfg(unix)]
const AGENT: &str = "(unset GIT_INDEX_FILE GIT_REFLOG_ACTION GIT_CONFIG_PARAMETERS; \
     echo theirs > agent; \"$git\" add agent; \"$git\" commit --quiet --no-verify --message Agent)";

/// Another program commits after our last look and before Git begins.
#[cfg(unix)]
#[test]
fn a_commit_just_before_ours_is_not_undone() -> Answer {
    let mut app = App::new()?;
    let folder = app.game()?.folder;
    let once = app.path("once").display().to_string();
    app.between(&format!(
        "case \"$*\" in *'commit --quiet --file'*) if mkdir '{once}' 2>/dev/null; then {AGENT}; fi;; esac"
    ))?;
    let game = crate::support::Game { app: &app, folder };
    game.write("mine", "mine\n")?;
    let repository = game.open()?;
    let new = new_commit("Mine", whole(&repository.state(&quiet())?, &["mine"])?);
    let committed = problem(repository.commit(&new, &quiet()))?;
    assert!(
        matches!(committed, Problem::ChangedMeanwhile(_)),
        "{committed:?}"
    );
    assert_eq!(game.git(&["log", "--format=%s"])?, "Agent\nThe start");
    assert_eq!(game.committed("agent")?, "theirs");
    let state = repository.state(&quiet())?;
    assert_eq!(listed(&state), ["mine New"]);
    repository
        .commit(&new, &quiet())
        .map_err(|error| told(&error))?;
    assert_eq!(game.committed("agent")?, "theirs");
    Ok(())
}

/// Another program commits right after ours, with an index that does not know our commit yet.
#[cfg(unix)]
#[test]
fn a_commit_that_undoes_ours_is_told() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.hook(
        "post-commit",
        &format!("git=git; if mkdir once 2>/dev/null; then {AGENT}; fi"),
    )?;
    game.write(".git/info/exclude", "once\n")?;
    game.write("mine", "mine\n")?;
    let repository = game.open()?;
    let new = new_commit("Mine", whole(&repository.state(&quiet())?, &["mine"])?);
    let committed = repository
        .commit(&new, &quiet())
        .map_err(|error| told(&error))?;
    let left = committed
        .left
        .ok_or("the other commit does not have our file")?;
    assert!(
        matches!(left.problem(), Problem::Crossed(_)),
        "{}",
        told(&left)
    );
    // It is in the history and on the disk, and shows as something to commit.
    assert_eq!(
        game.git(&["show", &format!("{}:mine", committed.commit)])?,
        "mine"
    );
    assert_eq!(listed(&repository.state(&quiet())?), ["mine New"]);
    Ok(())
}

/// An agent committed after the person opened the last commit to change its message.
#[test]
fn only_the_commit_that_the_person_saw_is_replaced() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    let repository = game.open()?;
    let seen = repository.last_commit(&quiet())?;
    game.write("agent", "x")?;
    game.save("Agent")?;
    let mut new = new_commit("Better words", Vec::new());
    new.replaces = Some(seen.commit);
    let replaced = problem(repository.commit(&new, &quiet()))?;
    assert!(matches!(replaced, Problem::ChangedMeanwhile(_)));
    assert_eq!(game.git(&["log", "--format=%s"])?, "Agent\nThe start");
    Ok(())
}

/// Some projects write a version or a list of changes into the commit that was just made.
#[test]
fn a_hook_that_changes_our_commit_is_a_part_of_it() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.write("version", "1")?;
    game.save("A version")?;
    game.hook(
        "post-commit",
        "[ -n \"$AGAIN\" ] && exit 0\nexport AGAIN=1\necho 2 > version\ngit add version\n\
         git commit --quiet --amend --no-verify --no-edit",
    )?;
    game.write("mine", "x")?;
    let repository = game.open()?;
    let new = new_commit("Mine", whole(&repository.state(&quiet())?, &["mine"])?);
    let committed = repository
        .commit(&new, &quiet())
        .map_err(|error| told(&error))?;
    assert!(committed.left.is_none(), "{committed:?}");
    assert_eq!(game.git(&["rev-parse", "HEAD"])?, committed.commit.as_str());
    assert_eq!(game.committed("version")?, "2");
    // The index knows what the hook added, so the next commit does not undo it.
    assert_eq!(game.git(&["diff", "--cached", "--name-only"])?, "");
    Ok(())
}

/// Somebody opens another branch in the moment in which our commit is taken back.
#[cfg(unix)]
#[test]
fn a_commit_is_taken_back_from_its_own_branch() -> Answer {
    let mut app = App::new()?;
    let folder = app.game()?.folder;
    let once = app.path("once").display().to_string();
    app.between(&format!(
        "case \"$*\" in *'commit --quiet --file'*) if mkdir '{once}' 2>/dev/null; then {AGENT} 2> '{once}-says'; fi;;\n\
         *update-ref*) (unset GIT_REFLOG_ACTION; \"$git\" switch --quiet --create agents);; esac"
    ))?;
    let game = crate::support::Game { app: &app, folder };
    game.write("mine", "mine\n")?;
    let repository = game.open()?;
    let new = new_commit("Mine", whole(&repository.state(&quiet())?, &["mine"])?);
    let committed = repository.commit(&new, &quiet());
    let agent = std::fs::read_to_string(app.path("once-says")).unwrap_or_default();
    assert_eq!(
        game.git(&["log", "--format=%s", "main"])?,
        "Agent\nThe start",
        "{agent} {committed:?}"
    );
    // The new branch began at our commit, and stays as somebody made it.
    assert_eq!(game.git(&["log", "-1", "--format=%s", "agents"])?, "Mine");
    let left = committed.map_err(|error| told(&error))?.left;
    let left = left.ok_or("nobody told about the other commit")?;
    assert!(
        matches!(left.problem(), Problem::Crossed(_)),
        "{}",
        told(&left)
    );
    Ok(())
}

/// Many projects stash what is not in the commit, run their tests, and bring it back. That moves `HEAD`
/// from a commit to the same one.
#[test]
fn a_hook_that_stashes_and_says_no_makes_no_commit() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    for hook in [
        "git reset --quiet --soft HEAD",
        "git stash push --quiet --keep-index --include-untracked\ngit stash pop --quiet",
    ] {
        game.write("src/main.rs", "changed\n")?;
        game.write("wrensmith.toml", "also\n")?;
        game.hook(
            "pre-commit",
            &format!("{hook}\necho 'the tests fail' >&2\nexit 1"),
        )?;
        let repository = game.open()?;
        let what = whole(&repository.state(&quiet())?, &["src/main.rs"])?;
        let committed = problem(repository.commit(&new_commit("Mine", what), &quiet()))?;
        assert!(
            matches!(&committed, Problem::Hook(name) if *name == "pre-commit"),
            "{committed:?}"
        );
        assert_eq!(game.git(&["rev-list", "--count", "HEAD"])?, "1");
    }
    Ok(())
}

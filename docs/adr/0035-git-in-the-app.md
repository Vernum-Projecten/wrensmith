<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0035: Git is a full part of the app, and runs the Git of the computer

Status: accepted, 2026-12-29. Points 10 to 16 added on 2026-12-30.

## Context

The plan had one small Git view at the very end. The owner asked for full support, with a
real history and a way to get a project from GitHub, like RustRover has, because most
projects of this kind are in Git.

The [research](../research.md#git-in-the-app) compared three ways to talk to Git and two ways
to sign in to GitHub and GitLab.

## Decision

1. **The app runs the installed `git`.** It has the sign-in, SSH keys, signing, hooks and LFS
   that you already set up. `gix` cannot push yet. `git2` brings a GPL library with an
   exception and its own SSH.
2. **GitHub and GitLab go through their own programs,** `gh` and `glab`. You sign in there, in
   the browser. The app stores no token. Without them you can still use every Git server
   with a link.
3. **The app asks for trust before the first Git command** in a folder that you open. The
   settings and hooks inside a project can start programs.
4. **The words are those of Git:** commit, push, pull, fetch, branch, merge, stash. Every guide
   and every error uses them. A tooltip explains each one.
5. **A scene shows as a scene.** The history, a merge and a pull request show pictures and a
   list of changed things. You can ask for the history of one thing.
6. **Nothing is lost by accident.** Throwing away, going back and rebasing ask first, and the
   app makes a checkpoint before them.
7. **An AI pushes nothing through our tools.** The MCP server gets no command to commit, push or
   merge. An AI tool can still use Git in its own terminal, under its own rules.
8. **Git has its own menu,** between Task and Tools, and the branch
   stands in the status bar. The header is for what you use all the time. The list of branches
   opens there as a tree, with the recent ones first, folders that open and close, and a
   search. It stays usable with hundreds of branches.
9. **Icons** come from GPUI Kit, which has the Git icons of Lucide. The
   screen that gets a project shows the official logos of GitHub and GitLab, from their own
   packages and unchanged. The owner chose this. GitHub asks for permission to use its logo,
   so that is settled before the first public release.

10. **Git 2.34 is the oldest one** that we use, from November 2021. Ubuntu 22.04 has it. With an older one
    the check of the computer says so and shows how to get a newer one, and no command runs. We held the tests
    against 2.34.1 and 2.54.
11. **The app does not touch the index of the user** before a commit is there. It commits from a copy, so a
    hook that says no changes nothing, and what somebody put into the index with another tool stays.
12. **The app is stricter than Git** where Git loses work without a word. A merge and a rebase write
    over an ignored file, also with `--no-overwrite-ignore`. The app looks for such files first and stops.
13. **Another repository inside the project is never entered.** A commit can hold which commit it is at. Its own
    state is not shown, because asking for it starts the programs that its settings name.
14. **The app asks for a sign-in only when Git asks,** and forgets the answer. A credential helper or an
    SSH agent of the computer comes first, as in a terminal.
15. **No name is made up.** Without `user.name` and `user.email` there is no commit, and the app says where
    to write them. Git would take the name of the computer.

16. **Other programs work in the same project at the same time.** An AI tool or an editor can write or commit
    between two steps of ours.
    - Files that are thrown away move into a folder of ours first, which is one step. Only then they are
      compared with the checkpoint, and what comes back takes a free place only. What somebody wrote in that
      moment stays, or the app names the folder with it. Before the folder goes, the app compares the content
      once more. Size and time say nothing there, because a program can write as much as before in the same
      moment, and on a FAT disk that moment is two seconds long.
    - Our commit has a name of its own in the log of `HEAD` (`git reflog`). That says for certain whether it
      was made and which commit came before it. When that is another one than the person saw, the app takes its
      own commit away again.
    - A commit of another program right after ours, with an index from before, can take ours back. The app
      tells it, unless that commit ends after our last look. Ours stays in the history and its files on the
      disk. Only a lock on the index would prevent it, for as long as all hooks run, and it would stay when
      the app is killed.
    - A guard against malware can hold up every move of a file. So a folder in which every file goes for good
      moves in one step, and the others move side by side. What somebody made in that folder in the last
      moment goes back. A folder to which a file comes back stays, because a terminal can be open in it.
    - Leaving a merge or a rebase is one command of Git that writes over files. The app compares right before
      it, and what is written in that short moment can be lost.
    - Everything that comes back is written into that folder first. A full disk and a filter that fails show
      before a file moves. Files with the name `.gitattributes` are done before the others, because Git reads
      there which filter a file needs.
    - The folder has a `.gitignore` of its own that covers all of it. The app keeps a note with the name of
      the folder in its own data, and locks that note while it works. Looks share the lock. A folder that Git
      has files of, or a link, is not ours, so nobody can send one with a pull. One without a note is shown,
      because its `.gitignore` hides it from Git, and the app touches nothing in it. The disk of the project
      needs no locks. That `.gitignore` goes last, so what cannot be deleted never looks like new files.
    - A project can be copied, get another name or lie on a disk that is away. So a note goes only with its
      folder, in the project that it was made for. Some notes stay for good. Each is one short file.
    - After a crash the app names the folder and offers to put the files back. Each one moves in one step
      that fails when something is in its place (`renameat2`, `renamex_np`, `MoveFileExW`), and never
      through a link. The app deletes nothing there, so a second crash loses nothing either.
    - The person sees each file that goes, also ones that nobody chose, as in a folder that has the place of a
      file. A file on another disk inside the project is not thrown away, because moving it is not one step.
17. **Every state that Git can be in has a way on.** The app goes on with a merge, a rebase, patches and
    picked commits, or leaves them. A bisect goes on in a terminal, and the app can leave it.
    - A conflict from a stash belongs to nothing that goes on. Its files are committed or thrown away one by
      one, and Git keeps the stash.
    - No file with the marks of a conflict is committed without a question. The app reads the version that the
      commit gets, which can be another one in the index than on the disk.
    - Leaving names every commit that no branch, tag or server has afterwards, also those that the person made
      in between. A new one after the question stops it. Git itself does not go back over a commit that was
      made in between, and says that all went well. The app goes back after the yes, and looks afterwards
      whether it is there. For patches only Git knows the way, so there the commits stay.
    - Git passes over a step when it was killed in the middle of it, and also after `git reset --hard`. The app
      makes one by itself in one case only. The list of Git names it (`done` in a rebase, the first line of
      `sequencer/todo` for copied commits), `HEAD` stands exactly where the last finished step left it, and
      nothing of the person lies in the files or the index that the step would write over. So nothing is
      guessed there.
    - It passes over a step without a question only when nothing can get lost by that. Either the app ended the
      step itself, and the log of `HEAD` has its commit with the number of the step. Or each file that the step
      changes stands in `HEAD` exactly as the step leaves it, so making it again would change nothing. For an
      undone commit Git itself writes its number into the message.
    - No author, title or time counts. We used the author with the time of the commit, the list and the log. But
      an AI tool makes several commits in one second with one title, changing a commit gives it a new time,
      `git reset --hard` writes a line into the log, a FAT disk writes times that are up to two seconds old,
      and a clock can be wrong. Each of these made the app pass over a commit without a word. So after a
      commit in a terminal that solves a conflict, the app asks once.
    - **What is staged is held against the step.** Files in the folder of Git only say which step it is, for a
      rebase of both kinds, a pick and a revert. We first took one of them as the sign that a step waits, and
      each was wrong somewhere: `git rebase` takes `CHERRY_PICK_HEAD` away, `rebase-merge/amend` is there before
      the person did anything, and `MERGE_MSG` stays after `git restore`, `git rm` and `git read-tree`. Git asks
      none of this, and commits whatever is staged with the author and the message of the step. So the app asks
      Git what the step changes and what is staged against `HEAD`. A file that the other branch renamed, or whose
      folder it renamed, counts under its new name.

      | What is staged | What the app does |
      |---|---|
      | Every file that only the step changes, and Git has its message | It goes on |
      | The same, and the message is gone, for example after `git stash` and `pop` | It asks. With "done", these files become the step, with its author and message |
      | A part of those files | It asks in the same way, and names the files |
      | Files, and none of them is of the step | It names them (`Problem::HasChanges`). They get a commit of the person, and then it asks about the step |
      | Nothing | It asks about the step. Of a pick or a revert, Git says itself that nothing is left |

      A file that both sides changed may be missing, because "ours" is a solution.
    - **What this cannot see.** Another change in a file of the step looks like its solution. A file of the person
      beside a whole step goes into the commit of the step, as with Git, because a solution can need a new
      file. A step whose files all stay as they are by right looks like one that was thrown away, so the app
      asks once. In a plain merge it asks nothing, because both sides stay in the history.
    - The person can make a commit of their own in between. For a pick and a revert, `git commit` would take that
      for the end of the step. So the app takes `CHERRY_PICK_HEAD` or `REVERT_HEAD` away for that moment.
    - Git takes each line of a message that begins with `#` for a comment when it goes on after a conflict, and
      stops when nothing else is there, as with "#123 repair". Then the app makes the commit first, with the whole
      message (`git commit --cleanup=whitespace`). For a rebase that is the message of the step, for a pick and a
      revert the one in `MERGE_MSG` without the names of the files that Git adds, and for a step that joins commits
      the messages of those, put into the commit before it (`--amend`). Git takes all of these as they are.
    - Where Git joins or rewords a commit without a conflict, such a line goes, as in a terminal. The app only
      helps when nothing would be left and Git stops.
    - When such a step is made again, `exec true` stands before it in the list. Git throws its half message away
      then. Otherwise it would lose the message of a commit that came since, and Git 2.34 would write a wrong one.
    - **A project can hide a submodule** with `ignore = all`. Git then leaves it out of a comparison, and takes two
      commits for the same one when only the version of a submodule differs. Each comparison of the app asks for
      submodules with `--ignore-submodules=none`. A rebase that began in a terminal can leave such a commit out, and
      the end names it.
    - **The app never makes a step that no list names.** Git takes a step out of `git-rebase-todo` first and
      adds it to `done` after that, so a kill in between leaves it in neither. The count in `rebase-merge/end`
      tells it. The app stops (`Problem::StepsAreLost`), shows both lists, and offers to leave the rebase, which
      brings everything back, or to go on without the step. We first made the step again when it seemed
      clear which one it was. That brought a commit back that the person had removed, because the list from
      before the editor does not know what they wrote. The line of that list is shown only when everything
      around the gap fits, and as what stood there at the start.
    - Up to Git 2.40 the count has the empty lines of the list too, until somebody goes on. macOS 15 has such a
      Git. The app takes them off then. When as many steps are lost as there are empty lines, it cannot tell,
      and only the end names their commits.
    - In all other cases the app asks whether the step is done (`Problem::IsItDone`). It shows what the step
      does, its commit, its files and the commits since Git looked last. Making it a second time could undo
      what the person decided, and passing over it could lose it. So there is a question also after
      `git reset --hard` in a conflict of a rebase. The question comes only when Git can go on after it.
    - **Nothing is lost without a word.** At the end of a rebase the app looks whether the history leads to a
      copy of each commit that the branch had. It names every other one (`WentOn::ToTheEnd`), also a commit
      that joined two branches when the rebase keeps branches. It says "you removed this" only when a list
      has `drop` for it, and "you passed over it" after `skip`. A commit that no list named, and that a
      branch, a tag or a server has, is left out.
    - A stop that the person wrote into the list, with `break` or `edit`, is `WentOn::Waits` and no end.
    - Git stops without `REVERT_HEAD` at a commit that is undone already. The app passes over it with
      `skip` as well.
    - After a kill, the changes of a step can lie in the files or the index. Git goes on only without them, so
      the app names them (`Problem::HasChanges`). When they are thrown away, the app makes the step again.
      Git 2.34 that was ended in the last moment of a rebase cannot end it any more. Leaving works, and the
      branch is as it was before.
    - Another program can commit in the moment in which Git goes back. That commit is on no branch then.
      `leave` returns it, so the person can make a branch for it.
    - With a conflict in `.gitmodules`, the question about trust reads what both sides name, and the settings
      for submodules come from both versions in the index. A mark that is part of a value still stops it, and so does
      a list where nobody knows what Git reads.
    - A Git that is ended hard leaves its lock, such as `index.lock`, and then every later command says that
      another Git works there. The app never removes a lock by itself. It shows the file with its age, and
      offers to remove it when the Git that made it is gone. Our commands set `core.lockfilePid`, so a Git that
      knows it (2.54 does, and 2.34 does not) writes its number beside the lock. Without that number, the offer
      comes only when the lock is older than a minute and no Git runs on this computer, as Git itself advises.
      The app cannot see a Git on another computer or in a virtual machine, so the question says that. After the
      yes it moves the file away in one step, and then looks at its content and asks again who holds it. When it
      is another one, it goes back.
    - A normal end of the app waits for a step that would leave files of two versions. When the app is killed
      in a switch, both kinds of files stay, and the app shows them as changes.

The order: getting a project, commits, branches, pull and push in phase 1. History, stash, LFS
and lists of projects in phase 2. Merging and pull requests in phase 3.

## Consequences

- Git must be installed. The setup screen checks it and says how, on all three systems.
- We read the output that Git makes for programs, with the language of Git set to English. A few refusals
  have no such output, and then we compare the English text. One that we do not know is
  `Problem::Other`, with the full words.
- The app starts itself again to answer a question of Git. Its `main` has to look for that first.
- Git does not tidy up after our commands. The app starts that itself in the background.
- GPUI Kit has no part that draws the lines of branches. We draw that column ourselves.
- Pull requests need `gh` or `glab`, and other servers have none in the app.
- Checkpoints stay as they are ([ADR 0007](0007-git-checkpoints.md)). They never touch the
  project's own Git.

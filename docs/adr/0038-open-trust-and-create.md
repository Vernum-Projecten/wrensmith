<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0038: How a project is looked at, trusted, made and built

Status: accepted, 2026-12-30

## Context

A project that you download can run programs as soon as a tool looks at it. Cargo reads
`.cargo/config.toml`, `rustup` reads `rust-toolchain.toml`, `rust-analyzer` starts Cargo by itself,
and Git runs hooks and filters. Even `cargo metadata` can start a program that the project names.
The app has to say what is in a folder before anyone trusts it (PRJ-4, GIT-6).

[ADR 0032](0032-fixed-from-the-first-release.md) says that trust belongs to an id and a full
folder. It left open what happens when the files change afterwards.

## Decision

### Looking

1. Before trust the app only reads files. It reads `Cargo.toml` and `Cargo.lock` with `toml_edit`,
   the parser that Cargo uses, and Git's settings with `gix-config`. No program starts.
2. Nothing outside the folder is read through a link or a path that the project names, with these
   exceptions. The tools read these files too, so a change in one has to show:

   - the settings files that Cargo, `rustup` and `rust-analyzer` find in the folders above
   - a repository of Git in a folder above, or one elsewhere that names the project back
   - a file that the settings of Git include with `include.path`, also before you trust the project.
     The app compares its text and does not show it. The same goes for a folder that `core.hooksPath` names. The question says at the setting that it leads out of the
     repository, and that the app does not show which programs can start from there.

   On Windows no link is followed to another computer.

   Windows opens one file for many names: `repo.`, `repo::$DATA` and `C:repo` can all lead to `repo`,
   and `way/../repo` can be another folder than on macOS and Linux when `way` is a link. A name in a
   project that can mean two things there counts as one that we cannot read. So the project may
   ask you to write it in another way, and we never look at another file than Git or Cargo opens.
3. A folder that belongs to a workspace higher up is opened from there. The app offers it.
4. One look has one budget: 200,000 files, folders and patterns, and ten seconds. Then it ends, says
   that there was too much, and gives what it has. The app can stop it earlier.
5. **What we do not know is never called harmless.** A package outside the project, one that cannot
   be read and a look that ended early make the answer to "does code run in a build" unknown.
6. **A text of a project is a type.** `Foreign` writes out signs that cannot be seen or that turn the
   direction of the text, so a screen cannot show a name that looks like another one.

### Trust

7. **Trust is a type.** `TrustedProject` is the proof, and only the file with your answers makes
   one. `wrensmith_process` runs a program in a project only with that proof, so forgetting to ask
   does not compile.
8. **The answer lies outside the project,** in `trust.toml` in the data folder. A copy, a clone, a
   moved folder and another project in the same place are asked about again. The id in
   `wrensmith.toml` is public, so a copy can have the same one. The app also keeps the number that
   the disk gave to the folder, the moment when the folder was made, and the UUID of the disk. A backup on
   another disk can have the same number and the same moment, and not the same UUID. Windows gives a shorter
   number for the disk.

   **Some disks say too little.** FAT and exFAT number their folders alike and have only a small number of
   their own. A disk of a network has none, and others do not know when a folder was made. On macOS and Linux
   an answer about such a disk stays in the memory of the app. It ends with the app, or when the app sees that
   the disk was away, or that another one was in its place. The question says so. On Linux before 6.8 nothing
   tells two disks with FAT apart, so a project there cannot be trusted. The same goes for a project in a folder
   of WSL that is open on Windows, because its disk has the number 0 there.

   **On Linux the app holds such a folder.** Linux makes up the number of a folder on FAT and exFAT, and makes up
   another one after it forgot the folder. On exFAT the moment when the folder was made moves too, with each file
   that Cargo or the app moves into it (`docs/research.md`). A folder that is watched is never forgotten, so the app
   watches it from before the look that the question shows, until the answer ends. That is one watch for each
   answer. The engine watches the folder that it got too. An open folder would do the same, and then nobody
   could take the stick out. The app opens the folder only when the system gives it no watch, and then the
   question says that the disk has to stay until the app ends. The engine can meet that limit when the app did
   not, because other programs use watches too. Then it keeps the folder open while the 3D view runs, and
   nobody says so. Closing the project lets the disk go. When the folder
   is deleted or its disk goes, the watch ends and the answer with it, because another folder can get the
   number then. The app does this for every disk whose answer stays in its memory, also for kinds that we did not
   try. A disk with something else that moves asks once more, and never trusts another folder.

   **A folder that is away is not another one.** While its disk is gone, nothing starts and nothing is
   asked. An empty folder counts as away too, because Linux leaves one where a disk was connected. For a
   moment after that, Linux can still not know which disk it is. Nothing starts then either, and the
   earlier answer holds again as soon as Linux knows it.

   **What passes in a moment ends nothing.** A virus scanner or too many open files can close a folder, or a file
   that names programs, for a moment. The app and the engine look up to seven times in two thirds of a second
   before they say that something cannot be read. They share that rule in `wrensmith_place`.

   **Your answer writes nothing in the project.** A new project gets its id from its template. Any other
   one is known by the number of its folder until you save a setting of the project. Then the file
   changes anyway, and the app adds the id: the one that it already knows for this folder, or a new
   one. An untracked `wrensmith.toml` that nobody asked for would make `git switch` refuse, as soon as
   the other branch has that file.

   So the same folder without an id is the same project. That is how a branch from before the file was
   committed looks. When the app knows an id for the folder, another id asks again, and so does one that
   cannot be read. While it knows none, any id is accepted, and not only the first one. The app learns
   it with your next answer or when you save a setting of the project. The number of the folder has to
   fit in every case, and so do the programs.
9. **What asks again after a change:**

   | What changed | What the app does | Why |
   | --- | --- | --- |
   | Any sign in a settings file that Cargo, `rustup` or `rust-analyzer` reads, also in a folder above and in an included file | Asks again | They start something that is no code of the game, rarely change, and take seconds to read |
   | One of these files cannot be read, or leads out of the project | Trusts nothing and builds nothing, and says which file | Nobody knows what it starts |
   | An adapter for an AI tool | Asks again | It names a program to start |
   | The code, its build scripts and macros | Nothing | They change all day, and can do nothing that the game itself cannot do |
   | A file for an AI tool | Reports a new one that can start programs, without a question | The tools write these files while they work, and ask themselves |
   | A setting of Git that starts a program, a new hook, a file outside the project that the settings include | Tells it, and asks before the next Git command | A build does not use them. A pull can change them, in a file that the settings include or in a shared folder for hooks |
   | Another setting of Git, or the text of a hook that was there | Nothing | Git writes its settings all the time, and what a hook does is code |

   A question that comes too often is answered without reading. So the app asks only where the
   answer says something new.

   The app compares whole files, and does not choose the settings that matter. A list of those had
   holes, and a hole here starts a program without a question. The price is a question for a
   changed comment.

   **The app keeps the last ten answers about a folder,** and as many about Git. You saw each of them,
   so switching between branches with other settings asks once for each and then no more. The
   oldest leaves when there is an eleventh. Taking the trust back removes all of them, and so does
   another project in the same place. It counts at once in every window, because each proof reads the
   file with the answers again. Only an answer that could not be kept holds until the app ends.
10. A setting of Cargo or a part of the settings of Git that we do not know is shown as one that can
    start a program. A later version can add one.
11. The app looks at these files again just before each build.
12. **Git has its own question and its own proof.** `TrustedGit` is a type beside `TrustedProject`, and
    the answer about the project gives both. A new project from a template is trusted by itself, but its
    folder can lie in a repository with settings that start programs. Then only the question about Git
    stays open. A game, an agent, a pull or a tool such as Git LFS can change what Git starts, and that
    is no reason to stop a build. So the app compares it shortly before each Git command, and asks for
    Git only when it is new.

    `wrensmith_process` refuses a program named `git` in a folder of a project without this proof. It
    goes by the name, so it does not notice Git behind a link with another name. The exception is
    `git init` for a project without a repository, which takes no other argument.

    **What is compared:** the settings that start programs, the names of the hooks, and the whole text of
    a file outside the project that the settings include. Of a file inside, only such settings count.
    A folder for hooks outside the repository is compared too, with its names and what is in the files, because
    another project can fill it. With more than 100 files, or one that cannot be read, nobody knows what Git runs,
    and the app uses no Git. A folder that your own settings of Git name outside the project is not read.
    One in the folder where Git is installed is not read either. The question says the same sentence at
    `core.hooksPath` then.

    **What can change without a question.** A script in a folder below the hooks, which a hook can start. And a
    file outside the repository that a hook in it leads to with a link: the app shows the name of the hook, as
    it does for every hook in the repository, and does not compare what is in it.

    **The look can go to places that the repository names.** On Windows it follows no link to another computer.
    On macOS and Linux a disk of a network has a folder like any other. When its server does not answer, a
    call of the system can wait for a long time, and the ten seconds of the look cannot stop it. On macOS a
    setting such as `include.path = ~/Documents/more` can make the system ask whether Wrensmith may open that
    folder, before the person trusts the project. The app looks there all the same: without a look it would not
    notice a change, and then a program could start that nobody agreed to.

    The app does not compare whole files here, because Git writes into its settings with each new
    branch. It reads submodules by any name, and a worktree whose repository lies elsewhere when that
    repository names the worktree back. Your own settings of Git count where they name a folder for
    hooks inside the project, and where they say something about the owner of a repository. The app asks
    Git which files those are, with `git var`. A Git before 2.42 cannot tell, and then the app looks in
    `/etc/gitconfig`, `~/.config/git/config` and `~/.gitconfig`. When the question fails, a setting could
    be missed, so the app asks again before it uses Git. Settings that only stand in variables,
    such as `GIT_CONFIG_COUNT`, are not read.

    **When one of these files cannot be read, nobody knows what Git starts, so the app does not run it
    there.** That also holds for a `.git` file that leads to a repository which does not name the
    project, as `git init --separate-git-dir` makes it, and for a folder of the project in which another
    repository lies.

    **Git gets told which repository was checked,** with `GIT_DIR` and `GIT_WORK_TREE`. So a fault in how
    we look for it, or a repository that appears in the last moment, does not lead Git to another
    one. What this costs:

    - Git checks who owns a repository (`safe.directory`), and whether a bare one may be used
      (`safe.bareRepository`), only when it looks for one itself. This turns both checks off, so the
      app does them. The next part says how.
    - When the settings of the repository name a working folder with `core.worktree`, or say
      `core.bare`, Git only gets `GIT_DIR`. Otherwise it would treat another folder as the working one.
    - Only Git gets these variables. An AI tool or `gh` works in several repositories, and would do all
      its Git work in this one.
    - A `GIT_DIR` in the `Start` itself wins. Nothing sets one today, and checkpoints use no Git.

    A test makes many random layouts and holds what we find against the real Git: the same folders, or
    the answer that we cannot read it.

    **In a repository of another user the app runs no Git,** by the rules of Git 2.98. The `.git` file,
    the folder that holds it and the repository have to belong to you. There is no `TrustedGit` for
    another one, so no part of the app can forget the check, and it is done again shortly before each
    command. The rest of the project works.

    - What you allowed in your own `safe.directory` counts, and the same key in a repository does not.
      The app never writes there. It says whose folder it is, and shows the command of Git that allows it.
      It shows the command only when the path has nothing but letters, digits, spaces and the signs
      `/ . _ - + , = @ : ( ) [ ] # & ~`. Each shell gives other signs a meaning, and some do so between
      quotes.
    - `safe.directory = .` allows a repository only for a command that runs in its first folder. An entry
      with other upper and lower case counts when the disk takes it for the same folder, which Git on
      macOS does not do. `~name`, the home folder of another user, allows nothing.
    - For the administrator the user behind `sudo` counts too. On Windows the group of administrators
      counts when you are in it, and so does your home folder.
    - On Windows the app only says that the folder belongs to somebody else, or that the disk keeps no
      owners. No library that is kept up gives the name of the owner without `unsafe` in our code.
    - A disk without owners differs by system. macOS gives such a disk to whoever asks, so Git works.
      Linux takes the owner that was chosen when the disk was connected. On Windows nobody owns a folder
      on FAT or exFAT. Git for Windows also asks for no owner behind a path that starts with the name of
      a computer, such as a share or a folder of WSL, because Windows would sign you in there. There Git
      stops, and so does the app, until you allow the folder.
    - `git init` works in a folder of somebody else, and every command after it stops. So the app makes
      no repository there, and the new project works without one.
    - With `safe.bareRepository = explicit`, Git and the app leave a folder alone that only looks like the
      inside of `.git`. Git 3.0 will do that without the setting. When it is out, the app has to follow.
    - A settings file of yours that cannot be read allows nothing.

    A test holds the rules for `safe.directory` and `safe.bareRepository` against the real Git, with
    `GIT_TEST_ASSUME_DIFFERENT_OWNER`. The rules for disks, shares, `sudo` and administrators come from
    the source of Git, and only exFAT on macOS was tried.
13. **A repository inside the project that no file names cannot be found without Git.** Git can run its
    `core.fsmonitor`. `git add -A` does, also with `diff.ignoreSubmodules=all`. With a separate store, as
    [ADR 0007](0007-git-checkpoints.md) first proposed it, it does so from the second time on. Leaving submodules out
    of the settings is therefore no protection for that command. Only `wrensmith_git` runs Git over the
    files of a project. It never uses `git add -A`, and proves with a test that no command enters such a
    folder ([ADR 0035](0035-git-in-the-app.md)).
14. Adapters of a project lie in the folder `wrensmith-adapters`, one TOML file each. They do not lie
    in `.wrensmith`, which Git ignores and which you can delete.

### New projects

15. A template is a folder with a description and files. A new folder is a new template, without a
    change in the code. The first two are an empty 3D game and an empty 2D game. Each starts with the scene
    `assets/scenes/first.bsn`, and reads it with our library ([ADR 0049](0049-scenes-in-games.md)).
16. A project is written into a hidden folder beside its place and then gets its name. So there is
    a whole project or none. The mark that lets the app remove such a folder after a crash goes last,
    after the new name. A crash in that last moment leaves one small file in a whole project, and its
    text says that you can delete it.
17. The name of a game can be any text. The folder and the package get a name that the app makes from it with
    the crate `deunicode`: "Zoë's Farm" goes into `zoes-farm`. That name follows `cargo new`, and has to work on
    all three systems. When the name of the game has no letter and no digit, the app asks for one for the
    folder. The name of the game stands in `Cargo.toml` under `[package.metadata.wrensmith]`, a table that Cargo
    leaves to other tools, and in the title of the window of the game.
    A project can write any text there, so the question about trust shows the package and never that name.
18. The version of Bevy stands in one place in our code. The templates and the check of an opened
    project both take it from there. A new project gets no `Cargo.lock`, so its first build takes
    the newest versions that fit. The run at night builds every template and finds one that broke.
19. What a template puts in your project is yours. It is under CC0-1.0, MIT or Apache-2.0, at your
    choice, so it asks nothing of your game.

### Building

20. `wrensmith_build` is a crate of its own. It runs programs, and `wrensmith_project` must not
    know the crate that starts them.
21. The compiler's messages come from the JSON that Cargo promises. No message says how many parts
    there are, so that number comes from Cargo's progress bar. If a later Cargo draws it in another
    way, the app shows the finished parts without a total.
22. The app installs nothing. It tells `rustup` not to download a missing toolchain, and shows the
    official page or command.

## Consequences

- **After a restore from a backup, or a move to another disk, the app asks again,** because it is
  another folder with the same content. That also holds for a folder that you delete and clone
  again. Updating files inside the folder changes nothing. A USB stick with FAT or exFAT
  asks again after each start on macOS and Linux, and so does a drive of a network. So somebody whose home
  folder is on another computer is asked every day.
- A true copy of a whole disk in the same place looks like the first one. A setting in it that names other
  programs asks again, and other code does not. On Windows that also holds for a disk that somebody gave the
  same number.
- **The engine reads and saves only in the folder that was trusted.** It opens the folder for each file,
  compares its mark, and lets go. Holding the folder all the time would keep a person on Windows from moving
  it, and a disk on macOS from being ejected. On Windows nobody can move the folder while one file is opened
  or saved. That takes a few milliseconds, and up to two seconds while another program holds the file.
- **A save fails when somebody moves the folder of the file inside the project meanwhile,** as Git can do.
  The new text would be in the folder that moved. Two folders that swap back in between are not noticed.
- Someone who can replace the content of a trusted folder, and not the folder itself, is not
  noticed. They change code, as a pull does.
- A project whose Cargo settings include a file outside its folder cannot be trusted. Open the
  folder that holds both.
- Between the last look and the start of Cargo a file can change. Only a program that runs already
  can use that moment.
- Between the last look and the moment when Git reads its settings, a file can change too.
- A project whose answer has no id accepts any id in its folder. Someone who can write it there can
  already change the code.
- Ten answers mean that a program you agreed to last week starts again without a question when its old
  settings come back. Take the trust back when you regret an answer.
- What a hook or a program that the settings name does inside can change without a question, as the code
  of the project can.
- A program that starts Git by itself, such as `gh` or an AI tool, does not have `git` as its name. The
  part of the app that starts one has to use the folder with the proof for Git.
- Code that you pull into a trusted project runs without a new question, as in other editors.
- The check of a downloaded project sees its own build scripts and macros. Those of the crates it
  downloads are not looked at, and the question has to say so.
- A project in the middle of a merge conflict in `wrensmith.toml` is asked about again, because its
  id cannot be read.
- `gix-config` brings about 25 small crates of the same project along.

## Sources

Read on 2026-12-30:
[Cargo configuration](https://doc.rust-lang.org/cargo/reference/config.html),
[Cargo for other tools](https://doc.rust-lang.org/cargo/reference/external-tools.html),
[toolchain files of rustup](https://rust-lang.github.io/rustup/overrides.html),
[repository layout of Git](https://git-scm.com/docs/gitrepository-layout),
[settings of Git](https://git-scm.com/docs/git-config),
[settings of rust-analyzer](https://rust-analyzer.github.io/book/configuration.html),
[setup of Bevy](https://bevy.org/learn/quick-start/getting-started/setup/). The
[research](../research.md#opening-making-and-building-a-project) has the rest.

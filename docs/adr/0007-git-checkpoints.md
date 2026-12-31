<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0007: Store checkpoints outside the project, without Git

Status: accepted, 2026-12-30. It replaces the proposal of 2026-12-29, which kept them in a Git store
of their own.

## Context

An AI session touches code, scenes and models together. Editor undo covers the open scene only.

The proposal was a bare Git repository for each project, with the project as its work tree, as bunshn
and Cline have it. Three things speak against that:

- **Git runs programs of the project.** With `core.fsmonitor` in a repository inside the project,
  `git add -A` started it. Filters, such as the one of Git LFS, and `.gitattributes` change what is
  stored. Each of these has to be turned off, and the next one that Git gets as well.
- **It is slow for a game.** 20,000 files and 13 models, 3 GB together, took `git add` 63 seconds and
  `git fast-import` 90 to 112 seconds. Our own store took 8 seconds, and 44 while the computer was busy.
- **Git has to be there,** in a version that we know, and may not be the one of macOS that opens a window.

## Decision

`wrensmith_checkpoint` reads the project itself and keeps the contents in the data folder of the app. It
starts no program.

1. **A content is kept once,** under its SHA-256. One of 256 KiB or more is a file of its own. The
   standard library copies it, and a disk such as APFS shares the room of a copy until one of both
   changes. Smaller ones stand behind each other in one file for each checkpoint, with a list in JSON,
   because making 20,000 files takes over a minute with a virus scanner. A content that the app has at hand
   is compared with the stored one, and written again when that is damaged or gone. Each new checkpoint looks
   whether everything of the earlier ones is there in its size, and names the ones that are not whole. Only
   reading finds a content that changed, so the app reads the whole store when nothing else happens. It
   remembers what was wrong until it is right again or gone, and the next checkpoint writes that again when the
   project still has it.
2. **Each folder has a list** of its names in JSON, which is a content too. What did not change takes no
   room again. An empty folder has a list, so it comes back.
3. **Everything can be read without us:** plain files, and lists as text.
4. **What is recorded:** the bytes of a file, who may read, write and run a file or folder, and where a
   link leads. On Windows the rights are only the mark for read-only files. Nothing turns line endings or a
   model of Git LFS into something else. A pointer of Git LFS that was never downloaded stays a pointer.
5. **What is left out,** and each checkpoint says so with the reason:

   | What | Why |
   | --- | --- |
   | What Git ignores, with the `.gitignore` files, `info/exclude` and your own list | You said that it does not count |
   | A folder with a `CACHEDIR.TAG`, such as `target` | A program can make it again |
   | `.env`, key files and files with passwords, by their name | They would lie in a second place |
   | `.git`, `.jj`, `.hg` and `.svn` | They are the history, which stays yours |
   | Another repository in the project, such as a submodule | It has its own history |
   | Pipes and sockets, and files that the system does not let us read | There is nothing to keep |
   | A file that goes away before we read it | There is nothing left to keep |
   | A file that a program writes to the whole time | It would be a mix of two states |

   When the folder of the project itself goes away in the meantime, there is no checkpoint.

   A file that Git tracks although a rule ignores it is left out too. A secret, and another repository, stays
   out and is never changed, also in a folder that is left out as a whole.
6. **Restoring** records the present state first, and compares everything that will go with what the store
   really has. It then writes every earlier file into a folder of ours in the project and compares its
   SHA-256. Only you can open that folder, and a second disk in the project gets one of its own. Only then a
   note in the store says that the project changes, and files only get another name from there on. A full
   disk, a damaged checkpoint, a folder that may not change, or a file that another program holds on Windows
   shows before anything changes. Files and folders get the rights that they had, and never more in between.
   When contents are damaged, the answer names each file. You can go on without them, and what stands there
   now stays. The same goes for a restore that stopped in the middle. Only when the list of the first folder is
   damaged, nothing can come back: the store has the contents then, and not their names. The answer says so.
7. **When it stops in the middle,** the note stays. The app asks at the next start whether to go on or back.
   Both ways first record the mixed state, so what somebody wrote since then is safe too. A file that somebody
   wrote to after it went, because a program still had it open, gets its place back. When something else
   stands there by now, it gets a free name nearby, such as `scene 1.ron`. Nothing is replaced for it. When
   its own disk has no folder for it, because somebody made a repository there, it is copied to one of the
   project. The answer says where the text stands and which checkpoint has it. A second disk that is not
   connected does not keep the restore from ending. The answer names that disk, and a text on it comes back
   into the project when the disk does. Both checkpoints stay until then. Our own folder goes only when we
   looked into it, because a disk can come back at any moment.

   Our folder can lie in a folder of the project that gets another name: on a second disk, or when the first
   folder of the project may not be changed. Its own name is random, so the app then looks for it in the whole
   project. When it is nowhere, nobody knows whether it was deleted or moved out of the project. The answer
   says so, and the app looks again each time the project opens, until you say that it does not come back.
   The answer also names the checkpoint with what you did after the crash.

   **The note itself can be damaged.** Then nobody can go on or back any more, and restoring, cleaning up and
   deleting stop with an answer that says so. `recover` is the way out, and you choose it. It looks for our
   folders in the whole project, and gives each text that no checkpoint has a place there. The first one is
   `recovered`, the next `recovered 1` and so on, because only the note had their names. A folder with
   something else in it stays, and the answer names it.
   Then the note gets another name in the store, so somebody can still look at it. The checkpoint with the
   state before that restore is in the list as before. One on a disk that is away is found when you ask again
   with the disk. A folder is left alone when a restore still needs it: this store waits for it, or it lies in
   another project that is in its place. An earlier store of this project and a copy of it elsewhere know the
   same folders, and do not count. When the project of such a store is not in its place, nobody knows, so the
   folder stays and the answer names it. The answer also names each folder of the project that nobody may look
   into, because one of ours can be in there. The first checkpoint that can look into it names ours again.
8. **What no checkpoint has is not deleted or replaced.** That holds for what is left out now or was left
   out then, and the answer lists each of them. An ignored file that the checkpoint does have is recorded
   before it goes back. For a file that changes while the restore runs:

   - A file that goes is not deleted. It moves into our folder, and its content is compared there with the
     checkpoint. One that differs moves back, and the answer names it. No time or size is trusted for this.
   - All of them are read once more at the end, because a program can keep a file open and write to it after
     it moved. Finishing after a crash does so at its begin and at its end.
   - macOS and Linux exchange both files in one step, and Windows does it with `ReplaceFileW`. On macOS the
     app asks the disk first whether it can, because FAT writes over the old file on versions before 27.2.
     On a disk that cannot do so nothing stands in the place for a moment. After a crash there, going on
     and going back both work, because the note has every place.
   - Some disks know no move that refuses a taken place, such as those of a network. When an editor saves
     twice in that moment, the first of both versions stands beside the last one, as `scene 1.ron`, and the
     answer names it. That holds for each move of a restore. A version in our own folder gets a place in the
     project first, because that folder goes in the end.
   - **One gap stays:** a program that still holds a file open and writes to it after that last look writes
     to a file that is gone. The same goes for one that has the file mapped into its memory, when the system
     does not show the change yet. The version before that is in the checkpoint.
   - **A second gap stays on some disks:** FAT and exFAT on macOS, and some of a network, know no move that
     refuses a taken place, and no second name for a file. There the app looks whether the place is free and
     then moves the file. A file that another program makes between the two is written over. A program that
     aimed for that moment met it with 2 of 400 files on FAT, and with none on APFS. An empty file that holds
     the place first would not close it, because most programs write into such a file or replace it. After a
     crash the empty file would also stand where a file of yours belongs.
9. **Git shows the restored files as changes.** The branch, the index, the stash and a merge that is
   going on stay as they are.
10. **One session works on a store at a time,** also from another app. The others wait and can stop
    waiting. The system ends the lock with the program.
11. **Cleaning up:** a checkpoint goes after 30 days. The newest ten stay, however old they are. So does
    one that you keep, one that an unfinished task needs, and both of an unfinished restore.
12. **Finding the store again:** by the number of the folder on its disk, the moment when it was made and the
    UUID of the disk, as with trust ([ADR 0038](0038-open-trust-and-create.md)).
    That is enough without a question for the same place, and for a folder that moved on the same disk.
    - The app asks you when it cannot be sure. Then it shows what stands in the old place, and says why it
      asks and that no answer loses anything. Until you answer, no store changes hands.
    - **A wrong answer loses no checkpoint.** The project goes on in a store only when nothing says that it was
      made for another folder. From any other one it gets a copy, and the first store stays as it is until
      you delete it in the list. Handing the store over would be shorter, and cleaning up would then delete
      what the first project had. Keeping its checkpoints for good and asking the first project later would
      need two owners in one store. The contents of a store never change, so the copy gives them a second name,
      a hard link. That takes no room on APFS, NTFS and ext4. FAT, exFAT and ReFS know no second name, and NTFS
      has at most 1,023 of them for a file. There the app copies the file, which needs the room and the time
      for it. The copy gets its place in one step when it is whole.
    - A disk with FAT or exFAT, and one of a network, says too little on macOS and Linux to be known again. So
      for a project there the app asks each time.
      When the disk gets another place, it finds the checkpoints by the name of the folder, and asks too.
      It also reads every file on such a disk again for each checkpoint, because another disk can stand
      there.
    - Nothing stands in the old place any more, and the new folder has its name: that is a question too. So a
      project without an id is found after a copy to a new computer, also when your user name is another one
      there.
    - A store without a checkpoint hides no question. That is how a backup looks that you opened once while
      the first project was still there. When you say that it is another project, the app writes that down
      and asks no more about those checkpoints.
    - **The app does not ask** about a project without an id that came to another disk or computer and also got
      another name. Nothing is left to know it by. The list of all stores says for each one where its project
      was, how many checkpoints it has and when the last one was made. You can choose any of them by hand,
      also one that its own project uses, because you get a copy. The same goes for a store whose own note is
      damaged, so that it no longer says whose it is. The list names the stores that cannot be read, and says
      when nobody can know whether a project still uses its store.
    - The app compares the folder again before each work with the checkpoints. When another one took its place
      while the project was open, nothing is recorded or restored. A disk with FAT says too little for that.
    - A copy of a whole disk has the same numbers as the first one. When both are connected, each project
      has a store of its own. When the disk of a store is away and its numbers appear at another place, the
      app asks.
    - Another id in `wrensmith.toml` is another project. The same place or the same id is only a hint, and
      a new clone has them too. A copy beside the first project gets a store of its own.
    - A store without a checkpoint serves its own place only. Two open projects would otherwise share it.
    - **Nobody can tell this:** two copies of one disk, connected one after the other in the same place.
      Everything that the system says about them is the same, so both use one store. A project on the
      second one can then get back what was on the first one. The state before each restore is recorded, so
      that can be undone. On macOS and Linux it is the same with two disks with FAT whose projects have no id.
      The app asks each time there, and a wrong yes puts both into one store. After 30 days cleaning up can
      delete what the first one had.

    A store that cannot be read is named, because it can be the one of this project. After its repair two
    stores can fit. An empty one steps back, and between two others you choose. Such a store can also have a
    restore that stopped, which the new one knows nothing of. The answer says so, or that nobody can know.

## Libraries that exist

We read both on 2026-12-30, and tried `rustic_core` with the same project of 3 GB. The numbers are in
[research](../research.md#checkpoints).

- **`gix` 0.91, the `gitoxide` project,** writes Git objects without Git, so no program would start. It
  would keep the promise that Git can read the store. We would still write our own walk, the reasons for
  what is left out, the whole restore, the lock and the cleaning up. Its own list names `restore` and
  differences between contents in a pack as open, and has nothing for removing old objects. So it saves us only the files
  of the store, and costs the shared room on APFS.
- **`rustic_core` 0.15,** which makes backups in the format of restic, comes closest. In one thing it is
  better than ours: it cuts files into pieces, so a model of 210 MB with a small change took 0.3 MB, and
  ours takes 210 MB. We do not use it for these reasons:
  - It restores by writing into the files of the project. A crash leaves half a file, so point 6 would be
    our own all the same.
  - Its store is always encrypted. We would have to keep a password beside it, and nobody could read the
    store without a tool for restic.
  - It calls itself an early version whose interface changes, and brings 56 packages that we do not have.

When the store grows too much for people with large models, cutting them into pieces is the first thing to
look at. `rustic_cdc` does only that. The lists have a version, so such a content can come beside the
others.

## Consequences

- Checkpoints work without Git, in a repository that Git refuses, and in a project that you do not trust.
- The format is ours, so we have to keep reading old ones. Each file has a version.
- The small files of a store, such as the one of a checkpoint and the notes, have the SHA-256 of their own
  text since 2026-12-31. A damaged date would otherwise let cleaning up remove a checkpoint too early. A file
  from before that is read as it is. Nothing tells whether it changed, and it gets its hash when it is written
  again. An app from before that day calls the new files damaged and changes nothing in them. No release had
  the old form.
- On a disk that does not share room, the first checkpoint takes as much as the project: 3,063 MB for
  the 3,056 MB above. A changed file of 200 MB takes 200 MB again, because we keep no differences.
- A file of 200 MB is copied in one step, so stopping waits for that copy.
- The name decides what is a secret. A password in another file is recorded, in a folder that only you
  can open.
- **Not kept:** the owner, access lists, extended attributes such as tags of the Finder, other streams of
  Windows, and that two names stand for one file. A file that is replaced loses its attributes on macOS and
  Linux. On Windows it keeps its access list and streams, unless it was read-only. Such a file, and one that
  comes back new, gets the access list of the folder of the project. A copy on APFS brings some attributes along by itself.
- A file that is locked in the Finder is recorded, and a restore leaves it and says so.
- A file that did not change is not read again. Its size, its times and its number on the disk tell that. The
  times are not enough on Windows, because Git and archives make many files in one moment, and one that takes the
  name of another then looks the same. FAT and exFAT keep no number on Windows, and a file on a network can come
  without one. There the app reads every file again for each checkpoint.
- On Windows and FAT a program can change a file and give it its old time and size. A checkpoint then has the
  earlier content. A restore compares contents, so it notices this and records the file again.
- Comparing takes reading everything that goes, in the project and in the store, before a restore begins.
- A program that pauses in the middle of a file leaves half of it there, and the checkpoint has that half.
  Many programs empty a small file before they save it. So a file that changed in the last 20 milliseconds
  is read again a little later, and an empty one until half a second has passed. A program that needs longer
  leaves an empty file in the checkpoint, and the next checkpoint reads it again. A disk with FAT keeps the
  time too roughly for this.
- Reading the whole store takes about as long as reading the project. It lets a new checkpoint go first after
  64 MB at most, or after one file that is larger.
- A program with your rights can change the store. The checkpoint protects against mistakes and not
  against such a program.

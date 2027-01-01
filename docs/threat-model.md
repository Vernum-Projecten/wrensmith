<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Threat model

Wrensmith starts programs that can run any code as the signed-in user: Cargo
build scripts, the game, Blender and AI tools. The design limits surprises. It
cannot make untrusted code safe.

## What is protected

- The user's files outside the project
- Credentials of AI vendors, Git hosts and the operating system
- The user's work inside the project
- The release and update channel

## Threats and defences

| Id | Threat | Planned defence |
| --- | --- | --- |
| T-1 | Opening a downloaded project runs its `build.rs` or macros, also through `rust-analyzer`. | Trust prompt before the first build and before `rust-analyzer` starts. An untrusted project opens as files only. Running a program in a project takes a proof of trust, which the compiler checks (ADR 0038). |
| T-2 | A project ships an MCP file or AI instructions that attack the user. | The trust prompt lists these files, also ones in the folder of a tool that we do not know. A new one is reported later. Vendor approval prompts stay on. |
| T-3 | Text in an asset, log or web page steers the AI. | Tool results are marked as data. Risky actions keep the vendor's approval step. |
| T-4 | A web page or other local program calls the control endpoint. | Wrensmith's endpoint is a socket or named pipe that only the user can open. |
| T-5 | Copied code brings a flaw or a licence problem. | Its origin and commit are recorded, it gets tests and review (ADR 0014). |
| T-6 | The AI deletes or breaks work. | Checkpoint before each session. Restoring first records the current state, and leaves alone what no checkpoint has (ADR 0007). |
| T-7 | A `.blend` file runs embedded Python. | Background exports start with automatic scripts disabled. |
| T-8 | Wrensmith leaks a vendor credential. | No code reads vendor credential files or keychain items. Terminal contents are never logged. |
| T-9 | A tampered update is installed. | Signed releases, verified before installation. The key stays out of the repository. What is downloaded stands in a folder that only this user can change, and on Windows an update is refused when a link or another disk leads that folder out of the profile of the user. The app does not notice a folder inside the profile that a person opened to others. Our key signs each package that the app looks for, and the signature names the version ([ADR 0054](adr/0054-releases-and-updates-the-github-way.md)). Each release waits for an approval, and an administrator of the repository can skip that. So who takes over such an account can release. |
| T-10 | A path given to a tool leaves the project. | Paths are resolved, including symbolic links, and checked against the project root. |
| T-11 | Bevy's Remote Protocol lets another program or a web page control the game. | Its web server is left out. It runs over our private channel, and is not in a released game (ADR 0024). |
| T-12 | An add-on from crates.io is harmful, or its name imitates a known one. | The app shows its maker, licence, age and downloads first, and adds nothing by itself. Its code runs in the game and in the engine that is built with the game, and never in the shell (ADR 0023, ADR 0046). |
| T-13 | Another user or program reads the pictures of the game, or gives the app wrong ones. | Pictures use no shared memory ([ADR 0037](adr/0037-pictures-without-shared-memory.md)). They come over the same private socket or pipe as the messages, with a token of their own. |
| T-14 | An AI tool does more than the user wants. | Rights per kind of action, for all tools. Going back to a checkpoint stays with the user. |
| T-15 | Our Git setting for merging scenes runs a program in someone else's project. | It is set only after asking, and starts only our own installed program. |
| T-16 | An adapter file in a downloaded project starts a harmful program. | Adapters come with the app or from the user's own settings folder. One in a project counts only after the trust prompt, which shows its command. A change asks again. |
| T-17 | A text from an agent, an add-on or a project shows a picture from the internet, and so tells a server who reads it. | `TextView` fetches such pictures by itself, so the app gives it a loader that only opens files of the project. |
| T-18 | A project holds a program with the name of a tool, such as `git.exe`, and the app starts that one. | Programs are looked for in the user's `PATH` only, and never in the project or the current folder. On Windows a batch file does not look there either, and the script that installs an update names `msiexec` with its whole path. |
| T-19 | A file name or a text with a sign such as `&` runs a command in a batch file on Windows (CVE-2024-24576). | Arguments are a list. The standard library quotes them for a batch file, and what cannot be quoted is refused. |
| T-20 | A program of the user comes to the app in place of the engine. | The engine shows a random token that counts once. It gets it through its standard input, which no list of processes shows. Without it a connection is closed without a word, and within 3 seconds when it says nothing or talks slowly. The engine waits outside until then. Nobody can come in after the engine. On Windows the name of the pipe stays until the engine is gone, and nothing behind it answers. |
| T-21 | A broken or changed engine sends messages that harm the app. | A message has a limit for its size and depth, and takes memory only as it comes. Paths, sizes, numbers and texts are checked while they are read. What nobody can send ends the connection, and an engine that is too fast has to wait. The engine writes no scene, and has no message that edits, saves or names a file ([ADR 0048](adr/0048-scenes-in-the-app.md)). It opens no scene that somebody works on: the app holds the scenes, and the engine only has a copy. It can say where things are while the person drags them, and ask once for copies when Shift is down. That is one step, which undo takes back. |
| T-22 | A trusted project names another program later, in `.cargo/config.toml`, `rust-toolchain.toml` or `rust-analyzer.toml`, for example after a pull. | The app compares every file that these tools read, with the files that they include, when a project opens and before each build. A change asks again, and a file that cannot be read stops the build. |
| T-23 | A folder above the project holds a `.cargo/config.toml` of someone else, as in `C:\` where every user can write. | The trust prompt shows it with its full path. The user's own Cargo folder is left out. |
| T-24 | The address of a Git server holds a password or a key, and the prompt or a log shows it. | The app shows the server and the path only. Values of settings never reach a log. |
| T-25 | A name in a project turns the direction of the text or holds signs that nobody sees, so that the prompt shows something else. | Names and values of a project are a type of their own, whose text for the screen writes such signs out. |
| T-26 | A folder with the public id of a trusted project takes its place. | The app keeps the number of the folder, the moment when it was made and the UUID of its disk, and asks again. The engine gets this mark with the folder. For each file it opens the folder, compares it, and opens or saves the file from that open folder, so another one that comes in between is never read or written. While a build or a game runs, the app looks every two seconds, and ends both when the folder is another one or away. Until then they can read, write and start what is in the new folder: Cargo and the game are programs of their own and work with names of files. The question says so when one of them ran. What cannot be read for less than a second ends nothing, because a virus scanner does that too: the app and the engine look up to seven times first, and nothing new starts meanwhile. When a disk says too little, such as one with FAT or of a network on macOS and Linux, an answer counts until the app ends or the disk goes away. On Linux the app watches such a folder from before the look to the end of the answer, because only a held folder keeps its number there. The answer ends with the folder too. When another folder comes in while the app reads the project for the question, there is no answer to give. Somebody who swaps two folders and swaps them back within that look can show the files of the other one. A project that somebody copied to another folder with its id always asks. A true copy of a whole disk in the same place cannot be told apart, but it asks when a setting that names programs differs. The same holds for a disk that somebody made with the same UUID and with a folder that has the same number and moment. Linux and macOS read the UUID from the disk, so whoever makes a disk can choose it, and on Windows the shorter number too. ReFS can give one number to two folders. |
| T-27 | A link in a downloaded project leads to a server, and Windows signs the user in there. | On Windows the app reads a link before it follows it, and never follows one to another computer. |
| T-28 | Git starts a program in a trusted project that nobody saw: a new hook, a file that its settings include, or a submodule. | Git needs a proof of its own. Shortly before each command the app compares the settings that start programs, the names of the hooks and the files that the settings include. At a setting that leads out of the repository the question says that programs from there are not shown. It runs no Git when one cannot be read or when another repository lies in the folder, and tells Git which repository was checked. A file that changes between that look and the start is not noticed, and neither is another text in a known hook. |
| T-29 | A repository inside the project that no file names has a `core.fsmonitor`, and `git add` runs it. | A checkpoint starts no Git and leaves such folders out. Only `wrensmith_git` runs Git over the files of a project. None of its commands looks into another repository, also when `.gitmodules` asks for it, and it never uses `git add -A`. A test with such a repository goes through every command ([ADR 0035](adr/0035-git-in-the-app.md)). |
| T-30 | A repository belongs to another user of the computer, who changes its settings so that Git starts a program as you. | The app compares the owner as Git does, before each command, and gives no proof for Git in such a folder. Only your own `safe.directory` allows it, and the app never writes there. |
| T-31 | A checkpoint keeps a password or a key in a second place. | Files that usually hold one are left out by their name, and ignored files as well. The store lies in a folder that only the user can open, and so do the files of a restore until they have their place. A file comes back with the rights that it had. On Windows a new one gets the access list of the project folder. A secret in another file is recorded. |
| T-32 | A link in a project makes a checkpoint read a file elsewhere, or a restore write there. | A link is recorded as a link and never followed. Files are opened without following a link, and a pipe is refused. Our own files have names that nobody can guess. Before each change the app looks whether a folder above it is a link. A program that puts one there in that moment has the rights of the user already. |
| T-33 | A restore that stops in the middle leaves half a project. | Every file is ready and checked before the first one changes, and a note says how to go on or back. |
| T-34 | A project holds a library with the name of one that the engine loads, such as `vulkan-1.dll` or `dxcompiler.dll`. Windows also looks for these in the current folder. | The engine goes to the folder of its own program before it loads any, and takes the compiler for DirectX 12 only by its whole path ([ADR 0040](adr/0040-directx-compiler.md)). |
| T-35 | A small file of a project asks for more than the computer has: a picture that unpacks to gigabytes, a model that counts values without data or holds a part twice, a file that is never done. | The engine measures pictures and models before it unpacks them. Below that, it watches its own memory, and ends with the name of the scene before the computer suffers ([ADR 0039](adr/0039-scene-files.md)). |
| T-36 | A restore deletes the only good copy, because the store is damaged or somebody just wrote to the file. | The store is compared before the first change. A file that goes is moved and compared, and comes back when no checkpoint has it. A folder of ours that is not in its place is looked for in the whole project, and never taken for deleted. A random test holds the rule for any order of changes, new names of folders, damage and crashes (ADR 0007). |
| T-37 | A download with the id of another project gets its checkpoints. | Only the number of the folder on its disk is enough, and only on the same disk, because a copy of a disk has the same numbers and FAT and exFAT promise none. For the id, the place or another disk the app asks the user. Another id is another project. |
| T-38 | Git writes over a file that it ignores, such as `.env`, when a branch, a merge or a rebase brings one with the same name. | Before each of these the app compares the coming files with the disk, and stops with their names. |
| T-39 | The sign-in for a Git server is kept or shown by the app. | Git and SSH ask through a private channel. The answer goes to them only, is taken out of their words, and is written nowhere. Variables that make Git write such things down are taken away. |
| T-40 | An address such as `ext::command` starts a program when somebody gets a project or fetches. | The app takes known kinds of addresses only. It also asks Git for the address after all settings, before each fetch, pull and push. |
| T-41 | The name of a file or a branch begins with `-` or holds a line break, and becomes an option or a second command. | Names go in as a list with zeros between them, with a fixed front, or are refused. No shell is used. |
| T-42 | A scene is broken on purpose: brackets without end, millions of things, a number or a sign that a reader does not expect. | `wrensmith_bsn` has limits for depth, parts, bytes and the values of one part, does not call itself, and has no `unsafe`. Random tests hold that every text gets an answer, and a test that counts work holds that no text is read over and over. A scene also cannot grow over these limits by editing ([ADR 0042](adr/0042-scene-document.md)). |
| T-43 | Recovery data is damaged or changed, and undo then writes something wrong. | It has a checksum and a version, and lies in the data folder that only the user can open. The document is read again, and every step is tried before the scene opens. |
| T-44 | Another program writes a scene while it is open, and one of the two loses work. | A save compares the file just before it replaces it. A changed file is read again as a step that can be undone, or the user hears which edits are in the way. |
| T-45 | An editor or an AI tool writes or commits while the app throws changes away or commits, and its work is gone. | Files move aside in one step before they are compared, and nothing is written over. The log of `HEAD` tells which commit came before ours. A pull cannot bring a folder that the app takes for its own, and nothing comes back through a link. Tests let another program act between any two steps, and kill the app. A short moment is left when a merge or a rebase is left ([ADR 0035](adr/0035-git-in-the-app.md)). |
| T-46 | Text in the terminal, from a file or a page that a tool shows, holds sequences that reach the clipboard, mislead with a title, open an address or answer with a command. | Every sequence goes through a list of what is allowed. The table below says it for each. |
| T-47 | Text from a page runs as soon as it is pasted in the terminal. | A paste with the end of a line shows its text and asks, unless it is certain that the program with the keyboard knows pasted text. The sequence alone does not count, because a file that is shown can hold it (ADR 0043). For a program that knows it, the marks around it are cleaned out of the text, so that it cannot end them. |
| T-48 | A program writes without end, or marks and addresses without number, until the computer has no memory. Or its bytes end the thread of the terminal, or keep it busy without an end. | Limits for the lines, the marks, the addresses, the answers and the bytes that wait. The program waits when they are full. The guard keeps what `alacritty_terminal` trusts, such as both halves of a wide sign, and random bytes test that. Random input still finds cases that end or hold up the thread of one terminal. They have to be gone before the app shows a terminal ([issue 220](https://github.com/Vernum-Projecten/wrensmith/issues/220)). |
| T-49 | The view that is built with the game runs code of the project and of its add-ons, also while nobody plays. | It is built and started only with a proof of trust, the same as a build. Without one there is our own engine, which holds no foreign code ([ADR 0046](adr/0046-engine-with-the-game.md)). |
| T-50 | Code of a game sits in the process that draws the view, and could send the app any message in the name of the engine. | The app believes an engine nothing that reaches a file. The scene, its undo list and saving stay in the app. Messages are checked as in T-21. |
| T-51 | Somebody publishes a harmful version of our library `wrensmith_game`, or one with a similar name, and it runs in the games of others. | The app writes the exact name, and never takes a newer version by itself. `Cargo.lock` holds the sum of each version. `wrensmith_game` is behind a feature that is never a default one, so it is not in a finished game, and a search before each download of a game proves it. The loader of scenes is in finished games, and the same rules for its versions hold ([ADR 0046](adr/0046-engine-with-the-game.md)). Who may publish is decided before the first release. |
| T-52 | Somebody steals the certificate of Apple and signs a harmful program in our name. | It stands in a protected environment, which a person approves, and only `main` and the tags of releases can use it. No step fetches anything while it is there. Withdrawing it stops the harmful program, and also every installed copy of Wrensmith on macOS, so people then need a new download. |
| T-53 | Somebody steals the key that signs packages. | It cannot be withdrawn from apps that are installed. An update still has to stand in our releases at GitHub, or somebody has to change the answer of GitHub on its way. On macOS the app inside also needs a certificate of our team, whatever is installed. A new version trusts another key, and we tell people to download it by hand when the old key was used. |
| T-54 | Somebody changes what GitHub answers about our releases, such as in a network that they control. | The app asks with HTTPS, and our key has to sign each package. So they can hide a new version, show a false text, or offer another version of ours that is newer than the one that runs. The app shows the text without pictures from the internet. We accept the rest ([ADR 0054](adr/0054-releases-and-updates-the-github-way.md#what-we-lose)). |
| T-55 | Somebody who can write in the repository changes the text of a release after it is published. Every app shows it, and nobody approves that. | GitHub keeps the files and the tag of a release as they are, and each package has our signature. The app shows the text without pictures from the internet. So a false text is what is left, and the list of who can write is short. |
| T-56 | The key that signs a game for a store reaches Wrensmith, a log, a checkpoint, Git or an AI tool. | Planned: no window has a field for a key or a password, and the app makes packages without a signature. The person signs in the terminal, in Xcode or in their own GitHub. New projects leave such files out of Git, and the app warns about one by its name and never opens it (ADR 0052). |
| T-57 | Somebody steals the secret for signing at Certum and signs a harmful program in the owner's name. | It stands in the protected environment of releases with the one of Apple (T-52). Only one job gets it, which starts nothing that was built. It goes to the tool as a variable, and the tool comes by its hash. The sign-in that the tool keeps on the disk goes away as soon as it has signed. Then Certum has to withdraw the certificate. Whether a new QR code ends the old secret, its pages do not say. |
| T-58 | A question opens under the mouse, or while somebody types, and a click or a key that was meant for something else agrees to it. | No question takes a click, Enter or Space in its first half second, and a click beside it does not close it in that time, and the ones about trust take no click for one second. It counts from the moment when a person could see it, so a window that was behind another one starts at the front each time, and the first press in a window that is not in front is for the window. When the buttons of an open question change by themselves, as when an update is ready, it starts again. One place holds it for every dialog (`window/questions.rs`), and a message with buttons does the same. The focus never starts at a button that agrees to something dangerous. |

### What a program in the terminal may do

[ADR 0043](adr/0043-terminal.md) has the reasons, and the [research](research.md#the-terminal) has the
pages of the other terminals. The tests are in
`crates/wrensmith_terminal/src/screen/tests/safety.rs`.

| Sequence | What Wrensmith does | What others do |
| --- | --- | --- |
| Write to the clipboard (OSC 52) | Nothing | Most allow it. xterm does not |
| Read the clipboard (OSC 52) | Nothing | kitty, Ghostty and iTerm2 ask. xterm, Alacritty and WezTerm refuse |
| Change the title (OSC 0, 1, 2), keep and bring it back (CSI 22 t, 23 t) | Nothing. The app gives the name | Most show it |
| Tell the title back (CSI 21 t) | No answer | xterm and Ghostty have it off, because the answer is typed as if by you |
| An address behind words (OSC 8) | Shown as a link when it is `http`, `https` or `mailto` with at most 2083 bytes. It opens after a question with the whole address and the host | Most open it with one click and a key. kitty can ask |
| Ask for a color (OSC 4, 10, 11, 12) | The color as numbers | The same |
| Change a color (OSC 4, 10, 11, 12) | Only inside this terminal. Text keeps its contrast | Without the contrast |
| Ask where the cursor is, what the terminal is and how large it is | Numbers in a fixed form | The same |
| Move, resize or hide the window (CSI t) | Nothing | xterm has it off |
| Pictures, files and messages (OSC 9, 777, 1337, Sixel, Kitty) | Nothing | Some show them |
| Bell | The panel tells the app. No sound | A sound or a sign |
| Paste marks (mode 2004) | The marks are sent as the program asks. They only spare the question when it is certain who asked | The sequence alone spares it |
| Mouse, focus and the keyboard of kitty | Used as the program asks | The same |
| Hidden text (SGR 8) | Spaces take its place, so it is never copied, found or read aloud | Hidden and still copied |
| Repeat a sign (CSI b) | At most 64 screens at once | Up to 65,535 signs for each six bytes |

A program can still draw anything inside its own terminal, also a false question of a shell. It cannot
draw outside it.

## Accepted risk

On Windows, `alacritty_terminal` loads a `conpty.dll` from the folder of the app or from your `PATH`.
Who can write there can change the programs that you start anyway. One in the current folder, which
can be a downloaded project, keeps the terminal from starting.

A program that runs as the user can read the memory of the app and of the engine. The token
keeps out a mistake or a program that only tries addresses, and not that one.

Code that comes into a trusted project with a pull runs without a new question. A build script can do
nothing that the game cannot do, and asking after each change would teach people to agree without
reading.

In a trusted project the parts of a game and its add-ons also run while you edit. They can do nothing that the
game and its build scripts cannot do already. They start without a press on "Play", and the trust prompt says so.

An AI tool the user approves has the rights that tool asks for. Wrensmith does
not sandbox it. Vendor sandboxes, where they exist, remain under the user's
control.

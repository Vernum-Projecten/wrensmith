<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0047: How downloads are made, and how an update takes their place

Status: accepted, 2026-12-31. The owner answered the points that were open. Replaces
[ADR 0030](0030-updates.md). Since 1 January 2027
[ADR 0054](0054-releases-and-updates-the-github-way.md) replaces points 6, 10, 12, 17 to 22 and 28 to 32, and all that stands
here about a signed file about versions.

## Context

The first version that people download has to update itself (issues 223 and 50). The app and the
engine are two programs of the same version, so an update replaces all files or none.

We tried a small app with an engine beside it: on macOS 27.2 and 26,
Ubuntu 22.04 and 26.04, and Windows Server 2025 as a user who is no administrator. The packages of the
real app were tried on Ubuntu 24.04 and 26.04.

## Decision

### Packages

1. **The tools of each system make its package**, from files in `packaging/`.

   | System | Package | Made with |
   | --- | --- | --- |
   | macOS, Apple Silicon | `.dmg` | `codesign`, `notarytool`, `stapler`, and `dmgbuild` 2.0.0 for the window |
   | Windows, x86-64 | `.msi` for one user, in `%LOCALAPPDATA%\Programs\Wrensmith` | WiX Toolset 7.0.1 and its windows, both by their hash |
   | Linux, x86-64 | AppImage | `appimagetool` 1.9.1 and its runtime 20251108, both by their hash |
   | Linux, x86-64 | `.deb` | `dpkg-shlibdeps` and `dpkg-deb` |

2. **The same file installs and updates on Windows and Linux.** On macOS people open the `.dmg`, and an
   installed app takes a `.tar.gz` with the same signed app. `package.sh` unpacks it again and compares
   every file, link and right, and the ticket of the notary. We tried the `.dmg` first. A helper of
   macOS holds the open image. When our app ends its programs, that helper ends too, and the image was gone in
   the middle of a copy. An app that is killed leaves its image open, and
   [many of those stop `hdiutil` for every program](https://github.com/AprilNEA/gpui-updater/pull/16).
   macOS 27.2 also calls the tool deprecated. Our own code unpacks an archive, hears of a full disk and
   leaves nothing open.
3. **Each package holds** the app, the engine beside it, the icons, and the licences of all crates and
   fonts. `scripts/licences.sh` makes that list once, for the website and every package. On Windows the programs hold the C library of Microsoft (`crt-static`), a check refuses a program
   that needs a DLL of anybody else, and our own build of the compiler for DirectX 12 lies beside the
   engine (ADR 0040). The AppImage brings the three libraries for the keyboard that not every desktop
   has, and the `.deb` names what it needs.
4. **The oldest Linux is Ubuntu 24.04, or another one with glibc 2.39 or newer**, as the owner decided on
   30 December 2026. We build there, because a program asks for the C library of the computer that built
   it, and then it also runs on newer ones. It lets in Debian 13, Linux Mint 22, Fedora 43 and 44, and
   openSUSE Leap 16. It keeps out Ubuntu 22.04, Linux Mint 21, Debian 12 and openSUSE Leap 15.6. On these,
   `apt` names the version that the `.deb` misses, and the AppImage says it in words. Every run tries both
   packages on Ubuntu 24.04 and 26.04, and that both refuse Debian 12.
5. **The windows follow the design** in `docs/design`. The one of macOS is written without Finder, so
   it works in CI. Its names are readable in light and in dark. Windows shows one page and asks for no
   administrator. A person ticks there that they agree to the terms for the parts of Microsoft, and an update asks that again only when
   the text changed ([ADR 0040](0040-directx-compiler.md#the-c-libraries-of-microsoft)). The `.deb` has AppStream data that `appstreamcli validate` accepts.
6. **A package is installed and started before the version file names it.** On Linux nothing else
   looks inside a file with our signature.

### Signing on macOS

7. **`packaging/macos/package.sh` signs with a certificate that the environment names.** No file of
   the repository holds a name, a team or a key. Without one it still works, and the name of the file
   says `not-signed` or `not-notarized`. The version comes from `Cargo.toml`, a program for another
   processor is refused, and the seal is checked once more in the finished image and in a copy from it.
8. **Wrensmith has a Developer ID certificate of its own.** Withdrawing one stops every app that it signed,
   so no other app shares it. [Apple allows five](https://developer.apple.com/help/account/certificates/create-developer-id-certificates/),
   and only the Account Holder can make one. Ours exists since 31 December 2026, comes from the G2 Sub-CA and
   counts until 29 January 2028. The older one of the owner's other apps is not used. `package.sh` stops when
   a certificate has ended, and warns in the last 30 days. [Apple says](https://developer.apple.com/support/developer-id/) that people can
   install and start an app after that, when the certificate was valid at the moment of signing. A
   timestamp of Apple proves that moment. A new version needs a new certificate. The same page says what
   is different after a certificate was withdrawn: then an installed app does not start any more.
9. **CI signs, with secrets in the protected environment `release`** (ADR 0008). Each release waits for an
   approval of the owner. An administrator of the repository can skip that, as with the checks of a pull
   request, and the owner keeps it that way. Notarizing goes with a key of App Store Connect and never with a password. It is a
   Team Key, because [Apple says](https://developer.apple.com/documentation/appstoreconnectapi/creating-api-keys-for-app-store-connect-api)
   that an individual one does not work with `notarytool`. The script asks
   for the role Developer. Apple's pages name no smallest role. `notarytool` accepted our key on 31 December 2026. The job that builds
   runs code of others and sees no secret. A job before it stops the run when nobody has to approve, or
   when more than `main` and the tags `v*` can use the environment, because GitHub makes a missing
   environment by itself, without protection.

### Updates

10. **The files stand on GitHub Releases.** A small file on `wrensmith.eu` names the newest version,
    the address, size, hash and signature of each file, and has the text of the releases.
11. **Our own code checks and downloads**, in `wrensmith_update`, a crate without an interface. See
    [the next part](#our-own-code-in-place-of-gpui-updater-core).
12. **There are two keys.** One signs packages and stands in the environment `release`.
    The other signs the version file and stands in the environment `versions`, where nobody approves and only
    `main` can ask. Who may merge into `main` can therefore reach that key. The app trusts the file for 30 days,
    and the workflow of the website signs it again every week and after each release. The 30 days are our choice,
    and the owner can change them. A job with that key builds nothing and runs no code of others beside the one
    tool that signs, which comes by its hash. Who steals
    the second cannot make a package. They can offer any version that the first key ever signed, also a
    bad one that we withdrew, with any text and any end date. So the app accepts no end date that lies
    further away than the time that we allow, which is one setting. Both public keys stand in `wrensmith_update`.
13. **The new version waits beside the old one until the app quits.** Then the app ends its programs,
    puts the new version in place and ends. So a running app never starts a program through the file of
    another version.
14. **The last step on macOS and Linux is ours.** The new version is laid beside the old one and written
    to the disk. Then both change places with `wrensmith_project::swap`, the function that also saves
    files of a project. It asks the disk first whether it can do that in one step, because macOS before
    27.2 says "done" on a FAT disk and loses the old file (issue 249). APFS can do it, and there is a whole
    app at every moment. HFS+, exFAT and FAT cannot. There the old app moves into our folder beside its
    place first, and for a moment no app stands there. When the computer stops in that moment, the old app
    is whole in the hidden folder. A copy of Wrensmith that starts for that place brings it back. Without
    one the person installs again, and the settings and projects are untouched. Right before the change we look whether
    the app on the disk is still the one that started. When a person or another program put one there meanwhile, that
    one stays, because it can be a newer one, and the version that was ready goes away. On macOS we first check the unpacked app with `codesign`: its seal, that Apple gave the
    certificate to our team, and that Apple's notary looked at it. Our team stands in `wrensmith_update`. The version has to fit too. On
    Windows `msiexec` works after the app has ended, started by a script of ours. That names `msiexec` with its whole
    path and works in the folder of Windows, so nothing in the folder of a project can take its place (T-18). It
    starts the app after every end of `msiexec`, also after a 1603, and it holds no part of a path that a person
    chose, because `cmd` reads a script in the code page of the computer. `wrensmith_process` lets it wait for the
    end of the app without a window
    ([`CREATE_NO_WINDOW`](https://learn.microsoft.com/en-us/windows/win32/procthread/process-creation-flags)). GPUI
    0.3.0 starts a program for a restart with `Start-Process`, and a script then shows a black window.
15. **The app that people have stays working when an update fails.** A test on each system holds that for
    a full disk, a cut download, a killed app and a package that is damaged. A new version that
    does not start on a computer has two answers:
    - **Before:** the new version starts once beside the old one. The old app calls it with `--self-check`. It
      starts its engine with `--version`, says its own version and ends, without a window or a project. When it
      fails, takes more than two minutes or names another version, it never takes the place. On Windows `msiexec /a`
      unpacks the `.msi` for that without installing it. This finds a missing library and a file that a scanner
      took away. It does not try the graphics card. The files that it writes for the moment lie in a folder that
      the old app names and removes. An AppImage mounts itself in the usual temporary folder, because AppArmor on
      Ubuntu 26.04 refuses that beside an app in `/opt`.
    - **After:** the app counts its starts, and a window sets the count back. It counts as soon as it has the place of
      the only app, so three clicks on a slow app are one start. The third start after two without a window shows a message of the system. It names the newest version when that can start on
      this system, and offers the page of that release, or of the present one. The help keeps nobody out: when
      nobody can be asked, such as on a Linux desktop without `zenity` and `kdialog`, the page opens and the app
      starts. The app gives nobody an older version by itself, because on Windows that means removing the new one
      first. The word `--self-check` and its answer never change, because every older version uses them.
16. **The file manager can hand a folder to the app** (DSK-14). The app takes it since issue 239. On
    macOS and Ubuntu the installed package got a folder while it was closed and while it ran. Windows
    follows with the `.msi`. Wrensmith stands in the list, and the app
    never becomes the first choice for folders. macOS gets `CFBundleDocumentTypes` with `public.folder` and the rank Alternate.
    Windows gets "Open with Wrensmith" under `Software\Classes\Directory\shell` of the user. Linux
    gets `Exec=wrensmith %f` and no `inode/directory`: with that line, our app
    became the first choice for every folder on Ubuntu 26.04. Visual Studio Code leaves it out too. A type of our own for `wrensmith.toml` gives a
    file to click on, and is made with issue 223.
17. **Everybody can prove where a file comes from.** Each package has an
    [attestation](https://docs.github.com/en/actions/concepts/security/artifact-attestations) of GitHub, which names
    the commit and the workflow. The build and the proof stand in
    [a workflow that others only call](https://docs.github.com/en/actions/how-tos/secure-your-work/use-artifact-attestations/increase-security-rating),
    which GitHub names as the way to level 3 of SLSA 1.0. The job that proves runs nothing that was built. A release is
    [immutable](https://docs.github.com/en/code-security/concepts/supply-chain-security/immutable-releases):
    its files and its tag cannot change after it is published. That is on since 31 December 2026.
18. The rules of ADR 0030 about older versions, lines of releases and asking the user stay. Which copy replaces
    itself stands in point 25.

### The file about the newest version

19. **Each line of releases has one, such as `https://wrensmith.eu/updates/0.x.json`**, with the signature
    behind `.minisig`. `packaging/versions.sh` makes it from the releases that are published, after it checked the
    hash and the signature of every package. A release that lacks a package or a signature is told to
    nobody. What a version needs from the system stands in `packaging/oldest.json` at its own tag.
20. **The workflow of the website makes it**, because a deployment to GitHub Pages takes the place of the whole
    site. The job with the key makes the file itself and takes nothing from another job, because the tools that
    build the site come from others. When a line has no new file, the one that the website has now comes along
    unchanged. When the website does not give it, the copy of an earlier run takes its place, and an
    issue tells it. When the site cannot be built, the last good one goes out with
    the new file. A release that is wrong holds back its own line alone.
21. **A release starts that workflow on `main`.** The event of a release runs on its tag, and the key only goes to
    `main`. GitHub sends no event for a release that a workflow publishes, so that workflow has to start it
    itself, and a check insists on that. A release that was removed is no longer offered either.
22. **Somebody hears it when the signing fails.** The workflow opens an issue at once, with three weeks left. The
    checks at night look at the website itself, and fail when a file counts for less than 14 days. GitHub
    [stops both](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#schedule)
    in a public repository without activity for 60 days, so then nobody hears it. Its pages name no way to
    prevent that. The apps work on and hear of no new version. A person has to turn both on again, as
    [the page about releasing](../releasing.md) says, and a new release does it too.

### Our own code in place of `gpui-updater-core`

Until 31 December 2026 the library `gpui-updater-core` downloaded a package, checked it, and said who installed the
app. The owner decided that we do that ourselves ([issue 287](https://github.com/Vernum-Projecten/wrensmith/issues/287)).
The updater decides which program runs on the computer of a person, so we want to know every line of it. The library
has about 14,600 lines, began in May 2026, and one person wrote most of it. We used a small part, and copied nothing.
Three crates that each do one thing are left of it: `minisign-verify` for signatures, `sha2` for hashes and `ureq`
for the web.

23. **A package has to be what the signed file about versions says.** That file names its address, size, hash and
    signature, and a package without one of them is refused. The signature has to come from the key for packages and
    to name the version on offer. The app reads each byte again after the download, before anything opens the file.
    **It also reads what it uses later:** the copy beside the app on Linux, and the `.msi` once more right before the
    app ends on Windows, because it can have waited for days. There nobody can write to it or remove it from that
    check until the app has ended, and `msiexec` starts right after that. On macOS the seal of the unpacked app counts.
    **The app works only in a folder of its own.** The download stands in one that only this user can open, whatever the
    umask is. The app opens that folder without following a link, and then writes, renames and removes everything in
    the folder that is open, also when somebody puts something else in its place meanwhile. When a link, a file or
    another disk stands there, it touches nothing, and a download says what is in the way. A person can keep the cache
    itself elsewhere behind a link. From a folder that others could change, everything with a name of ours goes first.

    **It removes only what has a whole name of ours.** Each name begins with `eu-wrensmith-update-`, so no person gives
    the same one to a file of their own, and the disk decides whether other letters are the same name. The folder itself
    always stays. Beside the app, a folder of ours has to belong to this user, and may only hold what an update makes.
    A disk with FAT keeps no rights, so there nobody can ask for more.

    **Some things go by the path,** because the systems or the tools have nothing else:

    - Beside the app on macOS and Linux: the new folder is made by its path, and opened right after that. The app takes
      it only when it is empty and belongs to this user. The unpacking, the copy of the AppImage, the start to try it
      and the change of places go by the path too. The last step removes the folder by its path, and only when it is
      empty. Whoever can change the folder of the app can change the app too, so the app promises nothing against
      them. But nothing of a person is removed there.
    - On Windows `msiexec` and `cmd` only take a path, and Windows removes a file by its path. Nobody can move the
      folder while the app has it open. After the app has ended, the profile of the user protects it. A link can lead
      the cache out of the profile, such as to a disk where other users can write. A disk without a letter can also be
      connected in the profile, and its path does not show that, so the app compares the numbers of the two disks. In
      both cases it refuses to update, and says why. It looks at the place, and not at the rights, because only unsafe
      code could read those.

    Some disks keep no owner and give everything to the administrator. The app asks such a disk with a file of its own,
    and then takes the folder for its own.

    A program of the same user can still change files between a check and their use. It could as well change the
    installed app itself, which belongs to that user, so we do not promise anything against it.
24. **A download goes on only in the same file.** When the connection breaks, the app asks for the rest with
    [`If-Range`](https://www.rfc-editor.org/rfc/rfc9110.html#name-if-range) and the `ETag` of the first answer. When
    the server names another file or no such tag, it begins again. It gives up after four tries in a row that
    come no further, and when a server says nothing for 20 seconds that is one try. Half a file has another name, and goes
    away. All addresses are HTTPS, also after a redirect. A proxy has to stand in the environment, such as in
    `HTTPS_PROXY`. The proxy in the settings of Windows or macOS is not read.
25. **The app replaces itself only where it knows that it came in a form of ours.** So no list of package managers has
    to be complete:

    | System | The app replaces itself when |
    | --- | --- |
    | macOS | it runs inside an app that our team signed, in a folder that this user can change |
    | Windows | it runs from the folder that our `.msi` wrote in the registry of this user |
    | Linux | it runs inside an AppImage, in a folder that this user can change |

    Somebody with our `.deb` gets the address of the new one. The app knows that by a file in the package, and asks
    `dpkg-query` whether it was really installed that way. Every other copy only hears that there is a new version.
    An app that still runs from its `.dmg` says that it has to move to Applications first.
26. **A version that was ready stays ready.** When the app ends without putting it in place, such as when the
    system ends the session, the next start checks the kept package and tries it again, without the internet.
    It goes away when it is not right any more, when the file about versions has ended, and when the app is as new
    already, such as after a person installed the package by hand.

    **The app still asks for a newer one,** once a day and also after each start with such a version. When the
    server names another version, or the same one with another package, the ready one is removed and never
    installed, and the other one is on offer. So a version that we took back goes away as soon as the app hears it.
    Without an answer, such as offline, the ready one takes its place when the app ends. It was right when it came,
    and the signed file about versions counts for 30 days at most.

    A newer version that does not run here, because the system is too old or it has no download for this computer,
    does not take the place of the ready one. The person hears of both, and why the newer one cannot come. But when
    its text no longer names the ready one, that was taken back, and goes. A signed file counts as an answer for
    this, also when it has no package for this computer. "Later" keeps a ready version, which is quiet for a day and
    still comes when the app ends. "Skip" removes it at once. A version that was taken back can so still be
    installed by who is offline, or turned the daily question off.
27. **What managers do with our own forms**, read on 31 December 2026:
    - **winget** and **Chocolatey** run our `.msi` as it is
      ([winget](https://learn.microsoft.com/en-us/windows/package-manager/package/manifest),
      [Chocolatey](https://docs.chocolatey.org/en-us/create/functions/install-chocolateyinstallpackage/)). So the app
      updates itself there. Chocolatey goes on naming the version that it installed.
    - **Homebrew** puts our `.app` in its place. A cask can say
      [`auto_updates true`](https://docs.brew.sh/Cask-Cookbook) for an app that updates itself. `brew upgrade` then
      looks at the version of the app, and leaves one alone that is as new.
      [Releasing](../releasing.md#when-somebody-makes-a-cask-for-homebrew) has the line.
    - **[AppImageLauncher](https://github.com/TheAssassin/AppImageLauncher)** and
      **[Gear Lever](https://github.com/mijorus/gearlever)** move an AppImage to a folder of the person and give it a
      menu entry. It stays the same file, so the app updates itself. The name of the file and the version in the
      menu entry stay the old ones. We read this in their code and did not try it.
    - A company can put our app on many computers and want to update it itself. Nobody asked for that yet.

### From a tag to a release

28. **A person or an agent makes the signed tag with `packaging/release.sh tag`, and a workflow does the rest**
    ([issue 296](https://github.com/Vernum-Projecten/wrensmith/issues/296)). The rules of the repository let nobody
    move or remove a tag, so everything is looked at before it exists: the commit, its checks, the version, the text and
    the number. The workflow looks again before it builds.
29. **Two approvals.** One comes before Apple's certificate, and is about the commit. The other comes when all files are
    there, and is about their hashes. The key for updates gets those files and starts nothing from them.
30. **The release is a draft until everything was tried.** The files are fetched from it and compared, and on each system
    an older app updates itself from them. Then it is published in one step. After that a job downloads it without any
    rights, and checks it with the commands of [Releasing](../releasing.md). Only then do the apps hear of it.
31. **A newer workflow can make the release of an older tag**, because a tag with a fault in a script cannot move. The app
    comes from the tag, and the scripts from `main`.
32. **A test release goes the same way** with a version 0.0.N, which is below every real one. It has no tag, and its draft
    is removed.

## What the test showed

| Step | macOS | Windows | Linux |
| --- | --- | --- | --- |
| Install, start, update at quit, keep settings, remove | Yes | Yes, without an administrator | Yes |
| Refuse a file of a stranger, without a signature, changed, expired, or of another app or line | Yes | Yes | Yes |
| Refuse an old package under a new number, and offer no older version | Yes | Yes | Yes |
| Work after a cut download, and after the app was killed | Yes | Yes | Yes |
| Work after a full disk | Only with our own last step | Yes | Yes |
| Work after a damaged package that we signed | Yes | When it is no package any more, see below | No, so point 6 |

The spike used the last step of `gpui-updater-core` on Windows and Linux, and on macOS for all rows but the full
disk. Our own step now does it on macOS and Linux. The tests of `wrensmith_update` go through it for an
update at quit, a full disk, a cut download, a damaged package and a kill at each step. On Windows
`packaging/windows/try.ps1` lets the updater install real packages, as a user "Jürgen Try" who is no administrator
and in a folder with a false `msiexec.exe`: one that fails, one that works, and one when the app only ends. Windows
shows a bar without a button then, so a person cannot stop it.

- **On macOS 27.2 `ditto` says that the disk is full and ends with 0.** `gpui-updater-core` 0.5.3
  believes the 0, reports success and leaves an app without some of its files. It also moves the old
  app away before the new one comes. Nothing brings it back when the computer stops in that moment. The
  newest version of 30 December 2026 still did. We told its author with
  [an issue](https://github.com/AprilNEA/gpui-updater/issues/19) and
  [a repair](https://github.com/AprilNEA/gpui-updater/pull/20).
- **On Windows the order inside the package decides what a failure leaves.** With
  `afterInstallInitialize` a normal user kept a working app, and Windows forgot that it was installed,
  so nobody could remove it. With `afterInstallFinalize` the old version goes last, and the app works
  and can be removed after a failure and after a full disk. We use that one. When a step fails after
  Windows wrote down what is installed, a normal user cannot undo that. The app works, that one version can
  no longer be installed, and an old entry stays in the list of apps. The next version is then installed and
  works, but `msiexec` ends with 1603, as if it had failed, because it cannot remove that entry. So a 1603 alone
  does not say that the old version is still there. Nothing of ours runs that late.
- **Both programs have their version inside.** Windows Installer would otherwise go by the dates of the installed files,
  and could keep an old engine beside a new app. [Releasing](../releasing.md#the-number-of-a-version) says how a version
  is counted.
- **Windows does not see a few wrong bytes inside an `.msi`.** We changed 4 KB in the middle of one, and Windows
  installed it with a damaged program and without a word. Half a package it refuses. An update is safe, because the app
  checks our signature first. Who downloads by hand has only the checksum until the package is signed
  (issue 31).

## The Windows installer: `.msi` or Inno Setup

GPUI Kit names Inno Setup, and [ADR 0030](0030-updates.md) said `.msi`. Both install for one user. We ran
both on Windows Server 2025, Inno Setup the way
[its documentation](https://jrsoftware.org/ishelp/topic_setupcmdline.htm) says.

| | `.msi` with WiX | Inno Setup 6.7.1 |
| --- | --- | --- |
| The old engine still runs | Both programs are the new ones | Both are the new ones. Setup closes the engine by itself |
| Killed between the two programs | The next installer brings the old version back | **The app is new and the engine is old**, until somebody runs the installer again |
| A file cannot be written | Both programs are the old ones | **The app is new and the engine is old.** Setup says "Rolling back changes", and that does not bring back a file that it replaced |
| The updater can run it | Yes | Yes, when we start it ourselves |
| One page as in the design | Needs a dialog of our own in WiX | Easier |
| Price | WiX 7 is maintained and asks some companies for a fee. 3.14.1 is free and [archived](https://github.com/wixtoolset/wix3) since February 2025 | Free, asks companies to buy a licence |

We choose `.msi`, because Windows then brings the old version back after a failure in the middle. That is
the only strong reason.

**It is made with WiX 7.** The owner accepted
[its terms](https://github.com/wixtoolset/wix/blob/main/OSMFEULA.txt) for Wrensmith on 31 December 2026.
The [fee](https://docs.firegiant.com/wix/osmf/) is only for who uses WiX in work that earns money and has
10,000 US dollars or more of revenue in a year. Wrensmith is free and earns nothing. **Look at this again
when Wrensmith earns money.** `package.ps1` accepts the terms with `-acceptEula wix7`, the way that its
documentation gives. `try.ps1` runs what we tried with 3.14.1 again, with a new user for each case.

## The rules of GPUI Kit, one by one

From [packaging](https://gpui-kit.com/docs/packaging):

| Rule | Here |
| --- | --- |
| Build with `--release --locked` on each system | Yes |
| List all that the program opens while it runs, and ship it | Yes, in `docs/research.md` |
| One stable identity, and `cx.set_app_identity` | Yes, `eu.wrensmith.Wrensmith` in the app, the `.plist`, the shortcut and the desktop file |
| Files of the user stay outside the app | Yes (ADR 0032) |
| A bundle with `MacOS`, `Resources`, `Info.plist` and an `.icns`, both version fields for each release | Yes |
| Sign from the inside out, with hardened runtime and a timestamp, and never sign with `--deep` | Yes. First the engine, then the app |
| Check the signed app before the `.dmg` is made | Yes, `codesign --verify --deep --strict` |
| Sign the `.dmg`, notarize it, look for "Accepted", staple and validate | Yes. The app inside gets its own ticket too, because the update holds only the app |
| Start the downloaded `.dmg` on a clean Mac | After the sign-in at Apple exists (issue 7) |
| MSVC, and test the installed files and not `target` | Yes |
| Inno Setup | No, see above |
| A stable `AppId` | Yes, the `UpgradeCode` of the `.msi`, which never changes |
| Sign the program first, then the installer | When there is a certificate (issue 31) |
| A `.tar.gz` with an install script | No. The AppImage is one file and needs no script |
| `.deb`: files in `/usr/lib`, a desktop file, an icon, `Depends` from `dpkg-shlibdeps`, `--root-owner-group` | Yes |
| Test on the oldest system that we support | Yes |
| Publish checksums, and compare a fresh download with them | Yes, a job does it after each release |
| Install N, then N+1, then remove, and look at what stays | Yes |

From [auto update](https://gpui-kit.com/docs/auto-update):

| Rule | Here |
| --- | --- |
| macOS: replace and check the whole `.app` | Yes, with our own last step |
| Windows: the installer owns the files | Yes, `msiexec` |
| `.deb`: the package manager owns it | Yes. The app says that there is a new version, and gives the address of the `.deb` |
| Never change the owner of an installation | Yes |
| A contract with identity, line, system, processor, size, hash and signature | Yes, all in the signed version file |
| Compare versions by a defined scheme | Yes, `semver` |
| No secret for the download inside the app | Yes |
| Check the hash and a trusted signature before the installation | Yes |
| Prepare beside the app, check everything, then replace | Yes |
| Promise a way back only when it exists | Yes. We promise that the old version stays after a failure, and no button to go back |
| `self_update` for a single program | No, we have two programs |
| "Check for updates" by hand, no two checks at once, keep the time of the last one | Yes, with issue 225 |
| Work in the background, with a state for each phase, and a way to stop | Yes, the crate gives these states to issue 225 |
| Restart only after a yes, and call it done when the new version runs | Yes |

The table of tests at the end of that page:

| Test | Here |
| --- | --- |
| Up to date, offline, slow, bad data | Yes, in the tests of the crate |
| Wrong system, missing file, cut file, bad hash, bad signature | Yes, in the tests of the crate |
| A new version while work is unsaved | With issue 225 |
| Two checks at once, or a release in between | Two checks are one, in the tests of the crate. The hash belongs to the version that was chosen |
| A folder that cannot be written, a locked file, a bad seal, a package manager | Yes. The locked file was tried on Windows in the spike, the others in the tests of the crate. A real `.msi`, AppImage and `.deb` each say who looks after them |
| A cut installation, a failed start, a way back | A cut installation was tried. A new version starts once before it takes its place, and there is no way back by itself |

## Alternatives

| Choice | Why not |
| --- | --- |
| `cargo-packager` 0.11.8 | Its `.msi` needs an administrator. Its AppImage fetches the newest tool without a hash, and failed because that tool had changed. Last release in November 2025 |
| `cargo-packager-updater` 0.2.3 | Leaves the version file unsigned. Last release in July 2025 |
| Velopack 1.2 | Checks a hash and no key of ours. Makes no `.deb` |
| cargo-dist 0.34 | Makes no `.dmg`, AppImage or `.deb`. Its updater runs a downloaded script |
| Sparkle | Very good, and for macOS only |

## Consequences

- Losing the key of the packages means that installed apps accept no more updates. It needs a safe
  copy. The app can trust two keys, so a key can be changed while the old one exists.
- **When Apple withdraws the certificate, no installed copy starts any more on macOS**, and the updater
  inside does not run either. People then need a new download. So a certificate is only withdrawn when
  somebody else has it, and a stolen one is a serious loss.
- When the version file is not signed again in time, each check fails until it is. The app works on.
- An update on macOS has to come from our team at Apple. A move from the owner's account to one of
  the company (ADR 0008) needs a version in between that accepts both.
- **The app has no words for a driver that opens a black window**, because we know none on a system that we
  support. The one that we know is the software driver of Mesa before 24.0. It draws nothing in a window that can be
  transparent, and GPUI asks for one on X11. [GPUI has a repair that waits](https://github.com/zed-industries/gpui/pull/848).
  Each system with glibc 2.39 or newer that we looked up has Mesa 24.0 or newer, and both packages refuse an
  older glibc in words. The numbers are in `docs/research.md`. Without any driver the app says so. A black window with
  another cause stays without words, and gets an issue when somebody sees one.
- macOS 15 is the oldest one, because
  [GPUI Kit](https://gpui-kit.com/docs/installation/) needs it. `Info.plist` says so.
- `deny.toml` gets the licence `CDLA-Permissive-2.0`, for the list of root certificates.
- Windows warns about our installer until it is signed (issue 31), and macOS refuses an app that is not
  notarized.

## Decided by the owner, and what is open

On 31 December 2026 the owner chose WiX 7, a certificate for Wrensmith alone, and the two environments at
GitHub. The safe copies of the two keys stand in the owner's password manager. `packaging/owner-keys.sh`
made the keys and put them at GitHub, and [Releasing](../releasing.md) says how to renew them.

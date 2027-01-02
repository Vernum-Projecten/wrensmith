<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Install Wrensmith

Every file is on the page of the
[newest version](https://github.com/Vernum-Projecten/wrensmith/releases/latest). Take them only from there. After
that the app finds new versions itself, and installs one when you say so.

| Your computer | The file | You need |
| --- | --- | --- |
| Mac with Apple Silicon | `Wrensmith-...-macos-arm64.dmg` | macOS 15 or newer |
| Windows | `Wrensmith-...-windows-x86_64.msi` | Windows 11, with a processor of Intel or AMD |
| Ubuntu or Debian | `wrensmith_..._amd64.deb` | Ubuntu 24.04 or Debian 13, or newer |
| Another Linux | `Wrensmith-...-linux-x86_64.AppImage` | glibc 2.39 or newer |

To make games you also need Rust and a few tools. The app looks which ones you have, and says how to get the others.

## macOS

1. Open the `.dmg`, and drag Wrensmith to the folder Applications.
2. Open Wrensmith there. The first time, macOS
   [asks whether you are sure](https://support.apple.com/en-us/102445), because the app comes from the internet.

Apple looked at each version, so the question also says "Apple checked it for malicious software and none was detected".
When macOS says something else, such as that it cannot check the app, you have another file. Delete it, and download it
again from our page.

An app that still runs from the `.dmg` cannot update itself. Move it to Applications first.

## Windows

1. Open the `.msi`. **Windows warns: "Windows protected your PC".** Our installer has no signature yet, so
   [Windows does not know who made it](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation).
   You can check the file first, as below.
2. Choose "More info", and then "Run anyway".
3. Read the short terms for the parts of Microsoft in our programs, and tick "I agree to these terms". Our own code stays
   under MIT or Apache 2.0.
4. Press Install. It is installed for you alone, and needs no administrator.

You can install it without a window with `msiexec /i <the file> /qn`. By that you agree to
[the same terms](https://wrensmith.eu/licences/microsoft-runtime.txt).

Some computers have
[Smart App Control](https://learn.microsoft.com/en-us/windows/apps/develop/smart-app-control/overview) on. It blocks
each program that it does not know and that has no signature. So Wrensmith does not start there, and it can also stop
a game that you build yourself. Settings, Windows Security, App and Browser Control shows whether it is on. A
signature for Wrensmith [is planned](https://github.com/Vernum-Projecten/wrensmith/issues/31).

## Ubuntu and Debian

Open the `.deb` with a double-click, or install it in a terminal:

```sh
sudo apt install ./wrensmith_*_amd64.deb
```

The software window shows little about the file, and can say that it comes from somebody it does not know. That is
right, because it does not come from Ubuntu or Debian. The app tells you when there is a new `.deb`, and you install that in the same way.

## Another Linux

An AppImage is the whole app in one file. Put it where it can stay, for example in a folder `Applications` in your home
folder. Allow it to start, and open it:

```sh
chmod +x Wrensmith-*.AppImage
./Wrensmith-*.AppImage
```

It replaces itself with a new version, so it has to lie in a folder that you can change. When it says something about
FUSE, start it with `APPIMAGE_EXTRACT_AND_RUN=1` in front.

The window needs a graphics card with a driver for Vulkan. Without one, a message says so.

## Get test versions

Before some versions, such as 0.3.0, there is one to test, such as 0.3.0-beta.1. It comes earlier and can have more faults, so
keep a copy of your game. From 0.2.0 on, turn on "Also get test versions" in the settings, on the page Updates. The app then
offers the newest version of both kinds. When you turn it off again, you keep the version that you have, and get the
next finished one.

## Check a file

With the [GitHub CLI](https://cli.github.com) and an account at GitHub you can prove that a file is ours. The first
command says whether it belongs to the release, and the second whether our own workflow built it:

```sh
gh release verify-asset v0.1.0 <the file> --repo Vernum-Projecten/wrensmith
gh attestation verify <the file> --repo Vernum-Projecten/wrensmith
```

From 0.2.0 on you can also ask for the workflow that made it, and for the source of the version. Then a file from another
workflow or from another source does not pass:

```sh
gh attestation verify <the file> --repo Vernum-Projecten/wrensmith \
  --signer-workflow Vernum-Projecten/wrensmith/.github/workflows/packages.yml \
  --source-digest "$(gh api repos/Vernum-Projecten/wrensmith/commits/v<version> --jq .sha)"
```

Without them, compare the number of the file with the one behind `sha256:` beside its name on the page of the release.
`shasum -a 256 <the file>` prints it on macOS and Linux, and `Get-FileHash <the file>` in PowerShell on Windows, there in
capital letters.

## Remove it

| Where | How |
| --- | --- |
| macOS | Move Wrensmith from Applications to the Bin |
| Windows | Settings, Apps, Installed apps, Wrensmith, Uninstall |
| Ubuntu and Debian | `sudo apt remove wrensmith` |
| AppImage | Delete the file |

Your games stay as they are. Your settings stay too, in [these folders](../settings.md). Delete those yourself when you
want everything gone.

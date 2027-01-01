# Changelog

What is new for people who use Wrensmith. The form is that of [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

<!-- towncrier release notes start -->

## [0.1.0] - 2027-01-01

This is the first version of Wrensmith. You can open your Bevy game and look around in its scenes.

### Added

- Start a new game from a template, or open one that you have. Nothing of it runs before you say that you trust it
- See what your computer still needs for making a Bevy game, and how to install it
- Find the projects that you opened in one list, and open them again from the File menu, from the Dock on a Mac, or from the taskbar on Windows
- Build your game and start it in a window of its own. You see how far the build is, and can stop it
- Open scenes in tabs with a live 3D view, and move the camera through them. When a scene is too much for the graphics card, the app stays open
- Move, resize and hide the panels. They come back in the same places after a restart
- Find every command with the keyboard in the command palette
- Choose a light, a dark or a strong contrast theme, and one size for the whole app
- Get new versions in the app. It looks once a day, and installs nothing before you agree
- Use it on a Mac with Apple Silicon, on Windows 11, or on Linux. The oldest macOS is 15, and the oldest Ubuntu is 24.04. Another Linux needs glibc 2.39 or newer

[How to install it](https://wrensmith.eu/docs/guide/install.html) says what your system may warn about. On Windows the installer asks you to agree to short terms for the parts of Microsoft in it.

### What it cannot do yet

- Change a scene. You can only look at it, and building scenes by hand comes in 0.2.0
- Change code. Use your own code editor beside it
- Work with an AI tool or with Blender. Both come in later versions
- Work with Git, or keep checkpoints of your game. Both come in later versions too

Keep a copy of your game, as with every program this young.

### What nobody tried yet

We tried this version on macOS, and on computers of GitHub with Windows Server 2025, Ubuntu 24.04 and Ubuntu 26.04. Those have no graphics card and no person in front of them. So we do not know how it does with:

- A real computer with Windows or Linux and its graphics card
- A real Linux desktop, such as GNOME with Wayland
- A screen reader, such as Narrator, VoiceOver or Orca

Computers with Qualcomm graphics (Snapdragon) have a known fault, where things in a scene are missing or the view stops. Wrensmith draws in another way there to prevent it, and nobody has tried that on such a computer yet.

Does something go wrong, or does it work well on such a computer? Please [tell us](https://github.com/Vernum-Projecten/wrensmith/issues). Both help.

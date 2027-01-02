<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0040: We build the compiler for DirectX 12 ourselves, and it lies beside the engine

Status: accepted, 2026-12-31. The owner decided that we build it from its source (issue 276), and accepted the terms of Microsoft
for the parts of its libraries that are linked in, see the end. The owner also decided that the tags and releases of this repository show only versions of
Wrensmith. So the file is built inside the release of the app, and has none of its own.

## Context

On Windows the engine draws with DirectX 12 or Vulkan. For DirectX 12 a compiler has to turn each
shader into a program, and there are two. FXC is part of Windows, and wgpu calls it old, slow and
unmaintained. DXC is the new one, and somebody has to bring it.

The compiler works on the processor, so a graphics card does not make that faster. Nothing keeps the
result: the pipeline cache of wgpu 30.0.2 is empty on DirectX 12 (`create_pipeline_cache` in `wgpu-hal`),
and Bevy 0.20.1 gives wgpu no cache on any system. On Linux and macOS the driver keeps one itself. So a
person waits at each start of the engine.

Bevy looks for `dxcompiler.dll` in the current folder. When that is the folder of a project from
somebody else, a library in it would run inside the engine.

| Way | For | Against |
| --- | --- | --- |
| FXC | Nothing to bring | 9 to 13 seconds to the first picture, where the others take 2 to 4 |
| `statically-linked-dxc` of Bevy | Nothing beside the program | The build script of `mach-dxcompiler-rs` 0.1.4 fetches a finished library with `curl` from a fork of one person and checks no hash. It is from November 2024, and there is none for Windows on ARM with MSVC |
| `dxcompiler.dll` of Microsoft | Signed by Microsoft, for x64 and ARM | 22.5 MB, and our users would have to accept terms that protect Microsoft |
| Our own build of the same source | The open licence of LLVM, 14.5 MB, and a proof of where it was built | We look after a build of about 20 minutes for each release, and it has no signature of Microsoft |

**Windows takes what our build makes.** A shader needs a hash that Windows checks. Until 2024 only
`dxil.dll` of Microsoft could make it. Its code is open now, and since version 1.8.2505 the compiler always
makes the hash itself. We tried it on Windows Server 2022 and 2025, without developer mode and without any
`dxil.dll` that the engine could find: the scene is drawn. When one bit of the hash changes, Windows refuses the shader. The
[research](../research.md#the-compiler-for-directx-12) has the numbers.

## Decision

1. **We build `dxcompiler.dll` from the source of its makers**, from a fixed commit of a release, and change
   no line of it. We leave out SPIR-V, the tests and the converter for old shaders, and let the
   compiler make it small.
2. **The workflow of the installer builds it**, `windows-download.yml`, new for each release. That takes about as long as the app
   itself, at the same time and on another computer. The [proof](https://docs.github.com/en/actions/concepts/security/artifact-attestations) of the installer
   covers it.
3. **It has no release, no tag and no stored copy.** So nobody has to fetch it, hold it against a hash or approve it apart.
   A build with the same tools gives the same file, bit by bit, so anybody can check it.
4. **The file says that we built it**, with our name and version, because Microsoft did not. The page with
   the licences names all its makers.
5. **The engine uses it when it lies beside its own program**, by its whole path. Without it, it uses FXC. When
   the file cannot be loaded, wgpu leaves DirectX 12 out, so the engine takes a driver for Vulkan when there is one, and else FXC.
   Its log says which compiler it uses. A test holds that it is the one beside it, because everything else also works with FXC.
6. **It never looks in the current folder.** Only the variable `WGPU_DX12_COMPILER` stands above
   this, as in every Bevy game.
7. **The engine is tested with it, and the very file that people get is tried once more.** When its version changes,
   `windows-compiler.yml` runs all tests of the engine before `main` saves the build. The checks of each pull request use the saved one
   and compare its first picture with the one of FXC. The build takes too long for them, so right after a change of its version they use
   FXC and say so. A release never takes the saved file. The workflow of the installer makes the first picture with its own build, which
   has to come in less than three quarters of the time that FXC takes on the same computer, and runs the tests of scenes, pictures,
   tools and templates. Then a game is played with the installed app. Without that there is no release. Until 2 January 2027 it ran all tests of
   the engine here once more, which took more than 8 minutes of each release.
8. **The wait for a picture stays as it is.** Some of the programs belong to things that a scene
   may not use, such as the atmosphere. Leaving them out of the wait saves nothing, because Bevy
   makes the ones of the scene after all of them, and it has no switch to leave them out. We tried
   `use_gpu_instance_buffer_builder: false`, which leaves many of them out, and the scene never
   appeared on Linux.

## The C++ libraries of Microsoft

Our file is made with the C++ compiler of Microsoft, and the linker puts small parts of its libraries into
it: the C and C++ runtime, one object of ATL and three of `comsupp`. Our two programs are linked
with the C runtime in the same way (`crt-static`, [ADR 0047](0047-downloads-and-updates.md)), so this question is
older than the compiler. The terms of Visual Studio 2026 ask us to "require distributors and external end
users to agree to terms that protect the Distributable Code at least as much as these license terms". The
[research](../research.md#the-c-libraries-of-microsoft-in-our-programs) has the sentences and where they are unclear.

**The owner decided on 31 December 2026: we accept these terms for the linked parts, in our two programs and in our build of the
compiler, and name the parts openly.** The [page with the licences](https://wrensmith.eu/licences/) names them, and goes into every package. An AI read the terms and is no
lawyer, and no lawyer looked at this. It is unclear whether all linked parts are on the lists of Microsoft: the Universal C Runtime is, and we did not
find the others.

**The owner decided on 1 January 2027 how the users hear of it: a short text of our own, only for Windows, and a box to tick in the installer.**

- **The text** is [microsoft-runtime.txt](https://wrensmith.eu/licences/microsoft-runtime.txt), in `site/licences`. It is for the parts of Microsoft alone. What a person may
  do with our own code stays as it was. It stands there once: every package gets it with the other licences, so it lies beside the programs, and the installer shows the same file.
- **The installer waits for the tick** before it installs, on its only page. "Install" is off until then, as in the pages that WiX brings.
- **An update of the app asks nothing, because the person agreed to the same words before.** Our updater compares the text of the new version with
  the installed one. When a word changed, the installer opens its page, and the person can agree or stay with the old version.
- **An install without a window cannot ask.** The text says that whoever installs in this way agrees. We do not know whether that holds in
  every country.
- **We say nothing about warranty or damages of Microsoft in it.** The terms ask for words that protect the code, and we bind nobody to more than that.

An AI wrote the text and these rules from the terms of Microsoft. No lawyer looked at them.

These were the other choices:

- **Leave out ATL and `comsupp`.** The source has no switch for it, so we would carry a patch. The C runtime stays.
- **Build DXC with Clang and its own C++ library.** Its makers have not taken the change for that yet
  ([pull request 9190](https://github.com/microsoft/DirectXShaderCompiler/pull/9190)). It is untried here.
- **Build all of Wrensmith so**, for `x86_64-pc-windows-gnullvm`. Rust offers that as tier 2 and does not run its
  tests. Whether GPUI and Bevy work with it is untried.

## Consequences

- The installer of a new release brings its own compiler, also when that has the same or an older version. Windows Installer would keep the installed
  one, so the compiler is a [companion file](https://learn.microsoft.com/en-us/windows/win32/msi/companion-files) of the engine.
- An update is a new commit in the workflow, a new number in `version.inc`, one run by hand, and a look at the
  licences. [Releasing](../releasing.md#a-new-compiler-for-directx-12) has the steps. The makers published five
  versions in 2026 that were no preview.
- The library has to be updated together with wgpu, which asks for 1.8.2502 or newer.
- Nobody tried it on Windows 10, on Windows 11 as people have it, or with a real graphics card. The computers of
  GitHub draw with the processor.
- Windows on ARM can have it too. The same source builds there, and nobody ran the result.
- Without the file, the first picture can take long. In both cases the app hears `Preparing` and says so.
- When Bevy hands a cache to wgpu, and wgpu keeps one for DirectX 12, we look at this again.

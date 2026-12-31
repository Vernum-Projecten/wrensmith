<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0040: We build the compiler for DirectX 12 ourselves, and it lies beside the engine

Status: accepted, 2026-12-31. The owner decided that we build it from its source (issue 276), and accepted the terms of Microsoft
for the parts of its libraries that are linked in, see the end. The owner also decided that the tags and releases of this repository show only versions of
Wrensmith. **So nobody pushes a tag `dxc-*`.** Issue 276 moves the build into the release of the app, and changes points 2 and 3 below. Until then
the app goes without the file and uses FXC.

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
| Our own build of the same source | The open licence of LLVM, 14.5 MB, and a proof of where it was built | We look after a build of about 20 minutes, and it has no signature of Microsoft |

**Windows takes what our build makes.** A shader needs a hash that Windows checks. Until 2024 only
`dxil.dll` of Microsoft could make it. Its code is open now, and since version 1.8.2505 the compiler always
makes the hash itself. We tried it on Windows Server 2022 and 2025, without developer mode and without any
`dxil.dll` that the engine could find: the scene is drawn. When one bit of the hash changes, Windows refuses the shader. The
[research](../research.md#the-compiler-for-directx-12) has the numbers.

## Decision

1. **We build `dxcompiler.dll` from the source of its makers**, from a fixed commit of a release, and change
   no line of it. We leave out SPIR-V, the tests and the converter for old shaders, and let the
   compiler make it small.
2. **A workflow of its own builds it**, from a signed tag and only for a new version. Two computers have to make the
   same file, bit by bit. The build and its [proof](https://docs.github.com/en/actions/concepts/security/artifact-attestations)
   stand in a reusable workflow, which GitHub calls SLSA build level 3.
3. **It has a release of its own**, such as `dxc-1.10.2611-1`. That is a prerelease, so GitHub never calls
   it the latest. The app and the website only know tags such as `v1.2.3`. The installer and the checks take
   the file by its hash, as soon as the first one is there. A person approves each release before it is public.
4. **The file says that we built it**, with our name and version, because Microsoft did not. The page with
   the licences names all its makers.
5. **The engine uses it when it lies beside its own program**, by its whole path. Without it, it uses FXC. When
   the file cannot be loaded, wgpu leaves DirectX 12 out, so the engine takes a driver for Vulkan when there is one, and else FXC.
   Its log says which compiler it uses. A test holds that it is the one beside it, because everything else also works with FXC.
6. **It never looks in the current folder.** Only the variable `WGPU_DX12_COMPILER` stands above
   this, as in every Bevy game.
7. **The checks on Windows measure and test what people get**, as soon as the installer brings the file along. Until then that is FXC, and
   they measure the file of Microsoft beside it. Where a check has such a file, the first picture has to come in less than
   three quarters of the time that FXC takes on the same computer.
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
find the others. How our users hear of the terms is not decided yet.

These were the other choices:

- **Leave out ATL and `comsupp`.** The source has no switch for it, so we would carry a patch. The C runtime stays.
- **Build DXC with Clang and its own C++ library.** Its makers have not taken the change for that yet
  ([pull request 9190](https://github.com/microsoft/DirectXShaderCompiler/pull/9190)). It is untried here.
- **Build all of Wrensmith so**, for `x86_64-pc-windows-gnullvm`. Rust offers that as tier 2 and does not run its
  tests. Whether GPUI and Bevy work with it is untried.

## Consequences

- The proof alone does not say that a file came from `main`: it holds for each commit that somebody tags. So the check names the commit too.
- A tag on another commit brings its own workflow, which can leave out every check of ours. So a ruleset has to let only the owner make
  a tag `dxc-*`, and another one has to keep everybody from moving or removing it. Both are settings of the owner, and there since 31 December 2026.
- The release waits for an approval in an environment of its own, `directx-compiler`, which holds no key. The one of the app, `release`, has the
  keys. GitHub makes an environment that is missing without any protection, so the workflow asks GitHub first, and stops when nobody has to
  approve or anything but a tag `dxc-*` gets in. [Releasing](../releasing.md#a-new-compiler-for-directx-12) has the order.
- **What stays:** whoever can write to the repository can publish a release from the workflow of a branch, because `contents: write` is enough
  for that. No setting above stops it, and today only the owner can write. The installer will take the file by its hash, so such a release would not reach it.
- An update is a new commit in the workflow, a new number in `version.inc`, one run, and a look at the
  licences. [Releasing](../releasing.md#a-new-compiler-for-directx-12) has the steps. The makers published five
  versions in 2026 that were no preview.
- The library has to be updated together with wgpu, which asks for 1.8.2502 or newer.
- Nobody tried it on Windows 10, on Windows 11 as people have it, or with a real graphics card. The computers of
  GitHub draw with the processor.
- Windows on ARM can have it too. The same source builds there, and nobody ran the result.
- Without the file, the first picture can take long. In both cases the app hears `Preparing` and says so.
- When Bevy hands a cache to wgpu, and wgpu keeps one for DirectX 12, we look at this again.

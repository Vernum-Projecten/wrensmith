<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0040: The compiler for DirectX 12 lies beside the engine

Status: proposed, 2026-12-30. The code is in place. The owner still has to accept the licence of
Microsoft before a release brings the library along.

## Context

On Windows the engine draws with DirectX 12 or Vulkan. For DirectX 12 a compiler has to turn each
shader into a program, and there are two. FXC is part of Windows, and wgpu calls it old, slow and
unmaintained. DXC is the new one, and somebody has to bring it.

On the Windows computer of our checks, without a graphics card, the 32 programs that Bevy makes at
its start took 42 seconds with FXC. The compiler works on the processor, so a graphics card does
not make that faster. Nothing keeps the result: the pipeline cache of wgpu 30.0.2 is empty on
DirectX 12 (`create_pipeline_cache` in `wgpu-hal`), and Bevy 0.20.1 gives wgpu no cache on any
system. On Linux and macOS the driver keeps one itself.

Bevy looks for `dxcompiler.dll` in the current folder. When that is the folder of a project from
somebody else, a library in it would run inside the engine.

| Way | For | Against |
| --- | --- | --- |
| FXC | Nothing to bring | The slow one |
| `statically-linked-dxc` of Bevy | Nothing beside the program | The build script of `mach-dxcompiler-rs` 0.1.4 fetches a finished library with `curl` from a fork of one person and checks no hash. It is from November 2024, and there is none for Windows on ARM with MSVC |
| `dxcompiler.dll` of Microsoft beside the program | Signed by Microsoft, with a hash, for x64 and ARM, and easy to replace | 22 MB more in the installer, and terms of Microsoft |

## Decision

1. **The engine uses `dxcompiler.dll` when it lies beside its own program**, by its whole path.
   Otherwise, or when it cannot be loaded, it uses FXC.
2. **It never looks in the current folder.** Only the variable `WGPU_DX12_COMPILER` stands above
   this, as in every Bevy game.
3. **We do not use the feature `statically-linked-dxc`.** With it, nobody could prove how a release
   was built, because a program from the network goes into it without a check.
4. **The checks on Windows measure both**, from the start of the engine to a whole picture. They
   check the hash and the signature of the library. All tests run with FXC, which is what users get
   until a release brings the library along.
5. **The wait for a picture stays as it is.** Some of the 32 programs belong to things that a scene
   may not use, such as the atmosphere. Leaving them out of the wait saves nothing, because Bevy
   makes the ones of the scene after all of them, and it has no switch to leave them out. We tried
   `use_gpu_instance_buffer_builder: false`, which leaves many of them out, and the scene never
   appeared on Linux.

## Consequences

- Until a release brings the library along, the first picture on Windows with DirectX 12 can take
  long. The app hears `Preparing` and can say so.
- The terms allow bringing the library along inside an app, only for Windows. They ask that our
  users accept terms that protect Microsoft as much, and that we answer for claims. The source code
  has the open licence of LLVM, so building the library ourselves is a way out. That is a decision
  of the owner.
- The library has to be updated together with wgpu, which asks for 1.8.2502 or newer.
- When Bevy hands a cache to wgpu, and wgpu keeps one for DirectX 12, we look at this again.

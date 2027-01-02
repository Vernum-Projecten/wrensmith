<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Research

Checked on 2026-12-29. Recheck a fact before relying on it in code or a release.

## Bevy

- Bevy 0.20 was released on 8 October 2026, and crates.io lists 0.20.1.
  <https://bevy.org/news/bevy-0-20/>
- An official editor is the project's next priority and has no date. It is
  planned as "a normal Bevy app built on top of Bevy UI + BSN".
  <https://bevy.org/news/bevys-sixth-birthday/>
- Bevy 0.20 has no built-in loader for `.bsn` files.
  <https://bevy.org/news/bevy-0-20/>

### What Bevy 0.20 already has

Read on 29 December 2026 in the source at tag `v0.20.1`: `Cargo.toml`, the list of
examples, and the crates named here. Nothing was run.

- For an editor: `transform_gizmo.rs` in `bevy_gizmos`, orbit, pan and free cameras in
  `bevy_camera_controller`, an infinite grid, frame time graph and schedule data in
  `bevy_dev_tools`, and mesh picking in `bevy_picking`.
- `bevy_remote` reads, changes, adds and removes entities and components, can watch
  them, and describes every registered type. The way to connect is a separate plugin.
- The `dev` feature turns on the file watcher and the developer tools.
- The `hotpatching` feature connects to the Dioxus command line tool. Bevy's example
  says that all systems can be replaced.
  <https://github.com/bevyengine/bevy/blob/v0.20.1/examples/ecs/hotpatching_systems.rs>
- Limits of Subsecond 0.7: only the crate with `main.rs`, no changed structs, and
  thread-locals may reset. <https://docs.rs/subsecond/latest/subsecond/>
- `bevy_scene` says that Bevy "does not include a `.bsn` asset format" yet.
- Rendering: atmosphere, volumetric fog, bloom, reflections, decals, lightmaps, and an
  experimental ray traced light called Solari.

### The tools of a 3D view

Read on 30 December 2026 in the source of Bevy 0.20.1. `wrensmith_engine` ran what is used, on macOS.

| Part of Bevy | Used | Why |
| --- | --- | --- |
| `PanOrbitCamera` (`pan_orbit_camera`) | For turning and sliding | Its zoom loses the place under the pointer without depth, so coming nearer is ours. Its `momentum` and `smoothing` are off, see below the table |
| `FreeCamera` (`free_camera`) | Yes | Only while the right button is down |
| `PanCamera` (`pan_camera`) | No | It listens for a drag on a window. The other one slides a flat view too |
| `LookToPlugin`, `DollyZoomPlugin` | No | A straight side needs both at once, and the second one moves the camera thousands of times farther away |
| `MeshPickingPlugin` | `MeshRayCast` of it | The plugin looks at each move of the pointer. We look at a click, and need everything behind too |
| `TransformGizmoPlugin` | Yes | On a helper, because it writes to one thing and knows no undo |
| `TransformGizmoRenderPlugin` | Without its material | It gives the handles `StandardMaterial` with `unlit`, which brings the whole arithmetic of the light too. `tools/colours.rs` gives them ours, with the colours of the design |
| `WireframePlugin` | Yes | Where the graphics card can do it. `ViewState` says so |
| Lights of `bevy_light::gizmos` | For what a light reaches | Only when it is selected alone. The lines of several fill the view |
| `ShowFrustumGizmo` | No | They go to the farthest place, which is a kilometre as a rule |
| `InfiniteGridPlugin` | Its shader | The crate brings sound and Bevy UI |
| `FullscreenMaterial` | For the line around the selection | Bevy has none |
| `Material` and `MeshTag` | For a line around each thing | A mesh has one material for every camera, so a twin of it has the colour of its thing, with the same holes |
| `ExtendedMaterial` | No | It brings the whole arithmetic of the light into the shader of the twin, which only needs a colour |

**Why the camera does not go on after the hand,** measured on 31 December 2026 on an Apple M5 Pro. The hand
went 200 points at 1000 points a second and let go while it moved. That alone is a turn of 1.00. With the
settings of Bevy it became 1.4 at 240 rounds a second, 1.8 at 60, 2.3 at 30, and 1.0 at 15 and 10.
`controller/momentum.rs` keeps the speed for each round and not for each second, so a slower computer goes
farther. `controller/smoothing.rs` spreads a turn over 30 ms of the system's clock and a slide over 10, and what is
left when the button goes up is lost. With both at zero the camera goes the way of the hand at each of these
speeds: a turn to 0.001 and a slide to half a point. The wheel and the trackpad do not use this controller. After a flick on some
trackpads macOS sends scroll events that get weaker over time
([`momentumPhase`](https://developer.apple.com/documentation/appkit/nsevent/momentumphase)), and we take
each one as it comes.

The grey ring and the grey circle of the handles turn around the line of sight and move along the
plane of the view. In 0.20.1 `spawn_gizmo_meshes` places both without a turn, and `update_gizmo_meshes`
turns only what holds them. So they lie flat, while `transform_gizmo_hover` looks for the pointer on a ring
that faces the camera. The
[main branch](https://github.com/bevyengine/bevy/blob/dcba42879860faf8513a4b53c1cc2b8b04567c04/crates/bevy_gizmos_render/src/transform_gizmo_render.rs)
of 30 December 2026 does the same. No issue or pull request about it was found that day, and the open
[#27285](https://github.com/bevyengine/bevy/pull/27285) is about things inside others. `tools/handles.rs`
turns them.

`transform_gizmo_drag` asks `Window::cursor_position`, which has no place outside the window. So a drag
stands still there, and `tools/outside.rs` goes on with it. It uses the arithmetic that Bevy makes public,
and a test compares both inside the view.

Counted with `the_first_time_of_each_tool` in a scene of two cubes, on macOS. Opening it made 46
pipelines, the first click on a model 4 and the first handle 2. Now the click makes at most one, for a
mesh with other parts than the sample of `show/sample.rs`, and a handle none. The sample is drawn right
after the first whole picture of the scene.

On 30 December 2026 on `windows-latest`, which draws with the processor (FXC, a debug build), the first
handle came after 8.4 s: 1.7 s to make its pipeline and 6.5 s to draw with it for the first time. With our
small material the first runs gave 1.2 s, and two more with the dark edge around the handles 1.4 s. The
test waits four times as long as the first picture took, so its numbers above 5 s are five times those
(42, 6.2 and 7.0 s). The computers differ too: the old code opened the same scene in 17.4 and 20.9 s on
one of them, and the new code in 25.8 s there and in 22.4 and 22.5 s in the last two runs.

The edges of the triangles still make 1 pipeline when they are first asked for. A straight view makes 5
and comes after 2.2 s there. That is known and Bevy's own: it makes each material anew for a lens without
depth, also the light of the scene.

The directions X, Y and Z are `#df2a2a`, `#4ade80` and `#3072f0`. The arrows in the design had `#ef4444`,
`#4ade80` and `#3b82f6`. Worked out with the numbers of
[Machado, Oliveira and Fernandes](https://doi.org/10.1109/TVCG.2009.113), red and green of those are
15.1 apart (OKLab, times 100) without the cones for green, and green and blue 17.3 without those for blue.
Ours are at least 20 apart for everybody, which `everybody_can_tell_the_axes_apart` checks.

### Bevy without a window

Read on 30 December 2026 in the source of Bevy 0.20.1 and wgpu 30.0.2, and in the examples
[`headless_renderer`](https://github.com/bevyengine/bevy/blob/v0.20.1/examples/app/headless_renderer.rs)
and
[`externally_driven_headless_renderer`](https://github.com/bevyengine/bevy/blob/v0.20.1/examples/app/externally_driven_headless_renderer.rs).
Where it says so, `wrensmith_engine` ran it.

| Part of Bevy | Used | Why |
| --- | --- | --- |
| `initialize_renderer`, `RenderCreation::Manual` | Yes | It panics when nothing can draw. We call it before joining the app and catch that |
| `ScheduleRunnerPlugin` | No | It works all the time, sleeps too long (41 of 60 pictures in S1) and hears no message |
| `Readback` | No | It copies each picture once more, delivers a round later, does not say which input a picture shows, and panics when the buffer cannot be read |
| `PipelinedRenderingPlugin` | No | It draws beside the next round, so an input shows one picture later |
| `LogPlugin` | No | It follows `RUST_LOG` and writes names and values of the project |
| `TerminalCtrlCHandlerPlugin` | No | It ends the process at the next round, which is late in a still view |
| `RenderErrorHandler`, `FallbackErrorHandler` | Yes | A system that returns an error does not end the engine |
| `AssetReader` | Yes, with our own source | Sources are fixed when the app is built, and a project opens later. Bevy's reader follows links out of the folder |

What we met when it ran:

- The part that draws drops the messages of Bevy after two rounds. An engine that does not draw in
  each round lost the news of a loaded shader and never drew. `MessageRegistry::should_update`
  keeps the messages.
- Bevy also makes the lists `EntitiesNeedingSpecialization` anew in each round. When a colour changed in a
  round without drawing, the thing kept the place of its old material, and the next thing that got this
  place was drawn in the wrong colour. We showed that on a Mac, by holding one round back. The engine keeps
  these lists too (`redraw::keep_lists`).
- Bevy makes its pipelines on other threads on Linux and Windows, and at once on macOS, where the
  option for it does nothing. It draws without the ones that are not ready. So a Mac never shows
  a picture with gaps, and tests on a Mac do not find that. `PipelineCache` tells which ones wait.
- `extract_cameras` takes the format of a picture from what the graphics card had in the round
  before, and `Rgba8UnormSrgb` when there was nothing. A new picture for each size of the view
  had a first round with other pipelines, and was empty. So the view keeps one picture and
  changes its size.
- lavapipe of Mesa 26.2.4 on arm64 offers cooperative matrices and refuses them, and then Bevy
  finds no graphics card. `WGPU_SETTINGS_PRIO=webgpu` avoids that. On x86-64 it works.
- `camera_system` does not notice when the target of a camera becomes another picture, so the
  engine marks the projection as changed.
- When the graphics card goes away, most calls of wgpu panic before Bevy's error handler runs. The
  callback of the device for that comes first. After `destroy` it can be dropped without a call,
  when another callback panics beside it. So the engine takes that for the news too.
- wgpu 30.0.2 gives the whole device up when the memory of the card runs out while it submits work or
  is polled (`lose_if_oom`). The callback then gets the reason `Unknown`, and only its text, "Out of
  memory", says why. A test compares that text with `wgpu::hal::DeviceError`. The option
  `MemoryBudgetThresholds::for_device_loss` does the same on purpose, for DirectX 12 and Vulkan only.
  A test uses it, so on a Mac **nobody saw a full card give up**.
- With Vulkan, wgpu gives a small buffer from memory that it holds already, and `vkCreateBuffer` has no
  answer for a lost device. So right after a panic the question of the engine can find nothing wrong
  with a card that is gone. The app then hears of a mistake in the engine, and starts it again all the
  same.
- `wgpu::Error::Internal` comes only from the making of a shader or a pipeline, after wgpu found no
  fault in it. MDN says of [`GPUInternalError`](https://developer.mozilla.org/en-US/docs/Web/API/GPUInternalError) that
  "an operation failed for a system or implementation-specific reason, even when all validation
  requirements were satisfied". So the engine names no scene for it. The app starts the engine again
  after each of its pauses, and says this reason when it keeps failing.
- `initialize_renderer` of Bevy 0.20.1 panics when it finds no graphics card, and also when wgpu does not
  open the one that it found. Only the text of the first panic tells them apart, and Bevy keeps it for
  itself, so a test notices when it changes. In a debug build wgpu makes a compute pipeline of its own
  while it opens the card. The driver refused that one too, in the job of pull request 224, and our
  engine then said that no graphics card can draw. Now the engine says that the card did not open, and
  the app starts it again after each of its pauses. **Nobody saw yet that a second try helps.**
- A refused shader has another meaning on each system, read in wgpu 30.0.2 on 31 December 2026:
  - DirectX 12: `wgpu-hal/src/dx12/device.rs` turns every failure of the calls that make a pipeline
    into `PipelineError::Linkage`, also a full or a lost card. So the engine asks the card for 32 MiB
    before it blames the driver. **Nobody saw this with a card that was full.**
  - Vulkan: `map_pipeline_err` tells a full card apart. Another failure of the driver becomes
    `Unexpected`, and wgpu gives the card up. A person then reads that the connection was lost, and
    `ShaderRefused` comes only from naga.
  - Metal: a refused library or pipeline is `ShaderRefused`. A full card is seen only when it gives no
    memory.
- **macOS can ignore work, and wgpu says nothing.** wgpu 30.0.2 takes a command buffer that ended with an
  error for one that is done (`Fence::get_latest` in `wgpu-hal/src/metal/mod.rs`). Its issue
  [9545](https://github.com/gfx-rs/wgpu/issues/9545) is open, and pull request
  [10875](https://github.com/gfx-rs/wgpu/pull/10875) would lose the device. We ran our tests for 50 minutes
  on a virtual Mac of GitHub on 31 December 2026. The system log had a "GPU Hang" for 14 engines. For
  one of them macOS then ignored all other work, 1184 command buffers, and the app got old
  memory for each new picture. So each drawing writes a number of its own, all numbers travel with the picture, and a wrong one ends the engine with
  `GraphicsLost`.
  - **What it finds:** that macOS ignores everything, a lost copy of the picture, and a lost piece with what
    the engine wrote before the drawing: meshes, pictures and values. wgpu puts all of that in one command buffer
    (`PendingWrites` in `wgpu-core/src/device/queue.rs`), and the number is written last into it. That also holds for a drawing that is not sent, such as one while shaders are made. When a
    buffer of Bevy has to grow, or an image or storage buffer gets another size, Bevy sends what was written
    until then by itself (`slab_allocator.rs`, `storage.rs` and `texture/gpu_image.rs` of `bevy_render`
    0.20.1), and that part is not covered. A loss more than 1023 drawings back stays unseen too.
  - **What it does not find:** one lost pass of the drawing. A picture has 67 command buffers, and wgpu gives each
    pass its own (`close_if_open` and `close_and_swap` in `wgpu-core/src/command`). A copy after a pass is
    always in another one, so it cannot prove that the pass was done. The next picture is right again.
  - It goes when wgpu tells such a fault.
- On 31 December 2026 an engine ended with SIGSEGV on a Mac with macOS 27.2, inside Apple's cache of
  compiled shaders (`MTLCompilerFSCache`, `libCoreFSCache`), while Bevy made a compute pipeline. It read
  from a file that was not open. Programs without a bundle share one such cache, the folder
  `com.apple.metal` in the cache folder of the user, and many engines of our tests ran at that time.
  **It is not proven that this is the reason.** For the app it is an end without a word, like any other.
- Bevy makes a pipeline when something first needs it, so a refused shader can belong to one scene.
  When no try of the app helps, it closes that scene until the person opens it again, and the others
  open. A second scene with the same fault in between means that it belongs to none of them.
- On 30 December 2026 a virtual Mac of GitHub ("Apple Paravirtual device") refused a compute pipeline
  like that: domain `CompilerError`, code 2, "Compilation failed". The headers of Metal in the SDK name
  `MTLLibraryErrorDomain`, where 2 is "internal" and 3 is a fault in the source. They do **not name
  `CompilerError`**, so its 2 has no official meaning. Nothing official was found that says whether
  it can go away. The same test passed on the same kind of Mac before. Whether a real Mac can have it
  is **not known**. The tests get one more try after this one reason, and the engine logs the name of
  the shader.
- A file that is dropped is forgotten only after some rounds. A file with the same name in the
  next project would show the old one, so the engine waits for that.
- `DynamicWorld` refuses a whole file for one unknown type.
- Without its feature `debug`, Bevy does not say which system failed.

### Crates of the engine

Read on 30 December 2026 on crates.io and in the source.

| Crate | Version | Licence | What it does for us, and who keeps it | What replacing it costs |
| --- | --- | --- | --- | --- |
| [`bevy`](https://docs.rs/bevy/0.20.1/bevy/) | 0.20.1 | MIT or Apache-2.0 | Draws, with 12 of its features. The Bevy project | It is the engine |
| [`image`](https://docs.rs/image/0.25.10/image/), [`ktx2`](https://docs.rs/ktx2/0.5.0/ktx2/), [`base64`](https://docs.rs/base64/0.23.1/base64/) and [`percent-encoding`](https://docs.rs/percent-encoding/2.3.2/percent_encoding/) | 0.25.10, 0.5.0, 0.23.1, 2.3.2 | MIT or Apache-2.0, and `ktx2` Apache-2.0 only | Measure pictures, also inside a model. Bevy brings all four, so nothing new is compiled | Some lines |
| [`sysinfo`](https://docs.rs/sysinfo/0.40.5/sysinfo/) | 0.40.5 | MIT | Tells how much memory the engine and the computer have. Guillaume Gomez | One file |
| [`libproc`](https://docs.rs/libproc/0.15.0/libproc/) | 0.15.0 | MIT | The memory of a process on macOS with what is packed. It needs `bindgen` and the tools of Xcode to build, on macOS only. Andrew Mackenzie | One function |

- `ImageReader` of the crate `image` has limits (`image::Limits`), and Bevy 0.20.1 turns them off
  with `no_limits()`. `ImageLoaderSettings` has no way to turn them on, and models do not use it.
- `Process::memory` of `sysinfo` is what stands in memory. On a full Mac it stayed below 1000 MiB
  while the engine took 4 GB. The whole is `ri_phys_footprint` on macOS, `VmRSS` and `VmSwap` in
  `/proc` on Linux, and `virtual_memory` of `sysinfo` on Windows, which is `PrivateUsage` there.
- `sysinfo` lists every process of the computer for each look on Windows, and one look at one
  process took 0.05 ms on an Apple M5 Pro.
- `wgpu` 30.0.2 keeps the scopes that catch errors for each thread only with its feature `std`, and
  Bevy 0.20.1 leaves that out. An error of any thread then counts for the shader that Bevy makes at
  that moment: the shader is refused for good, and the error is lost. We ran it with llvmpipe. The
  engine turns `std` on. <https://docs.rs/wgpu/30.0.2/wgpu/struct.Device.html#method.push_error_scope>
- `encase`, under Bevy, has the licence MIT-0. It is MIT without the duty to name the author, so
  `deny.toml` allows it.

### The engine in numbers

Measured on 30 December 2026 on one Apple M5 Pro with macOS, in a release build. Other programs
kept the computer busy meanwhile, so the slow ends are too high. Windows, Linux and drawing with
the processor were **not measured yet**. The scenes are 400 and 5000 cubes with one light and
shadows.

| | 400, 1280 by 800 | 5000, 1280 by 800 | 400, 3200 by 2000 | 5000, 3200 by 2000 |
| --- | --- | --- | --- | --- |
| From an input to its picture in the app, the middle one | 6.1 ms | 6.1 ms | 12.0 ms | 12.5 ms |
| The same, for the slowest 5% | 15.0 ms | 14.8 ms | 17.3 ms | 19.6 ms |
| Processor in a still view, of one core | 0.2% | 0.4% | 0.4% | 0.4% |
| Processor at 54 inputs and pictures a second | 47% | 44% | 49% | 47% |
| Memory | 192 MB | 192 MB | 237 MB | 226 MB |

- From the start of the process, the middle of ten: 19 ms until the engine is in, 81 ms until an
  empty picture, 254 ms until 400 cubes.

**Again on 1 January 2027**, in a release build of main 58292139 with the repair of #363, with a load of 6 to 7:

| | 400, 1280 by 800 | 5000, 1280 by 800 | 400, 3200 by 2000 | 5000, 3200 by 2000 |
| --- | --- | --- | --- | --- |
| From an input to its picture in the app, the middle one | 11.7 ms | 12.1 ms | 13.6 ms | 13.6 ms |
| The same, for the slowest 5% | 14.7 ms | 15.1 ms | 23.0 ms | 21.9 ms |
| Processor in a still view, of one core | 0.4% | 0.6% | 0.4% | 0.6% |
| Processor at 54 inputs and pictures a second | 45% | 46% | 59% | 57% |
| Memory | 135 MB | 175 MB | 165 MB | 200 MB |

- The middle one takes longer than on 30 December in the small views. Why is not known. The load then was not written down, and
  much changed in between.
- While the view turns around 5000 cubes at 2560 by 1600 it makes 96 pictures a second, and 100 with all of them selected.
- From the start of the process, the middle of ten: 23 ms until the engine is in, 152 ms until an empty picture, 188 ms until 400 cubes.
  The slowest of the ten took 3.7 seconds.

**Edits of a scene with 100,000 flat pictures**, 14 MB of text, in a view of 640 by 400. Measured on 30
December 2026 on the same computer with much other work, by `large::edits_of_a_large_scene`. "Answer" is
what the app waits for over the link. The next picture has all of the edit.

| What | Answer | Picture |
| --- | --- | --- |
| Open. With `jackdaw_bsn` it took 7.0 s | 0.6 s | |
| One value | 14 ms the first time | 15 ms |
| A step while dragging, the middle of 120, and the slowest 5% | 0.2 ms, 1.7 ms | |
| Undo of the drag | 0.2 ms | 24 ms |
| A value of 10,000 things | 60 ms | 89 ms |
| Remove 10,000 things, and undo | 30 ms, 33 ms | 78 ms, 68 ms |
| Move 10,000 things into another, and undo | 41 ms, 15 ms | 60 ms, 35 ms |
| Copy one thing | 44 ms | 64 ms |
| Save | 81 ms | |
| Another program changes one value in the file | | 2.3 s, with 1 s for the file to be still |

**The same pictures as before.** 55 scenes, with the 46 of Bevy's
[#24233](https://github.com/bevyengine/bevy/pull/24233), were drawn by the engine with `jackdaw_bsn` and by the
one with our own code, and compared point by point: no point differs. Four scenes that could not be read
before can be read now: a value twice, `#Door` as a value, a range and a template at the start.
- The first start of a program that was just built is slower: 0.5 to 0.9 seconds before it does
  anything, because macOS looks at a new file. Once, with many other builds running, it took 13.6
  seconds until the engine was in. That did not come back, and the cause is **not known**.
- A still view costs the rounds that look for files. Four a second cost about 1%, so there is one.
- The release program is 77 MB. With 6 jobs and no saved work, a development build takes 1:21
  and a release build 3:50. After a change in our own code that is 7 seconds and 1:53.
- To measure again, run the test `measure::` of `wrensmith_engine`. Its file says how.

### A game inside the engine, measured

Read and run on 30 December 2026 for [#215](https://github.com/Vernum-Projecten/wrensmith/issues/215), with
Bevy 0.20.1, Rust 1.101.0 and Cargo 1.101.0. Decided in
[ADR 0046](adr/0046-engine-with-the-game.md).

**What was measured.** A small game with parts of its own (a choice, one that draws, one that a system
changes), `avian3d` 0.8.0, `bevy_mod_outline` 0.14.0 and `bevy_hanabi` 0.20.0, with the profile of our
template. The Mac was an M5 Pro with 48 GB and 18 cores. Other agents built on it all the time: the load was 19 to 58 and
35 GB of memory were moved to the disk. Cargo had 4 jobs and no `sccache`. So the waiting times are too long, and the
time of the processor tells more.

| | Waited | Processor |
| --- | --- | --- |
| First build of the game alone | 979 s | 2,860 s |
| The engine with the game after that, in the same build folder | 132 s | 148 s |
| The same with our engine as it is, which builds 109 crates twice | 1,016 s | 2,527 s |
| `--features dev` for the first time after that: 38 crates again | 600 s | 1,715 s |
| The engine with the game after that, with `dev` | 86 s | 113 s |
| One changed line, engine with the game, 8 times | 19 to 155 s, 39 s in the middle | 8 s |
| The same, compiling and linking only, 3 times | 13 s, 13 s, 124 s | |
| One changed line, `cargo build` of the game, 8 times | 25 to 164 s | 8 s |
| One changed line with `dev`, engine with the game, 5 times | 52 to 228 s | 5 to 6 s |
| The same, compiling and linking only, 4 times | 15 to 54 s | |
| Start to the first picture with the scene, first start after a build, static, 5 times | 3.1 to 9.2 s | |
| The same with `dev`, 5 times | 3.2 to 17.5 s | |
| The same, second start, 10 times | 0.5 to 0.8 s, once 6.6 s and once 7.5 s | |

| Room and memory | |
| --- | --- |
| Build folder of the game | 8.3 GB |
| More for the engine with the game, added up by part | about 1.2 GB, of which 250 MB is the program |
| The same with our engine as it is | 7.6 GB |
| Engine with the game, nothing drawn by it | 223 MB |
| With the physics, outlines or particles, each alone | 225 to 243 MB |
| With all three and the lines of the physics | 490 to 530 MB |
| Our own engine, release build, same scene | 215 MB |

**On three systems,** measured on 30 December 2026 on the computers of GitHub, which did nothing else
(run 52806889862, commit `332d8aa`). These are small computers, and on Linux and Windows
the processor draws. How long a person waits at home is not known.

| | macOS | Linux | Windows |
| --- | --- | --- | --- |
| First build of the game alone | 1,736 s | 1,304 s | 2,402 s |
| The engine with the game after that | 83 s | 62 s | 1,566 s, see below |
| One changed line, engine with the game, 5 times | 11 to 15 s | 12 to 13 s, once 27 s | 35 to 45 s |
| One changed line, the game | 11 to 13 s | 11 to 16 s | 41 to 44 s |
| Then to the first whole picture | 2.1 to 2.7 s | none, see below | not known, see below |
| Build folder of the game, and more for the view | 8.6 GB, 0.6 GB | 9.3 GB, 2.6 GB | 7.8 GB, 5.5 GB |
| Folder of the finished program | 0.2 GB | 2.3 GB | 1.7 GB |

- **Windows built 51 crates twice.** The unit graph names one cause: `interprocess` turns on six more features of
  `windows-sys` 0.61.2, among them `Win32_System_Pipes`. `windows-sys` lies below most of Bevy. Cargo builds
  a crate once with [all features that anybody asks for](https://doc.rust-lang.org/cargo/reference/features.html#feature-unification),
  and there is no switch to part them. The same graph comes out on a Mac with `--target x86_64-pc-windows-msvc`,
  so one computer can check all three systems.
- **The engine does not need `interprocess`.** [Microsoft](https://learn.microsoft.com/en-us/windows/win32/ipc/named-pipe-client)
  lets a program open a pipe like a file, so `File` of the standard library is enough for the side that comes in. A call on
  such a handle [holds its thread](https://learn.microsoft.com/en-us/windows/win32/fileio/synchronous-and-asynchronous-i-o)
  until it is done. We take it that calls of two threads on one handle also wait for each other, which that page does not
  say, so each direction gets a pipe of its own. The app still makes the pipes with `interprocess`. With this no crate is built twice
  on Windows, says the graph. The code passes the type check for Windows, and has not run there yet.
- **A named pipe needs one more flag.** Without `security_qos_flags`, says the
  [standard library](https://doc.rust-lang.org/std/os/windows/fs/trait.OpenOptionsExt.html#tymethod.security_qos_flags), the
  program on the other side can act with the rights of the one that opens. `interprocess` 2.4.11 does not set it either, by a search in its source.
- **Linux had no picture because the engine crashed.** It is a mistake of our way and not of the workflow. The game turns on
  `bevy_winit`, and then `DefaultPlugins` holds `WinitPlugin`. It opens a loop for windows, and panics without a
  screen: "neither WAYLAND_DISPLAY nor WAYLAND_SOCKET nor DISPLAY is set". Our own engine has no
  `bevy_winit`, so its tests draw on the same computers. On a computer with a screen it would not have shown. The engine now turns off the plugins
  that reach out of it: `WinitPlugin`, `AudioPlugin`, `GilrsPlugin` and `ClipboardPlugin`. This has not run yet.
- **Windows showed no whole picture in the 9 seconds that we looked.** The first one came after 5.1 to 5.4 s, and lacked the crate and
  the ring. The processor draws there, and the engine wrote that "the graphics card is slow". The next run looks for 30 seconds.
- **The debug information is large.** The program lies in 2.3 GB on Linux and 1.7 GB on Windows, because our template
  keeps everything for a debugger, also for Bevy. Every link goes through it.

**After the repairs,** run 52824996827 of 30 December 2026, commit `f6f1441`, with the settings of Cargo's guide and nothing built twice:

| | macOS, dynamic | macOS, static | Linux, dynamic | Linux, static |
| --- | --- | --- | --- | --- |
| First build of the game alone | 1,055 s | 1,093 s | 584 s | 1,006 s |
| The engine with the game after that | 44 s | 49 s | 24 s | 43 s |
| One changed line, 4 times | 5.9 to 7.8 s | 7.7 to 11.3 s | 3.3 s | 6.5 to 6.7 s |
| Of which the crate of the game | 3.7 to 4.8 s | 3.8 to 4.9 s | 2.3 s | 4.0 to 4.2 s |
| Then to a whole picture | 1.8 to 2.1 s | 1.8 to 2.2 s | 1.0 to 1.2 s | 2.8 to 3.1 s |
| The same line, the game | 6.0 s | 8.1 s | 3.2 s | 6.3 s |
| Build folder, and the program | 2.4 GB, 0.2 GB | 2.6 GB, 0.2 GB | 2.6 GB, 0.3 GB | 2.7 GB, 0.3 GB |

- **The first look takes longer on macOS,** 11 to 12 s, once after a build.
- **The crate of the game is compiled for each program,** though `units.py` calls the two the same. So the view and the game each cost a full build.
- **`mold` is not faster than LLD on Linux:** 3.2 s against 3.3 s, and 6.2 s against 6.6 s.
- **Windows did not compile.** The graph says that nothing is built twice. In `wrensmith_link` the engine side used
  `MOST_QUESTIONS` out of the app side, which is left out there. The limit belongs to the messages. With that, `cargo check` for
  `x86_64-pc-windows-msvc` passes on a Mac for `wrensmith_link` with the features of the job.
- **`bevy_remote` builds 56 crates again,** by the unit graph on a Mac: it turns on `bevy_utils/debug` and the default features of `bevy_state`.

**Our engine behind a feature of the game,** run 52836175256 of 30 December 2026, commit `a75e876`. The game has only a `main.rs`. The view and
playing are the same program:

| One changed line | Linux, static | Linux, dynamic | macOS, static | macOS, dynamic |
| --- | --- | --- | --- | --- |
| With the feature, for both | 5.0 s | 5.1 to 5.2 s | 10.3 to 11.0 s | 6.9 to 11.6 s |
| The small program, for the view | 5.1 to 5.2 s | 5.1 to 5.2 s | 9.8 to 15.2 s | 6.9 to 9.1 s |
| And the game, to play | 4.9 s | 4.9 s | 9.9 s | 6.7 s |
| With the feature, to a whole picture | 1.2 to 1.3 s | Did not start | 2.0 to 2.8 s, first 12.0 s | Did not start |

- **It did not start with shared libraries because of a mistake in our script.** The copy of the game lay outside of our repository, without
  `rust-toolchain.toml`. So Cargo took the Rust of the computer and built all 492 crates again, which took 13 to 23 minutes, and the program then missed the
  library of that Rust. A copy with two tiny crates shows the same on a Mac: "Library not loaded: libstd", and with the file
  the shared library is `Fresh` and the program runs. So the app has to start Cargo in the folder of the project.
- **Windows built and did not start.** One line took 6.9 to 7.4 s with shared libraries, and 16.5 to 16.8 s without them for the small program (13.4 to 13.7 s
  with `rust-lld`). Every start failed: the lean app side made the pipe for greetings only for reading, and reads from it with a time
  limit. `interprocess` changes the state of the pipe for that, and Microsoft asks for
  [`GENERIC_READ` and `FILE_WRITE_ATTRIBUTES`](https://learn.microsoft.com/en-us/windows/win32/api/namedpipeapi/nf-namedpipeapi-setnamedpipehandlestate) there.
  The end that makes such a pipe has only [`GENERIC_READ`](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-createnamedpipea). So the app closed each
  connection at once. The app side now makes that pipe for both ways and only reads from it.
- **The connection alone works on Windows,** measured in job 163604367141 of commit `3d435c6`, without Bevy:

  | What | Answer of Windows |
  | --- | --- |
  | A time limit for reads on an end that only reads | Error 5, "Access is denied." |
  | One `File`: a write while another thread waits to read | The write waits. It went through after 2.0 s, when the read got something |
  | The same through `try_clone` | The same |
  | A greeting and a welcome on one connection in turn, then 64 MB one way | Works, 43 ms |
  | Questions and answers while pictures of 2.3 MB come | 23,509 answers and 298 pictures in 3 s, the slowest answer after 2.6 ms |
  | Asked to end, the app leaves, the engine is killed | Each side knows within 2 ms |

  So the standard library needs a connection for each direction. That Windows makes calls on one such handle wait for each other was our guess before, and is
  measured now.
- **The numbers with the feature come from another Rust** than the others in the table, for the same reason. The next run repairs that.

**The last run, on all three systems,** 52849823084 of 30 December 2026, commit `3d435c6`. The game has one `main.rs`, one dependency, one feature and one call.
Nothing but the game itself is built twice. The view stood on the lean connection without `interprocess`:

| | Linux, dynamic | Linux, static | macOS, dynamic | macOS, static | Windows, dynamic | Windows, static |
| --- | --- | --- | --- | --- | --- | --- |
| First build of the game | 730 s | 960 s | 1,227 s | 1,186 s | 1,705 s | 1,880 s |
| With the feature after that | 32 s | 41 s | 63 s | 58 s | 68 s | 80 s |
| One changed line, 4 times | 3.9 to 4.0 s | 5.9 to 6.0 s | 8.8 to 10.1 s | 8.9 to 10.5 s | 10.9 to 11.0 s | 16.4 to 17.3 s |
| Then to the crate and the ring | 1.2 to 1.3 s | 2.5 to 3.0 s | 2.1 to 2.7 s | 2.0 to 2.5 s | 13.2 to 13.6 s | Over 14.5 s, once 20 s |
| The same line without the feature | 3.5 s | 5.3 s | 7.4 s | 9.1 s | 9.5 s | 15.5 s |
| One line while a view runs | 5.2 s | 8.4 s | 19.7 s | 19.7 s | Refused | Refused |
| The same, the view being a copy | 5.4 s | 9.1 s | 22.0 s | 22.3 s | 14.3 s | 23.2 s |
| With `rust-lld` | | | | | 10.3 to 10.4 s | 13.5 to 13.9 s |
| Build folder | 2.6 GB | 2.7 GB | 2.2 GB | 2.4 GB | 2.9 GB | 3.0 GB |

- **Nothing of the editor is in the game without the feature:** no crate in `cargo tree` and no name in the program. With the feature the same search found both.
- **Windows does not replace a program that runs.** Cargo ends with "failed to remove file `yard.exe`" and "Access is denied. (os error 5)".
- **"Never whole" on Windows without shared libraries was our limit of 12 seconds.** In the same job a view that got 30 seconds showed the crate and the ring after
  20.1 s, with the same colours as the other Windows job. Two views that got 40 seconds showed them too. With shared libraries they came after 13 to 14 s.
- **Where that time goes on Windows is only half known.** The engine said after 5.6 and 6.1 s that no pipeline was late any more. Then its thread waited more than 5 s,
  and in the other job more than 10 s, for the driver to finish a picture ("the graphics card is slow"). The processor draws there. Our script left out the lines that name the
  driver and the pipelines, so how much is the compiler of shaders and how much is drawing is not known. FXC took 42 s for the 32 programs of Bevy's start on such a computer
  ([ADR 0040](adr/0040-directx-compiler.md)), and a graphics card does not make that part faster.
- **The outline is missing on Windows, for the whole time.** 0 blue points in both Windows jobs up to 33 s, and 2,145 in all four others. Our test for a whole picture counted only the
  crate and the ring, so it did not see this. `outline.wesl` of `bevy_mod_outline` 0.14.0 has `let iid = vertex_no_morph.instance_index;`, the form with which naga 30.0.2 goes
  wrong for DirectX 12 (see "What Bevy draws wrong with DirectX 12"). Proven on 31 December 2026.
- **The view draws all the time, though nothing in the scene changes.** 739 and 765 pictures in about 30 s on macOS, and the last one less than 0.1 s before the end. The lines of the physics
  ask for them: with `PhysicsDebugPlugin` there were 176 pictures in 3 s before, and 5 without it. Without it the view rests.
- **A build beside such a view takes longer:** about 2.2 times on macOS, and 1.3 to 1.5 times on Linux and Windows. On Linux and Windows the engine said that the processor
  draws. On macOS it did not say so. We did not measure a build beside a view that rests.

**What is official for faster builds,** read on 30 December 2026:

| What | Source | For us |
| --- | --- | --- |
| `debug = "line-tables-only"` for the own crates and `debug = false` for the others | [Cargo](https://doc.rust-lang.org/cargo/guide/build-performance.html): faster code, links and less room. A panic keeps its file and line | Into the template. Who wants a debugger builds everything once more |
| `bevy/dynamic_linking` | [Bevy](https://bevy.org/learn/quick-start/getting-started/setup/): "the most impactful compilation time decrease" | The feature `dev` of our template has it. The app has to use it for building |
| The linker on Linux | [Rust](https://blog.rust-lang.org/2025/09/01/rust-lld-on-1.90.0-stable/) uses LLD by itself since 1.90 | Nothing to do. `mold` is measured beside it |
| The linker on Windows | [Bevy 0.20.1](https://github.com/bevyengine/bevy/blob/v0.20.1/.cargo/config_fast_builds.toml) names `rust-lld.exe` | Measured |
| The linker on macOS | The same file: "The default ld64 linker is faster" | Nothing to do |
| `split-debuginfo` | [Cargo](https://doc.rust-lang.org/cargo/reference/profiles.html#split-debuginfo) uses `unpacked` on macOS by itself, and MSVC only knows `packed` | Nothing to do |
| Cranelift, shared generics, more threads in the compiler | The guides of both | No. They need a nightly Rust |

**What came out:**

- **Descriptions need the same build.** A program has to be built with the game to say what its types are. Writing
  all 1,464 types with their defaults took 7 to 9 ms and 284 KB.
- **Linking the game is enough for its values.** With only `use yard as _;` the engine knew all parts of the game
  and of the three add-ons, through `reflect_auto_register`. An add-on that the code never names is left out by
  the compiler, also when it stands in `Cargo.toml`.
- **The feature sets decide whether Bevy is built twice.** `cargo build --unit-graph` lists what is shared. With the
  engine as it is, 409 of 525 parts of the build are. After the changes in ADR 0046 it is 524, all but the
  program of the game itself. The feature `debug`, which `bevy_remote` turns on in `bevy_utils`, builds 56 crates again.
- **The folder counts.** Started outside the project, Cargo took another Rust, and all of Bevy was built again.
- **A game with `bevy/dynamic_linking`** needs the folder of `rustc --print target-libdir` in the search path
  for libraries when we start the program ourselves. Without it the engine ends before it joins, and our test waited
  its whole three minutes.
- **Loading a library again is not safe.** With a field of another size, Rust gave the type a new number, so
  Bevy saw a new part. With `u32` in place of `f32` the number stayed the same, and the library read
  1.0 as 1065353216. No `unsafe` was in the code of the game.
- **A mistake of the game** ends as our engine plans it. A panic told the file and the line, and the engine was gone
  0.3 s after the scene was loaded. A loop without end brought `Silent` 5.9 s after the scene was loaded.
- **The shapes of `avian3d`** (`PhysicsDebugPlugin`) ask for a new picture all the time: 176 in 3 seconds, and 5
  without them. The physics alone, the outlines and the particles let the view rest.
- **`Collider` of `avian3d` cannot be read by Bevy's reflection.** `ColliderConstructor` can, and makes one.
- With `Time<Virtual>` paused the crate stayed in the air. A system without time, which moved a thing in
  each round, was found by the change ticks of Bevy.
- A game with only `main.rs` can be built as a library by a package of ours that points at the file. Private
  parts are then known, and its plugins cannot be reached.

**What Bevy has and plans,** read in the source of 0.20.1 and on `main` at `dcba42879`, 30 December 2026:

| What | Used | Why |
| --- | --- | --- |
| [`reflect_auto_register`](https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_reflect/src/lib.rs) | Yes | It finds the parts on all three systems with `inventory`. Types with open parameters are left out |
| `Time<Virtual>` | Yes | Bevy's own switch for standing still |
| [`registry.schema`](https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_remote/src/builtin_methods.rs) of `bevy_remote` | Not in this engine | The crate changes the features of Bevy, and in 0.20.1 it gives no defaults and no notes such as a range. On `main` it gives both ([notes](https://github.com/bevyengine/bevy/blob/main/_release-content/release-notes/inspection.md)) |
| [`dynamic_linking`](https://bevy.org/learn/quick-start/getting-started/setup/) | When the game has it | On Windows it needs optimised crates, or there are "too many exported symbols". Our template has that |
| `hotpatching` with [Subsecond](https://docs.rs/subsecond/0.8.0-alpha.4/subsecond/) | No, S6 decides | Only the crate with `main.rs` is replaced, and "a `main.rs` importing a `lib.rs` won't patch sensibly" |
| `bevy_scene` | Not for this | It has no reader for files yet, also not on `main`. `bevy_bsn` there is the parser only |
| `bevy_inspector`, `bevy_annotations`, on `main` | Later | An inspector inside the game or over the Remote Protocol ([#26783](https://github.com/bevyengine/bevy/issues/26783)). The notes for range, step, unit and name fit point 2 of ADR 0023 |
| The official editor | Nothing to use | The old trial [`bevy_editor_prototypes`](https://github.com/bevyengine/bevy_editor_prototypes) is closed. We found no text that says how it will get the parts of a game |
| Bevy ready built, [#24967](https://github.com/bevyengine/bevy/issues/24967) | Nothing yet | An open wish. It would shorten the first wait |
| Plugins as data, [#24920](https://github.com/bevyengine/bevy/pull/24920) | Nothing yet | A draft. It wants to tell an editor about an app without running it |

Pages of Cargo and Rust that were read: [the build cache](https://doc.rust-lang.org/cargo/reference/build-cache.html),
[profiles](https://doc.rust-lang.org/cargo/reference/profiles.html),
[settings](https://doc.rust-lang.org/cargo/reference/config.html) and
[linkage](https://doc.rust-lang.org/reference/linkage.html).

**Not known:** what the repairs for Windows and Linux bring, what happens when the game and the view are built at the same
moment, the waiting times on a calm computer, and so whether Q-5
(5 seconds) holds. The first start after a build is slow. macOS checks new programs
([nextest](https://nexte.st/docs/installation/macos/) describes it), and we did not prove that this is the reason.

### A game built against finished parts

Read on 30 December 2026 in the issues of [Jackdaw](https://github.com/jbuehler23/jackdaw), another editor for Bevy.
It ships finished parts of Bevy, and a wrapper around `rustc` puts them into the build of each game. The issues
are what its users wrote, and we did not repeat them there.

| Issue | What happened | For us |
| --- | --- | --- |
| [376](https://github.com/jbuehler23/jackdaw/issues/376), open | A game with `lightyear` does not build. The finished `rand` lacks `std_rng` | Our own engine lacks it too, so finished parts would fail in the same way. With the way of ADR 0046 our game with `lightyear` 0.31.0 built, 0 crates twice, and showed its scene |
| [381](https://github.com/jbuehler23/jackdaw/issues/381), closed | The command for `rustc` got longer than 32,767 characters on Windows | We have no wrapper. Cargo 1.101 itself tries again with a file when a command is too long ([source](https://github.com/rust-lang/cargo/blob/rust-1.101.0/crates/cargo-util/src/process_builder.rs)). Not tried on Windows |
| [589](https://github.com/jbuehler23/jackdaw/issues/589) and [349](https://github.com/jbuehler23/jackdaw/issues/349), open | Only the toolchain of the editor works, a nightly | The toolchain of the project builds ours too. It has to be 1.100 or newer |
| [339](https://github.com/jbuehler23/jackdaw/issues/339), closed | On Windows the folders of libraries had to be in `PATH`. The reporter later wrote that it already worked | We met the same on macOS with `dev`, and set the folder |
| [371](https://github.com/jbuehler23/jackdaw/issues/371) and [364](https://github.com/jbuehler23/jackdaw/issues/364), closed | Extensions were gone after a restart, and the setup ran again | The finished program stays in the cache. Test a second start of the app without a build |
| [327](https://github.com/jbuehler23/jackdaw/issues/327), open | 3 min 40 s to build the editor on a fast Windows computer | Our library is small, and the interface is not in it |
| [779](https://github.com/jbuehler23/jackdaw/issues/779), closed | Every value of 1,600 things went out in each picture, at 9 to 13 pictures a second. Only changes gave 35 to 46 | Point 13 of ADR 0046 |
| [851](https://github.com/jbuehler23/jackdaw/issues/851), closed, and [850](https://github.com/jbuehler23/jackdaw/issues/850), open | Reading the types needed a graphics card. On NixOS the build lost `LD_LIBRARY_PATH` | Point 12. A failed description is never called a success |

### Add-ons for Bevy

Counted on 30 December 2026 on crates.io (<https://crates.io/api/v1/crates/bevy/reverse_dependencies>):
1,961 crates depend on `bevy`, and 546 of them ask for 0.20. Crates that depend only on its parts,
such as `bevy_ecs`, are not in this number. Bevy's own list with groups had 386 entries
(<https://github.com/bevyengine/bevy-assets>), and an entry can name its crate.

## Jackdaw

Source: <https://github.com/jbuehler23/jackdaw>, read at commit `dd278df`.

- Licensed MIT or Apache-2.0. Release 0.20.2 is on crates.io, and the
  `release-0.20` branch targets Bevy 0.20.
- Offers two ways to extend it: `JackdawEditorPlugins` for a custom standalone
  editor, and signed runtime extensions.
- Has a viewport, inspector, terrain, brushes, `.bsn` scenes, and play in the
  editor with the game in its own process.
- Has an MCP server whose document edits can be undone.
- Builds for Linux x86-64, macOS Apple Silicon and Windows x86-64. No Apple
  signing or notarization step was found in its workflows.
- Calls itself "Very early in dev, expect bugs and changes!"
- No built-in agent terminal, Blender integration or project checkpoints were
  found. These are where Wrensmith adds something.
- Wrensmith builds on no part of it ([ADR 0041](adr/0041-no-jackdaw.md)).

## Related crates

| Crate | Version | Use |
| --- | --- | --- |
| `bevy_brp_mcp` | 0.24.1 | MCP for a running Bevy game, supports 0.20. An alternative for live game access |
| `avian3d` | 0.8.0 | Physics, supports 0.20 |
| `bevy_skein` | 0.7.0 | Bevy components set in Blender, supports 0.20 |
| `rmcp` | 3.17.1 | Rust MCP SDK |
| `alacritty_terminal` | 0.26.0 | Terminal state |
| `portable-pty` | 0.9.0 | Pseudo-terminals. Last release February 2025. Not used, because it starts the program by itself |

### Libraries for files, logs and a second start

Read on 2026-12-29 on crates.io, docs.rs and in the source of each version.

| Crate | Version | Licence | What it does for us, and who keeps it | What replacing it costs |
| --- | --- | --- | --- | --- |
| [`toml_edit`](https://docs.rs/toml_edit/0.25.22/toml_edit/) | 0.25.22 | MIT or Apache-2.0 | Changes a TOML file and keeps comments and order. The `toml-rs` project, which also makes the parser of Cargo | One module, `document` |
| [`tempfile`](https://docs.rs/tempfile/3.27.0/tempfile/) | 3.27.0 | MIT or Apache-2.0 | Makes a new file beside the old one with the right permissions. Steven Allen | Some lines in `save` |
| [`tracing`](https://docs.rs/tracing/0.1.45/tracing/) | 0.1.45 | MIT | The events for logs. The Tokio project | High, because all code calls it |
| [`tracing-log`](https://docs.rs/tracing-log/0.2.0/tracing_log/) | 0.2.0 | MIT | Hands errors of libraries that use `log`, as GPUI does, to our log. The Tokio project | Low, one small file |
| [`tracing-subscriber`](https://docs.rs/tracing-subscriber/0.3.24/tracing_subscriber/) | 0.3.24 | MIT | Turns events into lines. The Tokio project | One small module |
| [`interprocess`](https://docs.rs/interprocess/2.4.11/interprocess/) | 2.4.11 | 0BSD or Apache-2.0 | Named pipes on Windows and Unix sockets, without `unsafe` in our code. One person, with six releases since October 2026 | Two files in `start` |
| [`widestring`](https://docs.rs/widestring/1.2.1/widestring/) | 1.2.1 | MIT or Apache-2.0 | The text type that `interprocess` asks for on Windows | Goes with `interprocess` |
| [`serde_json`](https://docs.rs/serde_json/1.0.157/serde_json/), [`serde`](https://docs.rs/serde/1.0.230/serde/) | 1.0.157, 1.0.230 | MIT or Apache-2.0 | The messages of a second start. The `serde-rs` project | One file |
| [`getrandom`](https://docs.rs/getrandom/0.4.4/getrandom/) | 0.4.4 | MIT or Apache-2.0 | A name for the socket that nobody can guess. The `rust-random` project | One line |
| [`rustix`](https://docs.rs/rustix/1.1.7/rustix/) | 1.1.7 | Apache-2.0 or MIT | The plain `fsync` on macOS, without `unsafe` in our code. The Bytecode Alliance | One line |
| [`sha2`](https://docs.rs/sha2/0.11.3/sha2/) | 0.11.3 | MIT or Apache-2.0 | The code in the name of a settings file, which has to stay the same for ever. The `RustCrypto` project | One line |
| [`sysinfo`](https://docs.rs/sysinfo/0.40.5/sysinfo/) | 0.40.5 | MIT | The id of the user on Windows, for the rights of the pipe, and the version of the system for the top of a log. Guillaume Gomez | One small file in `wrensmith_link`, and one function |
| [`jiff`](https://docs.rs/jiff/1.1.1/jiff/) | 1.1.1 | Unlicense or MIT | Writes dates in logs and names of files. Andrew Gallant | One function |
| [`icu_datetime`](https://docs.rs/icu_datetime/2.4.0/icu_datetime/), [`icu_calendar`](https://docs.rs/icu_calendar/2.4.0/icu_calendar/) | 2.4.0 | Unicode-3.0 | Writes a day and a time in the language and calendar of the person. The Unicode project | One file in `wrensmith_moment` |
| [`ashpd`](https://docs.rs/ashpd/0.14.3/ashpd/), [`async-io`](https://docs.rs/async-io/2.7.0/async_io/) | 0.14.3, 2.7.0 | MIT; MIT or Apache-2.0 | Asks GNOME for the clock of 12 or 24 hours, with a limit of time, and moves a file to the trash through the [portal](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Trash.html). GPUI brings both along | Two functions |
| [`async-channel`](https://docs.rs/async-channel/2.5.0/async_channel/) | 2.5.0 | Apache-2.0 or MIT | Brings news from our threads to the interface thread. GPUI uses it too. The `smol-rs` project | Some lines in four files |
| [`notify`](https://docs.rs/notify/9.0.1/notify/) | 9.0.1 | CC0-1.0 | Begins a watch on files in a test of `wrensmith_process`, because macOS then ends a copy made by `fork`. The app itself does not use it, see below. The `notify-rs` project | One test |
| [`signal-hook`](https://docs.rs/signal-hook/0.4.7/signal_hook/) | 0.4.7 | MIT or Apache-2.0 | Hears that macOS or Linux asks the app to end. Michal Vaner | One file, `process/signals.rs` |
| [`libproc`](https://docs.rs/libproc/0.15.0/libproc/) | 0.15.0 | MIT | Says on macOS which signals the app was told to ignore. The engine uses it too. Andrew Mackenzie | One function |
| [`url`](https://docs.rs/url/2.5.9/url/) | 2.5.9 | MIT or Apache-2.0 | Turns the address that macOS hands over into a path, and reads links in the terminal. The Servo project, and GPUI brings it along | One function in each of two crates |
| [`sys-locale`](https://docs.rs/sys-locale/0.3.2/sys_locale/) | 0.3.2 | MIT or Apache-2.0 | The language of the system. 1Password | One line |
| [`winsafe`](https://docs.rs/winsafe/0.0.29/winsafe/) | 0.0.29 | MIT | `AllowSetForegroundWindow` and `MessageBox` without `unsafe` in our code. One person | Two lines |
| [`objc2-app-kit`](https://docs.rs/objc2-app-kit/0.3.2/objc2_app_kit/), [`objc2-foundation`](https://docs.rs/objc2-foundation/0.3.2/objc2_foundation/), [`objc2`](https://docs.rs/objc2/0.6.5/objc2/) | 0.3.2, 0.3.2, 0.6.5 | MIT; `objc2-app-kit` also Zlib or Apache-2.0 | `NSAlert` without `unsafe` in our code. GPUI has them already, so they add no crate to the build. The `objc2` project | One function in `app/alert.rs` |
| [`objc2-metal`](https://docs.rs/objc2-metal/0.3.2/objc2_metal/) | 0.3.2 | MIT, Zlib or Apache-2.0 | Names the graphics card of a Mac. `gpu_specs` of GPUI 0.3.0 gives nothing there (`gpui_platform_macos`, `window.rs`). GPUI has the crate already. The `objc2` project | One function in `about/computer.rs` |

- `tracing-appender` 0.2.6 starts a new file by time only. Its builder can keep the last
  files by number, and has no limit in bytes, for one file or for all together. So the
  limit is our own code.
  <https://docs.rs/tracing-appender/0.2.6/tracing_appender/rolling/struct.Builder.html>
- `toml_edit` writes `\n` for `\r\n` and drops a byte order mark, found by a test. We put
  both back.
- `interprocess` has no time limits for pipes on Windows, and its reader takes an empty pipe
  in non-blocking mode for a closed one. So each conversation has its own thread, and the
  one who waits has the time limit.
- `interprocess` cannot set the permissions of a socket on macOS. A folder that only the
  user can open protects it.
- The path of a Unix socket has room for 104 bytes on macOS and 108 on Linux, which a long
  home folder can exceed.
- `sync_all` of the standard library is `F_FULLFSYNC` on macOS, and nothing else. The manual
  page fcntl(2) of macOS says that it works on HFS, FAT, UDF and APFS. A network share can
  refuse it, so we then use the plain `fsync`. A test stands in for such a share. **No real
  share was tried.**
- An app that starts as administrator on Windows: Microsoft's pages do not agree on who owns
  what it makes. One says that the
  [Administrators group](https://learn.microsoft.com/en-us/windows/win32/ad/how-security-descriptors-are-set-on-new-directory-objects)
  does, and one says that with User Account Control it is
  [the user](https://learn.microsoft.com/en-us/previous-versions/troubleshoot/windows-server/default-owner-objects-created-members-administrators-group-not-available).
  So the rights of our pipe name the user and not the owner. They also give the pipe the
  usual [level of trust](https://learn.microsoft.com/en-us/windows/win32/secauthz/mandatory-integrity-control),
  because that page says that new objects of an administrator get the high one, which
  other processes cannot write to. **This was not tried on a computer:** start the app as
  administrator, start it again as usual, and look whether the first one takes the project.
- [`AllowSetForegroundWindow`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-allowsetforegroundwindow)
  has to be called by the second process, and before the first one tries to come to the front.
- What GPUI 0.3.0 tells an app about its end, read in its source on 2026-12-29:
  - **macOS:** quitting, logging out and shutting down all come through
    `applicationWillTerminate`, and the process ends right after our last function.
  - **Windows:** `WM_ENDSESSION` runs the same function and then ends the process.
  - **Linux:** GPUI hears no signal. When the display server goes away, its loop ends and the
    function runs. So a thread of ours listens for SIGHUP, SIGINT and SIGTERM.
  - All three give that function 200 milliseconds for work in the background, so we save
    before it returns.
- A message box when no window opens, read on 2026-12-30:
  - **macOS and Windows** have one of their own that needs nothing of GPUI:
    [`NSAlert`](https://developer.apple.com/documentation/appkit/nsalert) and
    [`MessageBoxW`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-messageboxw),
    which can stand alone without an owner window. The box of macOS was tried in the real app.
    **The one of Windows was only compiled.**
  - **Linux** has none that every desktop shares. The
    [notifications of freedesktop.org](https://specifications.freedesktop.org/notification-spec/latest/)
    come closest, and GPUI sends them. **This was only compiled.**
  - [`rfd`](https://docs.rs/rfd/0.18.0/rfd/) 0.18.0 (MIT) has all three. We do not use it: on
    Linux its message box needs the program `zenity`, which a computer may lack, and for the
    other two we have the calls already.
- `nohup` starts a program with SIGHUP ignored, and
  [POSIX.1-2024](https://pubs.opengroup.org/onlinepubs/9799919799/functions/exec.html) keeps an
  ignored signal ignored in a program that is started. The call for it is `sigaction`, which
  `nix` 0.32.0 and `signal-hook` 0.4.7 do not offer as safe code. The system also says it about
  a process: Linux in the line `SigIgn` of
  [`/proc/self/status`](https://man7.org/linux/man-pages/man5/proc_pid_status.5.html), and macOS
  in `p_sigignore` of `sysctl` with `KERN_PROC_PID`, which `libproc` 0.15.0 reads with
  [`kproc_info_raw`](https://docs.rs/libproc/0.15.0/libproc/libproc/proc_pid/fn.kproc_info_raw.html).
  So nothing has to be started. Tried on macOS 27.2 on 2026-12-30.
- macOS starts no second process for a folder that somebody opens with the app. It calls
  [`application(_:open:)`](https://developer.apple.com/documentation/appkit/nsapplicationdelegate/application(_:open:)),
  which GPUI 0.3.0 passes on with `Application::on_open_urls` as texts such as
  `file:///Users/ann/My%20game/`. It only does so for an app whose `Info.plist` names folders in
  [`CFBundleDocumentTypes`](https://developer.apple.com/documentation/bundleresources/information-property-list/cfbundledocumenttypes),
  with the type `public.folder`. The package of the app has to have that. Read on 2026-12-30.
- A panic in the background of GPUI 0.3.0, read in its source on 2026-12-30: macOS and Windows end
  the process, because the panic reaches a function of the system. On Linux only that thread
  ends, and on every system the same holds for a thread that we start.
- A task of GPUI 0.3.0 that is detached and outlives its app panics with "app was released before
  async operation completed" (`async_context.rs`). A task that the app holds is cancelled with it,
  so ours are kept by `tasks::keep` or by their owner.
- Full screen on a real system: GPUI 0.3.0 can first make an ordinary window and enlarge it a
  moment later, so the first measure of a window is not yet how it was asked for.
- Ending an app on Windows from outside: GPUI 0.3.0 has a hidden window for its own messages. It
  passes `WM_CLOSE` on to the system, which removes that window (`platform.rs` of
  `gpui_platform_windows`). Tried on 2026-12-31 on `windows-latest` with a development build:
  `taskkill` without `/F` ended the app 8 of 8 times with code 0, and so did the two messages of a
  shutdown, 3 of 3 times. `whole_app` tests `taskkill` and the two messages of a log off. `WM_CLOSE`
  to the hidden window alone left the app running each time, and we know of no program that sends it
  there alone. **Not tried:** a real log off, and an app that is busy at that moment. There the hidden
  window can go first.
- Wayland with a scale such as 150 percent: GPUI 0.3.0 measures the screen of a window with the
  real scale, and the screens in its list with the next whole number. We always take the screen
  from the list. **No such screen was tried,** a test has the numbers.
- A change of a settings file, measured on 2026-12-29 on macOS 27 with a development build: the
  app needs 0.11 seconds after the system reports it. The system itself took 0.02 to 0.8 seconds,
  and once 3.9, while other programs kept its `fseventsd` busy. A second round on 2026-12-29 saw the
  change within a second in 10 of 16 tries. So we promise no time.
- A Wayland system lets an app come forward with a token in `XDG_ACTIVATION_TOKEN`. GPUI 0.3.0
  uses one only for the first window of a process, and `activate` takes none. So a second
  start cannot pass its token on, and the system may only mark the window. `org.freedesktop.Application`
  over D-Bus gives the app the same token, so it changes nothing. Read again on 2026-12-31.
  <https://wayland.app/protocols/xdg-activation-v1>
- On Linux `open_url` of GPUI 0.3.0 starts `xdg-open` or the next program of the crate `open` 5.4.5, with the token of
  the last click, and asks the desktop over D-Bus only when none works. `reveal_path` asks over D-Bus first. The
  program gets the environment of the app. Our AppImage finds its libraries with `rpath` and sets no
  `LD_LIBRARY_PATH`, so a browser gets only variables such as `APPIMAGE` and `APPDIR` from it. GPUI Kit 1.2.0 also
  opens addresses by itself: `Link::href`, `link` of a menu, a link in a `TextView` without `on_link_click`, and the
  pop-ups of its editor. Read in the sources on 2026-12-31, not tried in an AppImage.
- Since Rust 1.89 the standard library can lock a file. The system lets go of the lock when a
  process ends. <https://doc.rust-lang.org/std/fs/struct.File.html#method.try_lock>
- Linux programs ignore an XDG variable that is empty or holds a relative path, and make a
  missing folder with mode 0700. <https://specifications.freedesktop.org/basedir/latest/>

- Keys that a desktop keeps for itself, read on 2026-12-30, because an app never gets them:
  - KDE Plasma, in the source of KWin at `24f303f3f9`: `Ctrl` with F1 to F4, F7, F9 and F10, and
    `Alt` with F3 and F4
    ([windows](https://github.com/KDE/kwin/blob/master/src/plugins/windowview/windowvieweffect.cpp),
    [desktops](https://github.com/KDE/kwin/blob/master/src/virtualdesktops.cpp),
    [actions](https://github.com/KDE/kwin/blob/master/src/useractions.cpp)).
    [Plasma](https://github.com/KDE/plasma-workspace/blob/master/shell/shellcorona.cpp) adds
    `Ctrl+F12` and `Alt+F1`.
  - GNOME: `Alt` with F2, F4 to F8 and F10, `Shift+Alt+F6`, and `Ctrl+Alt` with F1 to F12
    ([windows](https://gitlab.gnome.org/GNOME/gsettings-desktop-schemas/-/blob/master/schemas/org.gnome.desktop.wm.keybindings.gschema.xml.in),
    [Wayland](https://gitlab.gnome.org/GNOME/mutter/-/blob/main/data/org.gnome.mutter.wayland.gschema.xml.in)).
  - [macOS](https://support.apple.com/en-us/102650): `Control` with F2 to F8, `Control+Shift+F6` and
    `Option+Command+F5`.
  - [Windows](https://support.microsoft.com/en-us/windows/keyboard-shortcuts-in-windows-dcc61a57-8ff0-cffe-9796-cb9706c75eec)
    names no key with `Ctrl+Shift` and F5 to F8.
  - So the size of a panel changes with `Ctrl+Shift`, or `Command+Shift`, and F5 to F8. A person
    can give these keys to something else, and other desktops were not looked at.
- Keys to run and stop a game, read on 2027-01-02:
  - [Godot](https://github.com/godotengine/godot/blob/master/editor/run/editor_run_bar.cpp): F5 and F8, and on macOS
    `Command+B` and `Command+.`. There `Command+R` runs only the open scene.
  - [Unity 2018.3](https://docs.unity3d.com/2018.3/Documentation/Manual/UnityHotkeys.html): `Ctrl+P`, or `Command+P`. The newer
    manual has no list of them.
  - [RustRover](https://resources.jetbrains.com/storage/products/rustrover/docs/RustRoverKeymapReferenceCard.pdf):
    `Shift+F10` and `Ctrl+F2`, and on macOS `Control+R` and `Command+F2`.
  - [Apple](https://developer.apple.com/design/human-interface-guidelines/keyboards) has `Command+.` for "Cancel an
    operation", `Command+B` for bold and `Command+P` for printing. It names nothing for `Command+R`, and asks for Command
    as the main key.
  - So ours are F5 and F8, and on macOS `Command+R` and `Command+.`. Programs in a terminal use F5 and F8 too.

### Messages and pictures between processes

Read on 2026-12-30 on crates.io, docs.rs and in the source of each version, for `wrensmith_link`.
[ADR 0037](adr/0037-pictures-without-shared-memory.md) has the measurements.

| Crate | Version | Licence | What it does for us, and who keeps it | What replacing it costs |
| --- | --- | --- | --- | --- |
| [`rmp-serde`](https://docs.rs/rmp-serde/1.3.1/rmp_serde/) | 1.3.1 | MIT | Writes and reads the messages as MessagePack, with a limit for depth. Kornel Lesiński and Evgeny Safronov, last release December 2025 | One file, and a new version of the protocol |
| [`semver`](https://docs.rs/semver/1.0.28/semver/) | 1.0.28 | MIT or Apache-2.0 | Versions of the app, the engine and Bevy. David Tolnay | Some lines |
| [`rustix`](https://docs.rs/rustix/1.1.7/rustix/net/sockopt/) | 1.1.7 | Apache-2.0 or MIT | How much a Unix socket holds, which the standard library cannot set. The Bytecode Alliance | Two lines |
| [`interprocess`](https://docs.rs/interprocess/2.4.11/interprocess/os/windows/named_pipe/) | 2.4.11 | 0BSD or Apache-2.0 | Named pipes, on Windows only | One file |
| [`dhat`](https://docs.rs/dhat/0.3.3/dhat/) | 0.3.3 | MIT or Apache-2.0 | Counts memory in one test. Nicholas Nethercote. Last release February 2024, and it is in no program of ours | One test |

- The standard library has Unix sockets, with time limits and a way to end a wait. So
  `interprocess` is not needed there.
  <https://doc.rust-lang.org/std/os/unix/net/struct.UnixStream.html>
- macOS gives a Unix socket 8 KiB of room, which is far too little for pictures. `sysctl
  net.local.stream.sendspace` shows it. Linux counts only the room of the sender, and says that
  portable programs should not trust the rights of a socket file. The folder protects it.
  <https://man7.org/linux/man-pages/man7/unix.7.html>
- A named pipe keeps its data in memory of the system that cannot be swapped out, and grows when
  a write is larger than its buffer. So we write pieces of 1 MiB. Without rights of its own, a
  pipe can be read by everyone on the computer.
  <https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-createnamedpipea>
- `interprocess` opens pipes in overlapped mode, so one thread can read while another writes.
  Nothing in it ends a read of another thread. So both sides say goodbye, and the engine closes
  first.
- When every instance of a named pipe is taken, `CreateFile` says that the pipe is busy, also
  when nobody will make a new one. `connect_by_path` of `interprocess` then waits without a limit,
  so we use the way with one. `PIPE_NOWAIT` is only there for old programs, and we use it for the
  greeting alone, because nothing else in the library limits a read.
  <https://learn.microsoft.com/en-us/windows/win32/ipc/named-pipe-client>
  <https://learn.microsoft.com/en-us/windows/win32/api/namedpipeapi/nf-namedpipeapi-setnamedpipehandlestate>
- The standard library does not say whether an `Instant` counts sleep. On Windows it does, because
  the counter below it does. <https://doc.rust-lang.org/std/time/struct.Instant.html>
  <https://learn.microsoft.com/en-us/windows/win32/sysinfo/acquiring-high-resolution-time-stamps>
- `Condvar::wait_timeout` of Rust 1.101 ends at a step of the clock on Windows.
  `std::thread::sleep` uses `CreateWaitableTimerExW` with
  `CREATE_WAITABLE_TIMER_HIGH_RESOLUTION` there, which is for waits of a few milliseconds and
  exists since Windows 10 1803. winit 0.30.13 uses the same timer for its loop, Bevy 0.20.1 calls
  `sleep` in `ScheduleRunnerPlugin`, and GPUI 0.3.0 raises the steps with `timeBeginPeriod`. That
  call counts for one process since Windows 10 2004, can keep the processor from saving power, and
  promises nothing on Windows 11 for a program with a hidden window. We use `sleep`, in a thread
  that wakes the engine. `polling` 3.12.0 can end a wait early, and counts in whole
  milliseconds of the same clock. Read in the source of each version.
  <https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-createwaitabletimerexw>
  <https://learn.microsoft.com/en-us/windows/win32/api/timeapi/nf-timeapi-timebeginperiod>
- Shared memory is `memfd_create` on Linux, `shm_open` on macOS and `CreateFileMapping` on
  Windows. On Linux the other process can shorten it, which ends the reader with `SIGBUS`, unless
  the memory is sealed. <https://man7.org/linux/man-pages/man2/memfd_create.2.html>,
  <https://learn.microsoft.com/en-us/windows/win32/memory/creating-named-shared-memory>
- `memmap2` marks every way to map a file `unsafe`, because another process can change it.
  <https://docs.rs/memmap2/0.9.12/memmap2/struct.MmapOptions.html>
- `BufferView` of wgpu 30.0.2, which Bevy 0.20.1 uses, is `AsRef<[u8]>` and `Send`, so the engine hands the memory of the
  graphics card to the thread that sends. <https://docs.rs/wgpu/30.0.2/wgpu/struct.BufferView.html>
- GPUI 0.3.0 tells which sign a key has, and not where the key is. On a French keyboard the keys
  W, A, S and D are at other places, and a game cannot know that.
- `subtle` would compare the token. Our own three lines do it, because only programs of the same
  user can try, and a wrong one loses its connection.

## Interface frameworks

- GPUI 0.3.0 was published on 9 December 2026 under Apache-2.0. Its source has
  accessibility support through AccessKit. Its `surface` element takes external
  frames on macOS and iOS only. <https://crates.io/crates/gpui>
- GPUI Kit's accessibility guide says that a test without a window reads only what GPUI offers to
  the system. What a screen reader says has to be tried on each system.
  <https://gpui-kit.com/docs/accessibility/>, read on 29 December 2026.
- `gpui-fps` shows the time of each frame, the slowest 5 percent, processor, graphics card and
  memory over a window. A rate of 120 is a budget of 8.33 ms for a frame, and says nothing about
  a window at rest. Its numbers count in a release build only, and leave out what the graphics
  card and the screen still have to do. <https://gpui-kit.com/docs/fps/>, read on 29 December 2026.
- The work of our main window for one input, measured on 2026-12-30 with a release build on macOS 27
  with an Apple M5 Pro, while other programs kept the processor busy. Three runs at a load of
  23 to 28 (`uptime`, over one minute), in a window of 1440 by 900 without a screen, with small panels made
  for the measurement. A key in the command palette took 3.3 to 4.6 ms in the middle, 4.9 to 7.6 ms
  for 99 of 100 keys, and 10.0 ms at most. A step of an edge took 1.6 to 1.8 ms, 2.8 ms for 99 of
  100 steps, and 3.1 ms at most. An earlier run at a load of 60 to 117 had 61.6 ms for 99 of 100
  steps of an edge, so a number without its load says little. The test
  tools of GPUI Kit draw about four frames for each key, so one frame costs less. The graphics card
  and the screen are not in it. Try it with
  `cargo run -p wrensmith --release --example pictures -- --speed`.
- The `driver` of GPUI Kit 1.2.0 worked with our real window on macOS while the screen was locked,
  on 2026-12-30. <https://gpui-kit.com/docs/driver/>
- In the background the driver sends no news that a field lost the focus. GPUI 0.3.0 gives a window that is not active an
  empty path of the focus (`Window::draw` in `window.rs`). So a script presses Enter in a field, and leaving a field needs
  a test with a window that is active. Seen on 2027-01-01.
- The `gpui-kit` 1.2.0 crate is the one apps depend on. It pins GPUI 0.3.0.
  <https://crates.io/crates/gpui-kit>
- GPUI's source has `set_menus`, `set_dock_menu` and `add_recent_document` for
  system menus. GPUI Kit has `app_menu_bar` for a menu bar inside the window.
  Neither has been tested on Linux yet.
- GPUI Kit's `gpui-component` 1.2.0 is under Apache-2.0 and has docking, trees,
  tables, diffs and a command palette. <https://github.com/longbridge/gpui-kit>
- Small experiments show Bevy inside GPUI by copying frames through main memory
  or by using a changed GPUI. None is widely used.
  <https://github.com/r4ai/bevy-gpui>, <https://crates.io/crates/gpui_interop>
- Jackdaw's game runs without a window and sends frames to the editor over a
  local channel (`jackdaw_pie_protocol`). No such mode was found for the editor
  itself.

## Code editing

Read on 29 December 2026.

- Zed's `editor`, `language`, `project`, `lsp`, `multi_buffer`, `rope` and `text`
  crates say `GPL-3.0-or-later` in their `Cargo.toml`.
  <https://github.com/zed-industries/zed/tree/main/crates>
- GPUI Kit's `gpui-component` 1.2.0 has an `Editor` under Apache-2.0. Its source has
  providers for completion, hover, definitions, rename, signature help, inlay hints,
  semantic tokens and code actions. We read the source and did not run it yet.
  <https://github.com/longbridge/gpui-kit/tree/main/examples/editor>
- `rust-analyzer` is under MIT or Apache-2.0, and is a component of `rustup`.
  <https://github.com/rust-lang/rust-analyzer>

## Game editors

Read on 29 December 2026.

- Unreal Editor: toolbar, viewport, Outliner, Details panel, Content Browser and
  modes such as Landscape and Animation.
  <https://dev.epicgames.com/documentation/en-us/unreal-engine/unreal-editor-interface>
- Unity 6: Hierarchy, Scene view, Inspector, Project window, Game view and Console.
  <https://docs.unity.com/en-us/engine/6000.0/manual/unity-editor/editor-windows-views-reference>
- Godot 4: Scene, FileSystem and Inspector docks, a viewport toolbar, and a bottom
  panel for the debugger, animation and audio. Changes made in its Game view are not
  saved when the game stops.
  <https://docs.godotengine.org/en/stable/getting_started/introduction/first_look_at_the_editor.html>
- Roblox Studio: Explorer, Properties, Output and Toolbox, with the Assistant as a
  chat panel. It adds scripts to the selected object.
  <https://create.roblox.com/docs/assistant/guide>
- Checked for the [comparison](comparison.md), by finding the manual page of each area:
  Godot's manual has pages on [input](https://docs.godotengine.org/en/stable/tutorials/inputs/index.html),
  [physics](https://docs.godotengine.org/en/stable/tutorials/physics/index.html),
  [navigation](https://docs.godotengine.org/en/stable/tutorials/navigation/index.html),
  [languages](https://docs.godotengine.org/en/stable/tutorials/i18n/index.html),
  [saved games](https://docs.godotengine.org/en/stable/tutorials/io/saving_games.html),
  [networking](https://docs.godotengine.org/en/stable/tutorials/networking/index.html) and
  [version control](https://docs.godotengine.org/en/stable/tutorials/best_practices/version_control_systems.html).
  Unity 6.7's manual has pages on
  [input](https://docs.unity3d.com/6000.7/Documentation/Manual/Input.html),
  [physics](https://docs.unity3d.com/6000.7/Documentation/Manual/PhysicsSection.html),
  [prefabs](https://docs.unity3d.com/6000.7/Documentation/Manual/Prefabs.html),
  [undo history](https://docs.unity3d.com/6000.7/Documentation/Manual/UndoWindow.html),
  [multiplayer](https://docs.unity3d.com/6000.7/Documentation/Manual/multiplayer.html) and
  [version control](https://docs.unity3d.com/6000.7/Documentation/Manual/VersionControl.html).
  Unreal has [Enhanced Input](https://dev.epicgames.com/documentation/en-us/unreal-engine/enhanced-input-in-unreal-engine).
- Godot's [feature list](https://docs.godotengine.org/en/stable/about/list_of_features.html)
  also names a ruler, snapping to corners, offline help, live scene editing and running
  several copies of the game. The first three became requirements.
- The other cells of the comparison come from general knowledge and still need a source.
- Not read: Unity's AI assistant, and the material, animation and terrain editors of
  these engines.

- Undo and earlier states, read on 30 December 2026:
  - Godot: [a list for each scene, and one for everything else](https://docs.godotengine.org/en/stable/classes/class_editorundoredomanager.html).
  - Unity: [undo history](https://docs.unity3d.com/6000.3/Documentation/Manual/UndoWindow.html). Its AI assistant
    records a [checkpoint](https://docs.unity3d.com/Packages/com.unity.ai.assistant@1.6/manual/checkpoints.html) at
    each message, [with Git and outside the project](https://docs.unity3d.com/Packages/com.unity.ai.assistant@1.7/manual/checkpoints-reference.html).
    Unity Spark lets a person [add one with a name](https://docs.unity.com/en-us/unity-spark/create/undo-restore/about-undo-restore).
  - Unreal: [the undo buffer](https://dev.epicgames.com/documentation/en-us/unreal-engine/API/Editor/UnrealEd/UTransBuffer),
    and the [Recovery Hub](https://dev.epicgames.com/documentation/en-us/unreal-engine/recovery-hub-in-unreal-engine),
    a plugin that is off by default.
  - AI tools: [Claude Code](https://code.claude.com/docs/en/checkpointing) follows the files that its own tools edit,
    and not those that only a command changed. [Cursor](https://cursor.com/docs/agent/overview) and
    [Gemini CLI](https://github.com/google-gemini/gemini-cli/blob/main/docs/cli/checkpointing.md) have checkpoints too.

## Where other editors put their tools

Read on 29 December 2026, for [ADR 0033](adr/0033-open-what-you-change.md).

- Unreal: a Modes menu in the toolbar of the level holds Select, Landscape and others.
  <https://dev.epicgames.com/documentation/en-us/unreal-engine/level-editor-modes-in-unreal-engine>
  A double-click on a material in the Content Browser opens the Material Editor.
  <https://dev.epicgames.com/documentation/en-us/unreal-engine/unreal-engine-material-editor-user-guide>
- Unity 6: animation has its own window, opened from the Window menu.
  <https://docs.unity.com/en-us/engine/6000.0/manual/animation-section/animation-mecanim/animation-clips/animation-editor-guide/animeditor-using-animation-editor>
  The Audio Mixer has its own window too.
  <https://docs.unity.com/en-us/engine/6000.0/manual/audio/mixer/mixer>
- Godot: five main screens at the top, and animation and audio in the bottom panel.
  <https://docs.godotengine.org/en/stable/getting_started/introduction/first_look_at_the_editor.html>
- Roblox Studio: the Terrain Editor opens from the Home tab or the Window menu.
  <https://create.roblox.com/docs/studio/terrain-editor>
- Nielsen Norman Group on mistakes in the design of applications: a menu named "More" gives
  little idea of what is inside.
  <https://www.nngroup.com/articles/top-10-application-design-mistakes/>

Read on 1 January 2027, for the places at the left and the project and branch at the top
([#451](https://github.com/Vernum-Projecten/wrensmith/issues/451)):

- Renzora, another editor made with Bevy, at `a5f4e40c`. It has five places: Scene, Scripting, Animation,
  Materials and Particles. Blueprints, Debug and UI were places too, and are taken out of older saved layouts. The
  menus of a game went into the scene.
  <https://github.com/renzora/engine/blob/a5f4e40c/crates/renzora_shell/src/dock.rs>
  Its code says that a document that you open brings its place, and that a place brings back the document that you
  had open there last. That memory ends with the session.
  <https://github.com/renzora/engine/blob/a5f4e40c/crates/renzora_shell/src/documents.rs>
- RustRover 2026.3: the top of the window has the project and then the Git branch. The project switches to a recent
  one, makes a new one or opens one. The branch switches, updates, commits and pushes, and took the place of the one
  at the bottom. The same page still names a branch in the bar at the bottom. The bars at the sides have icons.
  <https://www.jetbrains.com/help/rust/guided-tour-around-the-user-interface.html>
- IntelliJ IDEA: a right-click on a bar at the side has "Show Tool Window Names". The page does not say whether the
  names show from the start, and we found no such page for RustRover.
  <https://www.jetbrains.com/help/idea/tool-windows.html>

How other engines name the making of a finished game, read on 1 January 2027:

- Godot: "Export", with the buttons "Export Project" and "Export All".
  <https://docs.godotengine.org/en/stable/tutorials/export/exporting_projects.html>
- Unity 6: "Build", in the window Build Profiles of the File menu.
  <https://docs.unity3d.com/6000.1/Documentation/Manual/build-profiles-reference.html>
- Unreal Engine: "Package Project", in the menu Platforms.
  <https://dev.epicgames.com/documentation/en-us/unreal-engine/packaging-your-project>
- GameMaker: "Create Executable". <https://manual.gamemaker.io/monthly/en/Introduction/Compiling.htm>

How an AI tool says that it waits for the person, read on 1 January 2027:

- Claude Code: the hook `Notification` with kinds such as `permission_prompt`, `idle_prompt` and `elicitation_dialog`, and the
  hook `PermissionRequest`. <https://code.claude.com/docs/en/hooks>
  It also tells a terminal with "OSC 7501" whether a session works, waits or is done, without a setting. We found no
  description of that protocol itself. <https://code.claude.com/docs/en/terminal-config>
- Codex: the hook `PermissionRequest`. <https://learn.chatgpt.com/docs/hooks>
  Its screen can send OSC 9 or the bell for `approval-requested` and `agent-turn-complete`. A setting says whether it does
  that always or only without the focus.
  <https://learn.chatgpt.com/docs/config-file/config-advanced>
- Antigravity: no hook for waiting. `Stop` says that it ended. <https://antigravity.google/docs/hooks>
  The setting `notifications` rings the bell when it needs an approval or an answer, or ends its turn. It is off at first.
  <https://antigravity.google/docs/cli/settings>

What a wrong click after a long selection costs, read on 2 January 2027 for
[#95](https://github.com/Vernum-Projecten/wrensmith/issues/95):

- Blender: selecting is a step of undo. The commands that select in the 3D view have the flag `OPTYPE_UNDO`.
  <https://github.com/blender/blender/blob/main/source/blender/editors/space_view3d/view3d_select.cc>
  The manual could not be read by an automated client.
- Unity 6: the editor keeps the last 50 selections, with "Previous Selection" and "Next Selection" in the Edit menu, for
  when "you accidentally change your selection". The page does not say whether undo brings one back too.
  <https://docs.unity.com/en-us/engine/6000.7/manual/unity-editor/editor-navigating-managing/selection-history>
- Godot: undo does not bring a selection back. An open proposal asks for it, as in Blender.
  <https://redirect.github.com/godotengine/godot-proposals/issues/15555>

### The sides of a 3D view, and its camera with the keyboard

Read on 2027-01-02, for #434.

- **Blender** has the sides on the number pad: 1 is Front, 3 is Right and 7 is Top, and with Ctrl they are Back, Left and
  Bottom. 5 switches between perspective and straight. 2, 4, 6 and 8 turn the view, and with Ctrl they slide it. The accent grave key opens
  a menu, which a setting makes the one with the sides. Plus and minus of the number pad come nearer and go farther. From the list of keys in Blender's own source, at commit 20b33f5260 of 2026-12-28:
  <https://github.com/blender/blender/blob/20b33f5260891b4c8641cb03f9d231bff1472328/scripts/presets/keyconfig/keymap_data/blender_default.py>
  The repository calls itself the official mirror. Blender's manual answered 403, so nothing here is from there.
- **Godot 4.6** has the same keys: Num 7, Num 1 and Num 3, the side behind with Alt (Option on a Mac), and Num 5 to
  switch. The page says that this part can be out of date. `F` looks at the selection, and `PgDown` puts it on the floor.
  <https://docs.godotengine.org/en/4.6/tutorials/editor/default_key_mapping.html>
  A mark at the top right turns the view, and a click on one of its circles chooses a side. The wheel during a flight
  changes the speed and keeps it. <https://docs.godotengine.org/en/4.6/tutorials/3d/introduction_to_3d.html>
- **Unreal Engine** has Alt+J for Top, Alt+H for Front, Alt+K for Left and Alt+G for Perspective, and with Shift the
  side behind. The page is the one of its editor for meshes:
  <https://dev.epicgames.com/documentation/unreal-engine/static-mesh-editor-ui-in-unreal-engine>
  The page about the view of a level names no keys for the sides. There the camera moves with W, A, S, D, the arrows or the number pad
  while the right button is down: <https://dev.epicgames.com/documentation/en-us/unreal-engine/viewport-controls-in-unreal-engine>
  The toolbar has a menu for the speed of the camera, and the wheel changes it while a button is down:
  <https://dev.epicgames.com/documentation/unreal-engine/viewport-toolbar>
- **Unity 6.6** moves the camera with the arrows alone: up and down go forward and back, left and right go sideways, and
  Shift is faster. The wheel during a flight changes its speed. The page names no keys for the sides.
  <https://docs.unity.com/en-us/engine/6000.6/manual/unity-editor/editor-windows-views-reference/using-the-scene-view/scene-view-navigation>
- **Bevy 0.20.1:** `FreeCamera` turns to an axis with `axis_top`, `axis_right` and `axis_front`, which are Numpad7, Numpad3
  and Numpad1, and with the left Ctrl to the other side. It keeps the depth and only turns. Our engine has these keys on
  F33, because the app asks for the sides itself (`gaze/fly.rs`). `scroll_factor` changes the speed with the wheel.
  Read in the source of `bevy_camera_controller` 0.20.1, `src/free_camera.rs`. `bevy_camera_controller`, `bevy_gizmos` and
  `bevy_dev_tools` 0.20.1 have no mark of the axes that a person can click.
- **GPUI 0.3.0** gives the keys of the number pad the names of the row above the letters, such as `7`. On Linux without
  Num Lock they are called `end` or `left`, like the other keys, and `+` and `-` are always `add` and `subtract` there. Read in `gpui_platform_linux` 0.3.0, `src/linux/platform.rs`. On
  Windows the name comes from `MapVirtualKeyW`, in `gpui_platform_windows` 0.3.0, `src/keyboard.rs`. Nobody pressed them
  on Windows or Linux yet.

## Values that Bevy offers

Asked on 29 December 2026 from Bevy 0.20.1 with a small program that starts Bevy without a
window and prints every registered type.

- 316 readable types are components. 45 of them are resources, which Bevy 0.20 stores as
  components.
- The 271 others have 508 fields. 414 have a text that says what they do, and 446 have a start
  value.
- 10 of the 271 cannot be changed in place, such as `ChildOf`. A change replaces them.
- `Camera3d` brings 20 components along and `Camera2d` 17. Two of the 20 and one of the 17 are not readable.
- `StandardMaterial` has 41 values and is no component. It is an asset.
- Asked again on 31 December 2026, with 150 of the 177 features of Bevy in place of 77: 363 readable
  components and 49 resources. 219 public components and 302 public resources are not in the list of Bevy. The
  27 features that are left out have a reason in `data/bevy/features.toml`.
- `bevy_feathers` says about itself that it is for "building editors and inspectors", and that it is
  "deliberately not intended for" the interface of a game. Its controls are made with `spawn_scene`, and
  not as components that a person adds. <https://docs.rs/bevy_feathers/0.20.1/bevy_feathers/>
- `dlss` cannot be built without the SDK of NVIDIA. It works with an RTX card and Vulkan on Windows and Linux,
  and Bevy stops at the start when no `DlssProjectId` is there. Read in `bevy_anti_alias`, `dlss/mod.rs`.
- `Exposure`, `CameraRenderGraph` and `CameraMainTextureUsages` are marked `opaque`, so
  their parts cannot be read by reflection.
- A `.bsn` file has no form for a list of values, and 15 of the 271 hold one. On `main` at
  [`dcba42879`](https://github.com/bevyengine/bevy/blob/dcba42879860faf8513a4b53c1cc2b8b04567c04/crates/bevy_bsn/src/types.rs)
  a value is a number, yes or no, a text or a type with its values (read on 1 January 2027).
- The help texts (`reflect_documentation`) make a release build of our engine 0.6 MB larger: 83,920,464 and
  84,515,504 bytes, measured on macOS on 1 January 2027.
- From the source: `Atmosphere`, `SunDisk` and `EditableText` have no reflection.
- `DynamicWorld` can hold resources (`bevy_world_serialization`, `dynamic_world.rs`). Whether a
  `.bsn` file can was not checked.

## How Bevy changes

Read on 29 December 2026, for [ADR 0036](adr/0036-follow-bevy.md). The comparison of 0.19.1 with
0.20.1 was run with our tool.

- Releases: 0.17 on 30 September 2025, 0.18 on 13 January, 0.19 on 19 June and 0.20 on
  8 October 2026. The first test version came 18 to 37 days before.
  <https://crates.io/api/v1/crates/bevy/versions> and
  <https://bevy.org/learn/contribute/project-information/release-process/>
- A guide for each breaking change is written in `_release-content/migration-guides` before the
  release. The `bevy` package on crates.io holds them: 75 files for 0.20.1.
- `.bsn` files cannot be loaded in 0.20.1 (`bevy_scene`, `lib.rs`, line 852). A `DynamicWorld`
  file has no version. An unknown type or value is an error for the whole file
  (`bevy_reflect`, `serde/de/registrations.rs` and `struct_utils.rs`).
- `registry.schema` of the Bevy Remote Protocol lists types and values, without start values and
  texts. The version being made adds start values.
- `#[reflect(@...)]` can carry a unit or a name. No component of Bevy uses it.
- Some public components and resources that are not in the list of Bevy are in
  ours, such as `AudioPlayer`, `LensDistortion`, `Atmosphere` and `ListBox`. We read some as they
  are and write the fields of the others.
- From 0.19.1 to 0.20.1: 143 changes that can break a project. 22 types and 13 choices are gone or
  have a new name, 22 values have another type, 21 start values are different, and 59 times a part
  no longer brings another one along. The other 6 are of rarer kinds. There are 29 new listed
  components and resources, and 26 new values. To repeat this, set the version in
  `tools/bevy-values/Cargo.toml` to 0.19.1, run `save`, set it back and run `compare`.
- Unity keeps old names of values with
  [`FormerlySerializedAs`](https://docs.unity.com/en-us/engine/current/script-reference/unityengine/serialization/formerlyserializedasattribute).
  Unreal has [Core Redirects](https://dev.epicgames.com/documentation/en-us/unreal-engine/core-redirects-in-unreal-engine)
  and advises to
  [open a copy](https://dev.epicgames.com/documentation/unreal-engine/updating-projects-to-newer-versions-of-unreal-engine).

## 2D and 3D in other engines and in Bevy

Read on 29 December 2026, for [ADR 0034](adr/0034-2d-and-3d.md).

- Unity 6: "When you create a new project, you choose either 2D or 3D mode", and you can swap at
  any time. The mode sets how pictures are imported, how the Scene view opens and which light
  starts in a scene.
  <https://docs.unity.com/en-us/engine/6000.0/manual/get-started/first-time-user/2dor3d> and
  <https://docs.unity.com/en-us/engine/6000.0/manual/get-started/project-configuration/2dand3dmode-settings>
- Godot: 2D and 3D are two of the five main screens.
  <https://docs.godotengine.org/en/stable/getting_started/introduction/first_look_at_the_editor.html>
  A viewport can show 3D inside a 2D game, and 2D inside a 3D game.
  <https://docs.godotengine.org/en/stable/tutorials/rendering/viewports.html>
- Unreal has an add-on for 2D, Paper 2D. Its page could not be read.
- Bevy 0.20.1, from its source: the default features hold `2d` and `3d`. `Sprite` is queued only
  in the `Transparent2d` phase of a `Camera2d` (`bevy_sprite_render`, `render/mod.rs`). A camera
  with a higher `order` draws over the others (`bevy_camera`, `camera.rs`). The transform handles
  use a `Camera3d` of their own (`bevy_gizmos_render`, `transform_gizmo_render.rs`). There is a
  `TilemapChunk`, a `TextureAtlas` and a `Text2d`.
- `avian2d` 0.8.0 supports Bevy 0.20 (crates.io). It was not run.

## Git in the app

Read on 29 December 2026, for [ADR 0035](adr/0035-git-in-the-app.md). Nothing was run.

- RustRover and IntelliJ have a list of commits with lines and filters, getting a project from
  GitHub, commits of parts of a file, stash, who changed a line, three columns for a conflict,
  worktrees and pull requests. <https://www.jetbrains.com/help/idea/log-tab.html> and
  <https://www.jetbrains.com/help/rust/set-up-a-git-repository.html>
- Unity 6 names its own version control and Perforce.
  <https://docs.unity.com/en-us/engine/6000.0/manual/get-started/project-configuration/version-control>
  Godot has an official add-on for Git. <https://github.com/godotengine/godot-git-plugin>
  Unreal has Perforce and SVN by default.
  <https://dev.epicgames.com/documentation/en-us/unreal-engine/source-control-in-unreal-engine>
- `gix` 0.91.0 lists push as missing.
  <https://github.com/GitoxideLabs/gitoxide/blob/main/crate-status.md> `git2` 0.22.0 can push.
  It holds libgit2, which is GPL-2.0 with a linking exception.
  <https://github.com/libgit2/libgit2/blob/main/COPYING>
- Git 2.98.0 has output for programs: `git log` with `%H`, `%P` and `%D`
  (<https://git-scm.com/docs/git-log>), `git status --porcelain=v2 -z`
  (<https://git-scm.com/docs/git-status>), `git blame --porcelain`
  (<https://git-scm.com/docs/git-blame>), and `git merge-tree --write-tree`, which touches no
  files (<https://git-scm.com/docs/git-merge-tree>).
- Git says that it is not safe to run it inside a project you do not trust, because its settings
  and hooks can start programs. <https://git-scm.com/docs/git#_security>
- `gh` 2.108.0 and `glab` 1.141.0 are MIT and run on the three systems. Both sign in through
  the browser and can hand the sign-in to Git.
  <https://cli.github.com/manual/gh_auth_login> and <https://docs.gitlab.com/cli/auth/login/>
  All projects a person can reach come from `GET /user/repos`.
  <https://docs.github.com/en/rest/repos/repos>
- GitHub warns about files above 50 MiB and refuses files above 100 MiB.
  <https://docs.github.com/en/repositories/working-with-files/managing-large-files/about-large-files-on-github>
- Git LFS 3.8.1 is MIT and can lock files. Whether GitHub supports the locks was not found.
- GPUI Kit 1.2.0 has `Diff` with conflicts, `Tree`, `DataTable` and `VirtualList`, and the Git
  icons of Lucide in `gpui-kit-assets`. It has no list of commits with lines.
- GitHub's own icons, Octicons, are MIT, but its logo has separate rules, with permission and no
  change of colour. <https://brand.github.com/foundations/logo> The rules of GitLab could not be
  read.

### What Git does, tried out

Read in the documentation of [Git 2.98.0](https://github.com/git/git/tree/v2.98.0/Documentation) and tried
on 30 December 2026 on macOS, with Git 2.54.0 of Apple and with 2.34.1 that we built.

- The oldest Git on a system that we support, read on 2026-12-31: the source of Apple has
  [2.39.5](https://github.com/apple-oss-distributions/Git/blob/Git-154/src/git/GIT-VERSION-GEN) from October 2024
  and 2.50.1 from September 2025, and Ubuntu 24.04 has [2.43.0](https://launchpad.net/ubuntu/noble/+source/git).
- `status --porcelain=v2 -z` keeps its form for programs, and `GIT_OPTIONAL_LOCKS=0` keeps it from writing the
  index. <https://git-scm.com/docs/git-status> and <https://git-scm.com/docs/git>
- A repository inside the project with `core.fsmonitor` had its program started by `status`, `diff-index -p`,
  `switch` without `--quiet`, `add -A`, a `commit` with nothing in it, and `rebase` of 2.34.1. It was not
  started by `update-index --stdin`, `reset -- path` and `restore`.
- `diff.ignoreSubmodules=dirty` stops all of these but `add -A`. `ignore = none` in `.gitmodules` is stronger than
  that setting: `git merge` runs `git stash create`, which then enters the submodule. Only
  `submodule.<name>.ignore` on the command line is stronger again.
  <https://git-scm.com/docs/gitmodules>
- `--config-env` takes a setting whose name has a `=`. Git 2.34.1 has it too.
- `switch --no-overwrite-ignore` and a merge that only goes forward refuse to write over an ignored file. A
  real merge and a rebase write over it all the same. <https://git-scm.com/docs/git-merge>
- `user.useConfigOnly=true` ends a commit without a name with code 128. Without it Git takes the name of the
  computer. <https://git-scm.com/docs/git-config#Documentation/git-config.txt-useruseConfigOnly>
- `GIT_TRACE2_EVENT` names each hook with its code. <https://git-scm.com/docs/api-trace2>
- `push --porcelain` has one line for each branch, with a sign for refused. A hook here that says no gives no
  line. <https://git-scm.com/docs/git-push#_output>
- `GIT_REFLOG_ACTION` names the entry of a commit in the log of `HEAD`. The entry has the commit before, which
  Git compares under its lock. <https://git-scm.com/docs/git-update-ref#_logging_updates>
- `checkout-index` without `--force` writes over nothing, and `--prefix` writes into another folder.
  <https://git-scm.com/docs/git-checkout-index>
- Git compares a file again when it is not older than the index, so a copy of an index needs the time of the
  original. <https://git-scm.com/docs/racy-git>
- `SSH_ASKPASS_REQUIRE=force` makes SSH ask through a program also when there is a terminal. OpenSSH has it
  since 8.4. <https://man.openbsd.org/ssh.1#SSH_ASKPASS_REQUIRE> An older one asks that way when it has no
  terminal, which is so in the app.
- A repository with 20,000 files, on a Mac under heavy load, with a release build: 60 ms for the state without a
  change, 195 ms with 200 changed and 5,000 new files, 1.1 s to commit one part of a file, 2.6 s to commit 5,199
  files. 501 branches here and 501 on a server were listed in 0.3 s.

## Libraries for games

Read on crates.io on 29 December 2026. None has been run.

| Crate | Version | Licence | Supports Bevy 0.20 |
| --- | --- | --- | --- |
| `avian3d` | 0.8.0 | MIT or Apache-2.0 | Yes, 316,000 recent downloads |
| `bevy_rapier3d` | 0.37.0 | Apache-2.0 | Yes, 86,000 recent downloads |
| `bevy_enhanced_input` | 0.27.2 | MIT or Apache-2.0 | Yes |
| `leafwing-input-manager` | 0.22.0 | MIT or Apache-2.0 | Yes |
| `bevy_rerecast` | 0.6.1 | MIT or Apache-2.0 | Yes |
| `bevy_landmass` | 0.13.0 | MIT or Apache-2.0 | Yes |
| `vleue_navigator` | 0.17.0 | MIT or Apache-2.0 | Yes |
| `bevy_hanabi` | 0.20.0 | MIT or Apache-2.0 | Yes |
| `bevy_seedling` | 0.9.0 | MIT or Apache-2.0 | Yes |
| `bevy_kira_audio` | 0.27.1 | MIT or Apache-2.0 | Yes |
| `moonshine-save` | 0.8.0 | MIT | Yes |
| `bevy_fluent` | 0.16.0 | MIT or Apache-2.0 | Yes |
| `big-brain`, `bevy_behave`, `oxidized_navigation` | | | No |

## Working together

Read on 29 December 2026, mostly through search summaries of the pages below.

- Unreal's Multi-User Editing has a server on one computer, for a local or private
  network. Epic does not support it over the open internet. Changes stay in the session
  until someone keeps them.
  <https://dev.epicgames.com/documentation/en-us/unreal-engine/multi-user-editing-overview-for-unreal-engine>
- Scene Fusion for Unity has a host and locks what someone selects. Its page lists
  Unity 2021.3 and 2022.3. <https://assetstore.unity.com/packages/slug/285234>
- Godot has young add-ons, such as GodotWithU for a local or private network.
  <https://godotengine.org/asset-library/asset/4870>
- JetBrains ends Code With Me and turns its public relays off in the first quarter of 2027.
  It says demand "peaked during the pandemic and has since shifted".
  <https://blog.jetbrains.com/platform/2026/03/sunsetting-code-with-me/>
- `iroh` 1.7.0 (MIT or Apache-2.0) connects computers directly over QUIC, and uses a relay
  when that fails. By default these are relays of the company number 0, and
  `iroh-relay` is the program to run one yourself. Not run by us.
  <https://docs.rs/iroh/latest/iroh/>

### Joining two changes of one scene

Read on 2 January 2027.

- **Git** joins a text from three versions, and sees a conflict where both changed a common piece of lines. It knows nothing
  of what the lines mean. <https://git-scm.com/docs/git-merge-file>
- **Unity** has Smart Merge, a tool that joins scene and prefab files "in a semantically correct way". Its modes are off,
  before the merge and ask, and ask is the default.
  <https://docs.unity3d.com/6000.1/Documentation/Manual/SmartMerge.html>
- **Godot** says "Files have been modified outside Godot", and offers "Reload from disk" and "Ignore external changes".
  It joins nothing. (`editor/editor_node.cpp` of the main branch at b729a56c899680fdc5093270d727c5c8f31479a9)
- **Unreal** can keep each actor in a file of its own, which "reduces overlap between users". We found no official page about
  joining two versions of a level.
  <https://dev.epicgames.com/documentation/en-us/unreal-engine/one-file-per-actor-in-unreal-engine>

## Agent-first apps

- Cursor 3 of 2 April 2026 added an Agents Window that runs many agents at once. The
  editor stays available beside it. <https://cursor.com/changelog/3-0>. Some users
  object to losing the editor as the centre.
  <https://infoq.com/news/2026/04/cursor-3-agent-first-interface/>
- Antigravity 2.0 of 19 May 2026 is a desktop app apart from the Antigravity IDE.
  <https://antigravity.google/blog/introducing-google-antigravity-2>
- Unity, Unreal and Roblox each have some form of agent support, and several
  research benchmarks test agents on running games. This comes from one search and
  was not looked at closely.
- Claude Code has hooks for prompts, tool use, permission requests and the end of a
  turn. A hook can watch without deciding.
  <https://code.claude.com/docs/en/hooks>
- All three CLIs document an interface for other programs: Claude Code with
  `--output-format stream-json`, Codex with `app-server`, and Antigravity with
  `agy acp`. Anthropic files its one under the Agent SDK, and its legal page points
  product developers who use that to API keys. Look at this again before drawing the
  conversation in Wrensmith itself.
  <https://code.claude.com/docs/en/headless>
- bunshn and condr already draw such conversations in GPUI, under Apache-2.0.

## AI vendors

This is a reading of public pages by a developer. It is no legal advice.

### Anthropic: Claude Code

<https://code.claude.com/docs/en/legal-and-compliance>

- Third-party developers may not "offer Claude.ai login into their own
  applications" or route requests through a user's plan credentials.
- The page says its rules do not prevent "an end user from signing in to the
  unmodified Claude Code binary with their own Claude subscription".
- "preinstalling or running Claude Code in your products or services" requires
  the Commercial Terms. Whether a desktop app that starts the user's own
  installation falls under this is unstated. See ADR 0003 for the owner's decision.
- Plain text may say that a product runs Claude Code. Product names and logos
  may not use the brand.

### OpenAI: Codex CLI

- MCP servers are configured in `~/.codex/config.toml`, or in
  `.codex/config.toml` for trusted projects.
  <https://learn.chatgpt.com/docs/extend/mcp>
- No statement was found on starting the unmodified CLI from another app.
  See ADR 0003 for the owner's decision.
- "Sign in with ChatGPT" officially lets open source apps use a user's plan. The
  app then holds the user's tokens, which AI-3 rules out.
  <https://developers.openai.com/siwc/quickstart.md>

### Google: Antigravity CLI

- Free and Google AI Pro and Ultra access moved from Gemini CLI to Antigravity
  CLI (`agy`) on 18 June 2026. Gemini CLI remains for enterprise use.
  <https://github.com/google-gemini/gemini-cli>
- The terms permit running the unmodified program "through its supported
  interfaces", including "wrapping it with a third-party user interface".
  <https://antigravity.google/terms/>
- They forbid using its credentials directly in third-party software.
- MCP servers for one project go in `.agents/mcp_config.json`.
  <https://antigravity.google/docs/mcp/>

## Connections to an MCP server

Read on 30 December 2026, for version 2026-07-28 of the Model Context Protocol.

- With standard input and output, the client starts the server as a program of its own.
  <https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/stdio>
- A local server like that typically serves one client.
  <https://modelcontextprotocol.io/docs/2026-07-28/learn/architecture>
- The protocol keeps nothing between requests, and a server must not take a connection or a
  process for one conversation.
  <https://modelcontextprotocol.io/specification/2026-07-28/basic/index>
- Clients should give their name and version in `io.modelcontextprotocol/clientInfo` of each request.
  It is meant for showing and for logs, so it is a name to show and no proof of who it is.
- Older clients begin with `initialize`. The specification says how a client finds out which of
  the two a server speaks. Which one each AI tool uses has to be tested.

## Windows

Read on 29 December 2026, mostly through search summaries. Nothing was run on Windows.

- Codex runs on Windows with its own sandbox.
  <https://developers.openai.com/codex/app/windows>
- Claude Code runs on Windows with PowerShell, according to guides by others. Its own
  installation page still has to be read, and so does Google's page for Antigravity.
- `gpui_interop` shares frames on Windows through Direct3D.
  <https://github.com/bite-gpui/gpui_interop>

## Starting other programs

Read on 2026-12-29 for `wrensmith_process`. The versions come from crates.io on that day.

- `process-wrap` 11.1.0 (2026-12-09, MIT or Apache-2.0) puts a program into a job object on Windows after it started
  it stopped, as its source shows. We used it until we named the job for the start itself.
  <https://docs.rs/process-wrap/11.1.0/process_wrap/>
- **A program that stays when the app ends,** tried on 31 December 2026 on Windows Server 2025 at GitHub with `ping.exe`. A small app
  started four programs at a time without a pause and was killed after 60 to 100 ms, for 4 minutes in each way. With `process-wrap`,
  as our app used it, 46 of 81 apps left a program for more than 5 seconds. With `PROC_THREAD_ATTRIBUTE_JOB_LIST` in our own call it
  was none of 2,537. An app that ended itself right after the start left one 5 of 5 times, and with our call never. It says that the
  gap is real, and not how often a person meets it.
- Windows takes a list of jobs for a new program with `PROC_THREAD_ATTRIBUTE_JOB_LIST`, since Windows 10 and Windows
  Server 2016, and a list of the files that it inherits with `PROC_THREAD_ATTRIBUTE_HANDLE_LIST`. A batch file needs
  `cmd.exe` and `/c`, and the variables stand in the order of their names. Read on 2026-12-31.
  <https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-updateprocthreadattribute>,
  <https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-createprocessw>
- `windows-spawn` 0.1.0 (2026-08-03) and `win-custody` 0.1.7 (2026-12-20), both MIT or Apache-2.0, can start a program in
  a job. `process-wrap`, `win32job` 2.1.0 and `winsafe` 0.0.29 cannot. The standard library of Rust 1.101.0 can on nightly
  only. Read on 2026-12-31. <https://github.com/rust-lang/rust/issues/114854>
- `alacritty_terminal` 0.26.0 is the newest version, from 2026-04-06. Its start on Windows makes room for one attribute,
  the pseudo-console, and its options name no other one. Its source on GitHub is the same on 2026-12-31.
  <https://github.com/alacritty/alacritty/blob/master/alacritty_terminal/src/tty/windows/conpty.rs>
- `rustix` 1.1.7 (2026-12-22, MIT, Apache-2.0 or Apache-2.0 with the LLVM exception, by the
  Bytecode Alliance) sends signals and waits for a program without collecting it. `nix` has
  no `waitid` on macOS. <https://docs.rs/rustix/1.1.7/rustix/process/>
- `sysinfo` 0.40.5 (2026-11-30, MIT, by Guillaume Gomez) lists the processes on macOS. We
  use it there only. Its start time is in whole seconds, and it is zero for a process of
  another user. `libproc` 0.15.0 is exact, and needs `bindgen` and a C compiler to build. On
  Linux we read `/proc` ourselves, because `sysinfo` calculates the start time from the
  clock. <https://docs.rs/sysinfo/0.40.5/sysinfo/>,
  <https://man7.org/linux/man-pages/man5/proc_pid_stat.5.html>
- `signal-hook` 0.4.7 (2026-12-27, MIT or Apache-2.0, by Michal Vaner) lets the guard hear
  that it is asked to end. A handler for a signal needs `unsafe` code of our own without it.
  `alacritty_terminal` uses it too. <https://docs.rs/signal-hook/0.4.7/signal_hook/>
- `serde` 1.0.230 and `serde_json` 1.0.157 (2026-12, MIT or Apache-2.0, by the `serde-rs`
  project) write the list for the guard and the disk. Names of programs can hold any sign, so
  a form of our own would need its own rules for quoting. Replacing them is one file.
- `tracing` 0.1.45 (2026-12-14, MIT, by the Tokio project) writes the events for logs, as in
  the other crates. No event holds an argument, a variable or output of a program.
- `nix` 0.32.0 (MIT, by the `nix` project) starts programs on macOS and Linux. Its
  `User::from_uid` calls `getpwuid_r`, which also knows users that are not in `/etc/passwd`,
  such as those of a company network. It can wait for a server there, so our time limit covers
  it. `HOME` and `SHELL` still come first, as the manual advises for `HOME`.
  <https://docs.rs/nix/0.31.3/nix/unistd/struct.User.html> (docs.rs could not build 0.32.0, so
  we read that version in its source), <https://man7.org/linux/man-pages/man3/getpwnam.3.html>
- `dunce` 1.0.5 takes `\\?\` off a path on a drive. Its source leaves `\\?\UNC\server\share` as
  it is, and a project on a network share or in WSL has such a path. So `wrensmith_project` has
  one function of its own for both. <https://docs.rs/dunce/1.0.5/dunce/>
- A child subreaper gets the orphans of its descendants, and only of those. Children do not
  inherit the setting. macOS has no such setting.
  <https://man7.org/linux/man-pages/man2/PR_SET_CHILD_SUBREAPER.2const.html>
- A process starts in the control group of its parent. `cgroup.kill` ends a group with
  everything in it. A user who is not root needs a group that was handed over, and may only
  move processes inside it. <https://docs.kernel.org/admin-guide/cgroup-v2.html> Each group has
  one writer. Where `systemd` runs, others ask it for a group, which it calls a scope.
  <https://systemd.io/CGROUP_DELEGATION/>
- On macOS a program can die between `fork` and `exec`. The crash report says "crashed on child
  side of fork pre-exec", in `_notify_fork_child` of Apple's `libsystem_notify`, because another
  thread was setting that library up for `FSEvents`. We measured it on macOS 27.2, with 8 starts
  in each new process while `notify` 9.0.1 began to watch a folder: in 18 of 40 processes one
  start died. After the call that begins the watch had returned, 0 of 100 processes lost one.
  With `posix_spawn` none did.
- To begin or end a watch on files waits for the service of macOS behind `FSEvents`. We measured
  it on macOS 27.2 on 2026-12-30: 48 processes began four watches each while other builds ran,
  and 18 of them were not done after 60 seconds. A sample of one showed `FSEventStreamStart`,
  `FSEventStreamStop` and `FSEventsGetCurrentEventId` waiting for an answer.
- `FSEvents` also loses messages on a busy Mac. We measured it on macOS 27.2 on 2026-12-30 with
  `notify` 9.0.1 and a load of about 40: of 60 new files, one each quarter of a second, 9 were told
  the first time and 7 the second, up to 4 seconds late. So the list of scenes reads the folders
  itself. Reading the names of 10,000 files took 157 ms at that load.
- It loses the same with one file, and `notify` asks for no new look then. With a load of 32 to 60, one file changed every 10
  seconds, 20 times: 3 changes were told in time when it was written in place, and 5 when a new file
  took its place. So the app looks at the time, the size and the number of its settings files itself.
- The standard library of Rust 1.101.0 uses `posix_spawn`, also with a folder. It goes back to
  `fork` for `pre_exec`, which `process-wrap` 11.1 and `alacritty_terminal` 0.26 use for the
  session, and on macOS for its own `setsid`, which is not stable either.
  <https://github.com/rust-lang/rust/blob/1.101.0/library/std/src/sys/process/unix/unix.rs>,
  <https://doc.rust-lang.org/stable/std/os/unix/process/trait.CommandExt.html>
- `nix` 0.32.0 offers `posix_spawn` without `unsafe`, and no action for a folder. `rustix` 1.1.7
  has no `posix_spawn`. The header `sys/spawn.h` of the macOS SDK defines `POSIX_SPAWN_SETSID`
  as `0x0400` and `POSIX_SPAWN_CLOEXEC_DEFAULT` as `0x4000`.
- Linux has `POSIX_SPAWN_SETSID` since glibc 2.26, and `libc` 0.2.192 names it with the value 128. Read
  on 2026-12-31. <https://man7.org/linux/man-pages/man3/posix_spawn.3.html>
- Linux can end a child when its parent dies (`PR_SET_PDEATHSIG`). It means the thread that started the
  child, and the setting has to be made in the child, which needs `unsafe` code. So we do not use it.
  Read on 2026-12-31. <https://man7.org/linux/man-pages/man2/PR_SET_PDEATHSIG.2const.html>
- macOS takes `DYLD_` variables away from a program that is signed with the hardened runtime.
  We measured it on macOS 27.2 with `codesign --options runtime`. Apple's page about it could
  not be read without a browser, so its text is not checked here.
  <https://developer.apple.com/documentation/security/hardened-runtime>
- `fcntl` with `F_GETPATH` tells where an open file is now, also after a move. `rustix` offers it
  as `fs::getpath`. A deleted file can still have its old path, so we compare the file itself.
  <https://developer.apple.com/library/archive/documentation/System/Conceptual/ManPages_iPhoneOS/man2/fcntl.2.html>
- `/usr/bin/env -C` could go to the folder, but it came with FreeBSD 14.2, so an older macOS
  does not have it. It would also hide why a program did not start.
  <https://github.com/apple-oss-distributions/shell_cmds/blob/main/env/env.1>
- `waitid` with `WEXITED` only selects children that ended. Linux needs `WSTOPPED` for a stopped
  one. On macOS 27.2 it also returns for a stopped child, which we measured. `kqueue` with
  `EVFILT_PROC` and `NOTE_EXIT` tells of the end there, and says `ESRCH` for a process that is
  gone. `nix` offers it without `unsafe`.
  <https://man7.org/linux/man-pages/man2/waitid.2.html>,
  <https://developer.apple.com/library/archive/documentation/System/Conceptual/ManPages_iPhoneOS/man2/kqueue.2.html>
- `win32job` 2.1.0 (2026-11-10, MIT or Apache-2.0, by Ohad Ravid) puts a program that the
  terminal started into a job. It is small, and we could replace it with one call of
  `unsafe` code. <https://docs.rs/win32job/2.1.0/win32job/>
- `windows-registry` 0.101.0 (2026-11-30, MIT or Apache-2.0, by Microsoft) reads the present
  environment. GPUI Kit already brings it.
  <https://docs.rs/windows-registry/0.101.0/windows_registry/>
- `alacritty_terminal` 0.26.0 (Apache-2.0) opens ConPTY for us on Windows. It adds variables
  to the environment of the app and cannot remove one, and it starts one line of text without
  quoting the program, so we quote that line.
- Nushell runs `a; b` and shows only the result of the last one, unless `print` writes it.
  <https://www.nushell.sh/book/thinking_in_nu.html> We ran Nushell 0.118.0 and fish 4.10.0
  on macOS: with `echo` the first mark was missing in Nushell, and with `print` its answer was
  complete. In fish `echo` works.
- A process that ended keeps its number until its parent collects it. A new session gets the
  number of the process that makes it, so a session keeps its number at least that long.
  `waitid` with `WNOWAIT` tells how the process ended and leaves it there.
  <https://pubs.opengroup.org/onlinepubs/9799919799/functions/waitid.html>,
  <https://pubs.opengroup.org/onlinepubs/9799919799/basedefs/V1_chap04.html>
- The runtime of an AppImage sets `APPIMAGE`, `APPDIR`, `OWD` and `ARGV0`.
  <https://docs.appimage.org/packaging-guide/environment-variables.html> Its source shows
  that it changes `HOME` and `XDG_CONFIG_HOME` when a folder for them lies beside the image.
  <https://github.com/AppImage/type2-runtime/blob/main/src/runtime/runtime.c> `AppRun` puts
  folders of the image in `PATH`, `LD_LIBRARY_PATH`, `PYTHONHOME`, `PYTHONPATH`,
  `XDG_DATA_DIRS`, `PERLLIB`, `GSETTINGS_SCHEMA_DIR`, `QT_PLUGIN_PATH` and the ones of
  GStreamer. <https://github.com/AppImage/AppImageKit/blob/master/src/AppRun.c>
- `cmd.exe` looks in the current folder first, unless `NoDefaultCurrentDirectoryInExePath`
  is set. <https://learn.microsoft.com/en-us/windows/win32/api/processenv/nf-processenv-needcurrentdirectoryforexepathw>
- The variables of the computer are in the registry under `Session Manager\Environment`.
  <https://learn.microsoft.com/en-us/windows/win32/procthread/environment-variables> Those of
  the user are in `HKEY_CURRENT_USER\Environment`.
  <https://learn.microsoft.com/en-us/dotnet/api/system.environment.setenvironmentvariable>
- `link.exe` of Microsoft fails with LNK1104 when the folder in `TMP` does not exist, and does not
  try `TEMP`. Windows keeps `TMP` as `%USERPROFILE%\AppData\Local\Temp`, so it needs that name
  filled in. Read on 2026-12-30.
  <https://learn.microsoft.com/en-us/cpp/error-messages/tool-errors/linker-tools-error-lnk1104>
- Rust's standard library quotes the arguments of a `.bat` or `.cmd` file, and refuses a new
  line in them. Read in its source at 1.100.1.
  <https://github.com/rust-lang/rust/blob/1.100.1/library/std/src/sys/args/windows.rs>
- A process in a job starts its children in the same job, unless it uses WMI. When the last
  handle to the job closes, the system ends them all.
  <https://learn.microsoft.com/en-us/windows/win32/procthread/job-objects>

## The terminal

Read on 2026-12-30.

What other terminals let a program do, by their own documentation:

| Terminal | Writing to the clipboard (OSC 52) | Reading it | Telling the title back (CSI 21 t) | Page |
| --- | --- | --- | --- | --- |
| xterm | Off | Off | Off | <https://invisible-island.net/xterm/manpage/xterm.html> |
| Alacritty | On | Off | Not in its core | <https://alacritty.org/config-alacritty.html> |
| kitty | On | Asks | Not read | <https://sw.kovidgoyal.net/kitty/conf/> |
| Ghostty | On | Asks | Off | <https://ghostty.org/docs/config/reference> |
| WezTerm | On | Off | Not read | <https://wezterm.org/escape-sequences.html> |
| iTerm2 | A setting | Asks each time | Not read | <https://iterm2.com/documentation-preferences-general.html> |

- xterm lets a program change the title. kitty can ask before a link opens (`allow_hyperlinks ask`),
  and does not by default. Both are on the pages above.
- Ghostty asks before a paste with the end of a line, unless the program knows pasted text. We do the
  same. Windows Terminal has a question for more than 5 KiB.
  <https://learn.microsoft.com/en-us/windows/terminal/customize-settings/interaction>
- The sequences themselves: <https://invisible-island.net/xterm/ctlseqs/ctlseqs.html>, and the
  keyboard of kitty: <https://sw.kovidgoyal.net/kitty/keyboard-protocol/>. We use its first level,
  which tells keys apart that were the same, such as `Escape` and `Alt`.
- macOS drops what a program wrote to a terminal when it ended and nobody read it for about a second.
  We measured it on macOS 27.2: after 0.3 seconds all 1000 bytes were there, after 3 seconds none. While
  someone else has the terminal open the words stay, and the program is not gone until they are read.
- A program inherits which signals are ignored, and a shell without job control ignores `SIGINT` for
  what it starts with `&`. A signal with a handler gets its usual answer back at `exec`.
  <https://pubs.opengroup.org/onlinepubs/9799919799/functions/exec.html>
- The speed of our terminal, measured on 2026-12-30 with `--release --example speed` on an Apple M5 Pro
  with macOS 27.2, while other builds kept the computer busy. The window had 190 columns and 50 lines,
  and no screen:

  | What | Result |
  | --- | --- |
  | A program that writes 200 MB without a pause | 39 to 70 MB in a second |
  | Frames meanwhile | 500 to 700 in a second, so more than any screen shows |
  | Drawing one frame | 0.9 ms in the middle, 1.3 ms at the 95th of 100. The graphics card is not in it |
  | Memory with the full history | 70 to 80 MB more than an app without a terminal |
  | From Ctrl+C to the end of the program | 8 to 11 ms |
  | At rest | No frame. 15 to 36 ms of the processor in 10 seconds, most of it the look at all processes every 5 seconds |
- A sign can have any number of marks above it. Unicode calls 30 enough for every language, so more are
  left out. <https://www.unicode.org/reports/tr15/#Stream_Safe_Text_Format>
- GPUI gives text to a screen reader with `TextRun`. It says new lines through a live region.
  <https://gpui.rs/docs/app/accessibility/>
- GPUI Kit's `TestInput` ends the composing of an input method "while retaining its text". So a click
  in the terminal sends the unfinished word. <https://gpui-kit.com/docs/test/>
- `vte` 0.15 writes a sequence that it does not know to the log at the level `debug`. The logs of the
  app only take events of our own crates, so that text stays out of them.
- `ClosePseudoConsole` waits before Windows 11 24H2 (build 26100) until the output is read, and
  Microsoft says to read on in another thread. Since then it returns at once, and the
  program may still write and save its work.
  <https://learn.microsoft.com/en-us/windows/console/closepseudoconsole>
- `alacritty_terminal` 0.26 puts its reader and that call into one value, so we take the reader out
  before it is dropped. It panics when Windows refuses a size, cannot start a program stopped, and does
  not close its copies of the two pipes.
- `portable-pty` 0.9.0 would drain and resize better. It cannot pass the line of a batch file as it
  is, switches on two flags of ConPTY that Microsoft does not document, and writes the command line
  to the log when a start fails. Its last release is from February 2025.
- An empty screen that is cleared leaves an empty line above it in `alacritty_terminal`. Windows clears
  the screen before the first word of each program, so we skip that.
- `alacritty_terminal` 0.26 asks Windows for a `conpty.dll` before it uses the one of the system.
  Windows looks in the folder of the app, its own folders, the current folder and `PATH`.
  <https://learn.microsoft.com/en-us/windows/win32/dlls/dynamic-link-library-search-order>
- `alacritty_terminal` 0.26.0 moves the view when lines go up in a part of the screen that begins below
  the first line, even past the oldest line. Drawing then ends the thread in a debug build, and reads a
  wrong line in a release build. Alacritty repaired it on 20 December 2026, and no release has it yet.
  We put the view back until then.
  <https://github.com/alacritty/alacritty/commit/32edde84f56b3706ae7f3734e4cc7b0824462b0b>
- A program can delete half of a wide sign, and four parts of `alacritty_terminal` 0.26.0 trust that both
  halves are there. Drawing the cursor, moving in the text and copying look before the first column and
  end the thread ([9140](https://github.com/alacritty/alacritty/issues/9140)). The search goes round
  without an end, which
  [a commit of 20 December](https://github.com/alacritty/alacritty/commit/407c3980a89f5e938d0bc3facfa2222fe0af2a79)
  repairs in part. We found another endless search in ordinary use: a wide sign that starts below the lowest
  line that you see. Copying a line can also add a sign of the line before it
  ([9052](https://github.com/alacritty/alacritty/issues/9052)). Both reports are closed, and the code was the
  same on 30 December 2026. Our guard keeps the halves together.
- Alacritty takes no text or code that an AI made, and that includes reports of a fault.
  <https://github.com/alacritty/alacritty/blob/master/CONTRIBUTING.md>
- On Windows a program inherits that Ctrl+C is ignored, and a program in a process group of its own
  begins that way. `SetConsoleCtrlHandler(NULL, FALSE)` ends it for a process and what it starts after.
  <https://learn.microsoft.com/en-us/windows/console/setconsolectrlhandler>
  Microsoft calls it when
  [Windows Terminal](https://github.com/microsoft/terminal/blob/main/src/cascadia/WindowsTerminal/main.cpp)
  starts, and in [`node-pty`](https://github.com/microsoft/node-pty/blob/main/src/win/conpty.cc) for each
  terminal. A
  [test of VS Code](https://github.com/microsoft/vscode/blob/main/copilot_shim/tests/conpty.rs) says that a
  test runner needs it too. `portable-pty` 0.9.0 and `alacritty_terminal` do not call it.
- We found no library on crates.io with a safe function for that call on 30 December 2026. `ctrlc` 3.5.4
  only adds a handler, which programs do not inherit. `winsafe` 0.0.29 does not have the call. So
  `wrensmith_windows` makes it with [`windows-sys`](https://docs.rs/windows-sys/0.101.0/windows_sys/) 0.101.0 (MIT
  or Apache-2.0, by Microsoft), which `polling` and `rustix` use already
  ([ADR 0044](adr/0044-one-crate-with-unsafe.md)).

## AI models on the user's own computer

Read on 29 December 2026 in Ollama's documentation. Nothing was run.

- `ollama launch` starts a coding tool with an Ollama model. Claude Code and OpenCode are
  on its list. <https://docs.ollama.com/integrations>
- Ollama asks for a context of 64,000 tokens or more for this kind of work.
  <https://docs.ollama.com/integrations/opencode>
- Ollama also offers models in the cloud. A project does not stay on the computer with
  those, so the choice of the model matters.

## Signing on Windows

Read on 29 December 2026 and again on 1 January 2027, on the pages of the makers. The owner chose Certum
([ADR 0008](adr/0008-platforms-and-signing.md#signing-for-windows)).
[Issue 31](https://github.com/Vernum-Projecten/wrensmith/issues/31) has the advice, more sellers with their
prices, and the answers for the form of SignPath.

Signing puts a proven name on a program. Windows then shows who made it, and that nobody
changed it. SmartScreen also looks at how often a program or its maker was seen before.

| Way | Price | Who | First downloads |
| --- | --- | --- | --- |
| [Microsoft Store](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options), MSIX package | Free, Microsoft signs | Worldwide | No warning |
| [Artifact Signing](https://learn.microsoft.com/en-us/azure/artifact-signing/quickstart) from Microsoft | About $9.99 a month | Organisations in the EU and several other countries. Private persons only in the USA and Canada | Can warn |
| [SignPath Foundation](https://signpath.org/terms) | Free for open source | Projects that are already released and that others know. The foundation is shown as the maker | Not stated there |
| [Certum Open Source](https://shop.certum.eu/open-source-code-signing-on-simplysign.html) | €49 a year | Private persons. It shows "Open Source Developer" and the name | Can warn |
| Normal (OV) certificate | $150 to $700 a year | Worldwide | Can warn |
| Expensive (EV) certificate | $400 a year or more | Worldwide | Can warn, no better since 2024 |
| No signature | Free | Everyone | Strong warning |

How Artifact Signing goes:

1. Make a Microsoft Entra tenant and a paid Azure subscription. A free or trial one is
   [refused](https://learn.microsoft.com/en-us/azure/artifact-signing/faq).
2. Make a signing account. Two of the regions are West Europe and North Europe.
3. Microsoft checks the organisation. This takes some business days, and it can ask for
   papers. The link in its email is valid for seven days.
4. Make a certificate profile. The name on it is the legal name of the organisation.
5. GitHub Actions signs each release. No USB key is needed.

A warning goes away as more people install the program. Microsoft
[says](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation)
this can take several weeks and hundreds of installs, with no exact number. Signing every
version with the same name lets a new version keep that trust. An unsigned one starts from
zero each time.

More facts of 1 January 2027:

- SignPath says itself that it needs "a certain verifiable reputation" for programs that people download.
- jsign 7.7 of 15 December 2026 (Apache-2.0, since 2012) signs `.exe`, `.dll` and `.msi` with
  [Certum's cloud](https://ebourg.github.io/jsign/#example-certumcloud). That part is new in this version. We read its two files
  for it: it sends the address and a code of six digits to `cloudsign.webnotarius.pl`, and never the secret.
- Certum shows the secret in a QR code, behind a link that
  [works once and for 24 hours](https://files.certum.eu/documents/manual_en/SimplySign-Instruction-manual-iOS-6-1-2.pdf). A new
  one comes from its help line. That page is about getting access back. None that we read says whether the same code can be seen again.
- A certificate lasts [460 days at most](https://cabforum.org/2025/11/17/ballot-csc-31-maximum-validity-reduction).
- [Smart App Control](https://learn.microsoft.com/en-us/windows/apps/develop/smart-app-control/overview), where it
  is on, blocks unknown programs without a signature, and a person cannot allow one app. It can also block a game
  that somebody just built. Our signature does not change that. Settings, Windows Security, App and Browser Control shows
  whether it is on. We did not try it.

## Licences of the libraries

Read on 30 December 2026.

- [`cargo-about`](https://embarkstudios.github.io/cargo-about/) 0.9.3 (MIT or Apache-2.0, Embark
  Studios) reads the lock file and writes every licence with its copyright. `about.toml` holds the
  licences of `deny.toml`, and `site/licences.hbs` makes the page <https://wrensmith.eu/licences/>.
  A licence that it does not know stops the build of the site.
- `cargo deny` checks the same licences and writes no texts, so it cannot replace this.
- [Packaging](https://gpui-kit.com/docs/packaging/) of GPUI Kit asks for the notices in each
  package. It names no tool. `scripts/licences.sh` makes one folder, and the site and every package take
  it as it is.
- It misses the library of Rust, which is in every program. Rust writes a page for it,
  `share/doc/rust/COPYRIGHT-library.html` in the toolchain.
- The AppImage holds `libxkbcommon` 1.6.0, `libxkbcommon-x11` and `libxcb-xkb` 1.15 of Ubuntu 24.04.
  The texts are the `copyright` files of those packages, and `packaging/linux/package.sh` compares them.
- The [runtime of AppImage](https://github.com/AppImage/type2-runtime/blob/20251108/LICENSE) 20251108
  holds libfuse 3.15.0 (LGPL 2.1), squashfuse 0.5.2, musl, Zstandard, zlib and mimalloc. Its own list
  leaves mimalloc out, and its `Makefile` names it.
- `codesign --test-requirement` proves the certificate of Apple, the team and the ticket of the notary.
  <https://developer.apple.com/documentation/technotes/tn3127-inside-code-signing-requirements>
- GPUI Kit 1.2.0 gives a right click on a tab to nobody (`dock/tab_panel.rs`). An element of our own
  in the tab would hear it, and then the tab has no name for a screen reader. So the button beside
  the tabs has that menu.

## Blender licence

Read on 29 December 2026. The owner supplied the text of Blender's licence page.

- Published scripts that use Blender's Python interface need a GPL compliant licence.
  <https://www.blender.org/about/license/#add-ons>
- Blender's extension site requires GPL-3.0-or-later for add-ons, and public domain (CC0)
  for assets in them.
  <https://docs.blender.org/manual/en/latest/advanced/extensions/licenses.html>
- What someone makes with Blender is their own property, including `.blend` files, also in
  commercial games. <https://www.blender.org/about/license/#artwork>

## Updates

Read from 2026-12-29 to 2026-12-31 for ADR 0030 and 0047.

- GPUI Kit has no updater. Its page explains who should install what: a bundle-aware
  updater on macOS, the installer on Windows, and the package manager for a `.deb`.
  <https://gpui-kit.com/docs/auto-update/>
- GitHub tells everybody the releases of a public repository, without a login and without the drafts. Each one has its
  text, and each file its address, size and hash. Read on 2027-01-01 for ADR 0054.
  <https://docs.github.com/en/rest/releases/releases?apiVersion=2022-11-28#list-releases>
- It answers 60 questions an hour for one address on the internet. After that it says 403 or 429, with
  `x-ratelimit-remaining: 0` or `retry-after`. Read on 2027-01-01.
  <https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api>
- A question that names no version of the API gets 2022-11-28, and one that names an ended version gets 410. So the app
  names none. Read on 2027-01-01. <https://docs.github.com/en/rest/about-the-rest-api/api-versions>
- `gh release create` with files makes a draft, uploads them, and publishes then. Read on 2027-01-01.
  <https://cli.github.com/manual/gh_release_create>
- We used `gpui-updater-core` until 2026-12-31 (ADR 0047). Version 0.5.3 (2026-12-30, MIT or Apache-2.0) checks minisign signatures of
  the download and the version file, the end date of that file, and the version inside the
  signature. Signatures are optional until they are required in its settings. It has one call with
  `unsafe`, on Windows. AprilNEA made 83 of its changes, and a second person several repairs.
  <https://github.com/AprilNEA/gpui-updater>
  When it is asked for a check of the app inside a package, it opens the `.dmg` with `hdiutil` and has no
  limit for the time.
- `hdiutil attach` leaves `diskimages-helper` behind, which holds the image. When that one is ended, the
  files of the image are gone. An image that is open already fails with "Resource busy". On 2026-12-30 a
  few helpers hung for more than an hour on macOS 27.2, and each new `hdiutil attach` waited for minutes.
- `tar` 0.4.47 (MIT or Apache-2.0, begun by Alex Crichton, now kept by the `composefs` project) and `flate2` 1.2.0 (MIT or
  Apache-2.0, the `rust-lang` project, already in the app through pictures) unpack the update on macOS.
  <https://docs.rs/tar/0.4.47/tar/> <https://docs.rs/flate2/1.2.0/flate2/>
- `ureq` 3.6.1 (MIT or Apache-2.0, Martin Algesten) asks GitHub and fetches the packages.
  <https://docs.rs/ureq/3.6.1/ureq/>
- `minisign` 0.11.0 (MIT, Frank Denis) makes the keys and signatures of the tests. Its usual kind of key is
  SLH-DSA now. `minisign-verify` 0.3.2 reads both (2027-01-02), and 0.2.5 in the apps up
  to 0.2.0-alpha.1 only Ed25519. So our keys are made as Ed25519.
  <https://docs.rs/minisign/0.11.0/minisign/>
- `cargo-packager-updater` 0.2.3 (2025-07-21) checks the download with a minisign key, and
  takes the version from a JSON file without a signature.
  [Source](https://docs.rs/crate/cargo-packager-updater/0.2.3/source/src/lib.rs)
- `cargo-packager` 0.11.8 (2025-11-27) makes `.dmg`, `.deb`, AppImage, NSIS and MSI files. Its MSI is
  for all users (`ALLUSERS = 1`), and it fetches three tools for the AppImage without a hash.
  <https://github.com/crabnebula-dev/cargo-packager>
- Velopack 1.2.161 (2026-09-29) checks the size and hash of a download.
  [Source](https://raw.githubusercontent.com/velopack/velopack/1.2.161/src/lib-rust/src/manager.rs)
- The real programs, built on 2026-12-30 for release: the app is 33 MB on macOS and 57 MB on Linux,
  and the engine 81 MB, 91 MB and 99 MB on macOS, Windows and Linux. Packed they are 41 to 61 MB.
  - macOS: they use only libraries of the system.
  - Windows: both need `VCRUNTIME140.dll`, which is not part of Windows.
  - Linux, first built on Ubuntu 22.04: glibc 2.35, `libxcb1`, `libxkbcommon0` and `libxkbcommon-x11-0`.
    Vulkan is loaded while the app runs, so `dpkg-shlibdeps` does not name it.
- The oldest Linux is one with glibc 2.39, read in the package lists of each on 2026-12-30.
  Mesa of Fedora, of openSUSE and of the first Ubuntu 24.04 was read on 2026-12-31:

  | System | glibc | Mesa | |
  | --- | --- | --- | --- |
  | Ubuntu 26.04 | 2.43 | 26.2.4 | Runs, tried |
  | Ubuntu 24.04, and Linux Mint 22 on top of it | 2.39 | 24.0.5 at first, now 25.2.8 | Runs, tried on Ubuntu |
  | Debian 13 | 2.41 | 25.0.7 | New enough |
  | Fedora 43 and 44 | 2.42 and 2.43 | 25.2.4 and 26.0.3 at first, now 25.3.6 and 26.3.3 | New enough |
  | openSUSE Leap 16.0 | 2.40 | 24.3.3 | New enough |
  | openSUSE Leap 15.6 | 2.38 | Not looked at | Too old |
  | Debian 12 | 2.36 | 22.3.6 | Too old, and both packages say so, tried |
  | Ubuntu 22.04, and Linux Mint 21 on top of it | 2.35 | 23.2.1 | Too old |

  Ubuntu 22.04 gets its normal support until May 2027 on one page of its makers and until June 2027 on another.
  <https://ubuntu.com/about/release-cycle>
  <https://documentation.ubuntu.com/project/release-team/list-of-releases/>
  <https://www.linuxmint.com/download_all.php> <https://deb.debian.org/debian/dists/>
  <https://dl.fedoraproject.org/pub/fedora/linux/releases/>
  <https://download.opensuse.org/distribution/leap/>
- On Ubuntu 22.04 with the software driver of Mesa 23.2.1 the window of the real app opens and stays black,
  from the AppImage and from the `.deb`. `vkcube` draws there, and the app draws on the newest Ubuntu of
  GitHub. The log of the app names no error. An empty window of GPUI 0.3.0 is black too. The same app on the
  same system draws on Wayland (sway), on X11 when the server offers no transparent windows
  (`Xvfb -extension Composite`), and with Mesa 24.0.9 that we built there. So it is what the open pull
  request for GPUI says: the software driver of Mesa before 24.0 draws nothing in a window that can be
  transparent, and GPUI always asks for one on X11. Its author tried a real card
  only on another system. Tried on 2026-12-30. <https://github.com/zed-industries/gpui/pull/848>
- `ditto` of macOS 27.2 (26B123) says "No space left on device" and ends with 0. On macOS 26 it ends
  with an error.
- On a disk of FAT or exFAT macOS keeps the attributes of `X` in a file `._X` beside it. `codesign` seals
  nothing there, and accepts an app that was sealed before. `renameatx_np` with `RENAME_SWAP` answers for two
  folders with files "Directory not empty" on FAT before 27.2, "Operation not supported" on HFS+, exFAT and
  FAT of 27.2, and swaps on APFS. Tried on macOS 15.8.3, 26.7.3 and 27.2 on 2026-12-30.
- `hdiutil attach` says on 27.2 that it is deprecated, and names `diskutil image attach`.
- Apple: an app that was signed while its Developer ID certificate was valid can be downloaded and
  started after the certificate ends. An app with a certificate that was withdrawn can no longer be
  installed, and does not start when it is installed.
  <https://developer.apple.com/support/developer-id/>
- `notarytool` takes a Team API key of App Store Connect. Individual keys do not work with it.
  <https://developer.apple.com/documentation/appstoreconnectapi/creating-api-keys-for-app-store-connect-api>
- `dmgbuild` 2.0.0 (2026-11-16, MIT) writes the window of a `.dmg` without Finder.
  <https://github.com/dmgbuild/dmgbuild>
- Its setting `hide_extensions` writes an attribute on the signed app, and `codesign --verify --strict`
  then refuses it. Finder on macOS 26 and 27.2 shows no `.app` without it.
- Finder on macOS 26.7.3 refuses the script `duplicate item "X.app" of disk "X"` with -8058, for our app and for
  another one that Apple looked at. With a path (`POSIX file`), and with a drag of the mouse, it copies both. The
  headers of the SDK do not name the number. Tried on 2027-01-01.
- The AppImage starts on NixOS with `programs.appimage.binfmt`, in a test machine without a graphics card. Git and
  Rust get the library path of the person, and nothing of the unpacked app. `appimage-run` of NixOS puts its own
  folders in front of `PATH`. Building a game there was not tried. Tried on 2027-01-01.
  <https://wiki.nixos.org/wiki/Appimage>
- GPUI Kit 1.2 needs macOS 15 or later. <https://gpui-kit.com/docs/installation/>
- Inno Setup 6.7.1 closes programs that use its files, through the Restart Manager of Windows. A failure
  between two files leaves one of each version, which we measured on 2026-12-30.
  <https://jrsoftware.org/ishelp/topic_setupcmdline.htm>
- An attestation of GitHub gives SLSA 1.0 build level 2, and level 3 when a workflow that others only call builds and
  attests. Read on 2027-01-01, with the requirements of SLSA 1.2.
  <https://docs.github.com/en/actions/how-tos/secure-your-work/use-artifact-attestations/increase-security-rating>
  <https://slsa.dev/spec/v1.2/build-requirements>
- An immutable release locks its files and its tag.
  <https://docs.github.com/en/actions/concepts/security/artifact-attestations>
- WiX 3 is [archived](https://github.com/wixtoolset/wix3) since February 2025. WiX 7.0.1 is of 26 October
  2026. Its [terms](https://github.com/wixtoolset/wix/blob/main/OSMFEULA.txt) ask a fee only from who uses it in
  work that earns money and has 10,000 US dollars or more of revenue in a year. Everybody has to accept them,
  also without a fee: `-acceptEula wix7`. <https://docs.firegiant.com/wix/osmf/> (2026-12-31)
- Apple allows five Developer ID Application certificates for a team, and only its Account Holder makes one.
  <https://developer.apple.com/help/account/certificates/create-developer-id-certificates/> (2026-12-31)
- `notarytool` takes a password or a key of App Store Connect. Apple's page about the keys says that an
  individual key does not work with it, and the manual of the tool says that it does. We use a Team Key, which
  both allow. No page of Apple names the smallest role. In Apple's forum people report that Developer is
  enough. <https://developer.apple.com/documentation/appstoreconnectapi/creating-api-keys-for-app-store-connect-api>
  <https://developer.apple.com/forums/thread/133063> (2026-12-31)
- minisign 2.0.1 makes SLH-DSA keys unless it gets `-E`. We signed a file with such a key and
  `gpui-updater-release` 0.5.3, and minisign accepted it. <https://jedisct1.github.io/minisign/> (2026-12-31)
- Windows Installer cannot check a cabinet inside an `.msi`. It checks the signature of a cabinet beside one, and
  that needs a certificate. The hash in the table `MsiFileHash` only saves copying a file that is there already. So
  the signature of the whole package has to do it (issue 31).
  <https://learn.microsoft.com/en-us/windows/win32/msi/digital-signatures-and-external-cabinet-files>
  <https://learn.microsoft.com/en-us/windows/win32/msi/msifilehash-table> (2026-12-31)
- During an update, Windows Installer keeps an installed file without a version when it was modified after it was
  made. A file with a version replaces one without, and a higher version a lower one. A companion file is left out
  only when the installed parent has a higher version. The version of a file is four numbers up to 65,535, and the one
  of a package has three that count, up to 255, 255 and 65,535.
  <https://learn.microsoft.com/en-us/windows/win32/msi/file-versioning-rules>
  <https://learn.microsoft.com/en-us/windows/win32/msi/productversion>
  <https://learn.microsoft.com/en-us/windows/win32/menurc/versioninfo-resource> (2027-01-01)
- An immutable release keeps its files and its tag. Its title and its text can still be changed, and it can be
  deleted. <https://docs.github.com/en/code-security/concepts/supply-chain-security/immutable-releases>
- GitHub computes the SHA-256 of each file of a release when it is uploaded. It shows the number on the page of the release,
  in both APIs and in `gh`, and it cannot change.
  <https://github.blog/changelog/2025-06-03-releases-now-expose-digests-for-release-assets/> (2027-01-01)
- GitHub stops a schedule in a public repository after 60 days without activity. Its pages name no warning
  before, no way to prevent it, and not what counts as activity. `gh workflow enable` turns one on again.
  <https://docs.github.com/en/actions/how-tos/manage-workflow-runs/disable-and-enable-workflows> (2026-12-31)
- GitHub's API allows 60 requests an hour for one address without a login.
  <https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api>
- A file of a GitHub release can be up to 2 GiB, and there is no limit on bandwidth.
  <https://docs.github.com/en/repositories/releasing-projects-on-github/about-releases>
- GitHub Pages has a soft limit of 100 GB a month.
  <https://docs.github.com/en/pages/getting-started-with-github-pages/github-pages-limits>

## Several windows

Read on 30 December 2026.

- GPUI Kit opens each window with `gpui_kit::open_window`. Every window has its own focus, menus
  and messages, and the windows can share data. <https://gpui-kit.com/docs/multi-window>
- GPUI 0.3.0 has `WindowKind::Normal`, `Floating` and `Dialog`. A `Dialog` blocks the window under
  it. `WindowOptions` has `is_minimizable` (`src/platform.rs`).
- GPUI Kit has a component for settings with pages, groups and a search.
  <https://gpui-kit.com/component/settings>
- Apple: Settings in the app menu opens a settings window, with its buttons to minimize and
  maximize dimmed.
  <https://developer.apple.com/design/human-interface-guidelines/settings>

### What a screen reader says in a terminal

Read on 2026-12-31. The source of each program is that of its main branch on that day.

| Terminal | How it finds what is new | Typed text | Pasted text |
| --- | --- | --- | --- |
| [xterm.js](https://github.com/xtermjs/xterm.js/blob/master/src/browser/AccessibilityManager.ts), in VS Code | Each sign that the program writes, up to 20 lines | Left out while the output equals the keys | Said |
| [Windows Terminal](https://github.com/microsoft/terminal/blob/main/src/cascadia/TerminalControl/TermControlAutomationPeer.cpp) | Each text that the program writes | Left out while the output equals the keys | Said |
| [Alacritty](https://github.com/alacritty/alacritty/issues/5933) | Has no support for screen readers | | |

- We compare the screen with the one before, as NVDA does for a terminal that it knows. A tool that draws
  its screen again and again would otherwise be read out each time.
  <https://github.com/nvaccess/nvda/blob/master/source/NVDAObjects/behaviors.py>
- GPUI has no live region of its own. `LiveRegion` of GPUI Kit has one. The same text again is silent there, and a
  new ID is said again. <https://gpui-kit.com/docs/accessibility/>
- AccessKit makes an announcement of it on macOS and Linux, and the event `LiveRegionChanged` on Windows. Read in
  the source of `accesskit_macos` 0.27.3, `accesskit_atspi_common` 0.21.2 and `accesskit_windows` 0.35.3.
- `zeroize` 1.9.2 wipes memory. A text that grows leaves its old bytes behind, so we move it ourselves.
  <https://docs.rs/zeroize/1.9.2/zeroize/>

Heard at GitHub, from the logs of the real programs. Nobody listened to VoiceOver or Narrator yet.

- **Orca** 46.1 on Ubuntu 24.04 and the one of Ubuntu 26.04 say what is new in a focused terminal by themselves.
  With an announcement they say it twice.
  <https://gitlab.gnome.org/GNOME/orca/-/blob/main/src/orca/scripts/terminal/script.py>
- AccessKit compares the whole text from both ends. So a screen that scrolls is new from its first line, and Orca
  reads all of it.
- **NVDA** 2026.3.3 says our announcements. It does not say typed keys with its default setting "Only in edit
  controls", because AccessKit reports the role `Terminal` as read-only. With the role of a text field it said
  a hidden word letter by letter. So we keep the role of a terminal. With its setting "Always" it says typed
  keys in our terminal too, and a hidden word with them.
  <https://github.com/nvaccess/nvda/blob/release-2026.3.3/source/speech/speech.py>

## Languages

Read on 2026-12-29. <https://gpui-kit.com/docs/i18n/>

- GPUI Kit uses `rust-i18n` 4.2, and an app adds its own `locales` files next to it. The
  app's texts win over those of GPUI Kit.
- It does not choose between the forms for one and many, and does not format dates or
  numbers. The app does that.
- After a change of language the windows are drawn again and the menus are built again.
- GPUI Kit mirrors the layout for languages from right to left, and takes the direction from
  the system. A view has to use the start and end helpers for it, and the app has to set the
  direction of its own language.
- `rust-i18n` 4.2.4 takes one file for each language, named after its code, or one file with
  all languages. We use the first, so a translator works in one file. Its macro does not tell
  Cargo which files it read, so `build.rs` does.
  <https://github.com/longbridge/rust-i18n>
- `icu_plurals` 2.4 of the Unicode project (licence `Unicode-3.0`) has the CLDR rules that
  choose the form for a number. <https://docs.rs/icu_plurals/2.4.0/icu_plurals/>

### Days and times

Read on 2026-12-31, and tried on macOS 27.2. [ADR 0051](adr/0051-days-and-times.md) has the decision.

- `icu_datetime` 2.4.0 writes a day, a time, or both, in each language and in 13 calendars. It takes the region, the
  clock and the calendar from a language tag (`en-NL-u-ca-buddhist-hc-h23`). It does not follow `rg`, the
  region that macOS puts beside another language (`en-US-u-rg-nlzzzz`), so we put the region in the tag.
  <https://docs.rs/icu_datetime/2.4.0/icu_datetime/>
- Plain `en`, and English in a region without an English of its own (Brazil, Mexico), is "January 30, 2027" and
  2:05 PM. The formatter of macOS writes 31 December 2026 and 19:37 for English in Brazil. English in the
  Netherlands is the same in both.
- It puts a narrow space (U+202F) before PM. Inter, the font of the app, has that sign.
- Its data is not `Send`, so the interface thread keeps the writer.
- `icu_host_info` in the repository of ICU4X reads the wishes of the person on each system. Its `Cargo.toml` says
  `publish = false`. <https://github.com/unicode-org/icu4x/tree/main/utils/host_info>
- `GetLocaleInfoEx` with the locale of the user gives what the person changed, and Microsoft advises against
  the flag that leaves that out.
  <https://learn.microsoft.com/en-us/windows/win32/api/winnls/nf-winnls-getlocaleinfoex>
- The portal for settings does not describe `org.gnome.desktop.interface`. Its page says that a desktop can have
  other keys, which are not documented. GPUI 0.3.0 reads the size of the text and of the pointer there.
  <https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Settings.html>
- `jiff` 1.1.1 keeps the zone of the system for five minutes (`tz/system/mod.rs`).

## Places of windows

Read on 2026-12-29 in the source of GPUI 0.3.0 and on the pages of GPUI Kit about
[one window](https://gpui-kit.com/docs/window/) and
[more windows](https://gpui-kit.com/docs/multi-window/).

- `window_bounds()` is what an app saves. `inner_window_bounds()` leaves out the shadow that an
  app draws on Linux, and opening does not add it again, so a window would shrink at every start.
- On macOS the place counts the title bar and opening does not. We save the size of the content.
- macOS reports a zoomed window as a normal one. Places count from the corner of each screen.
- X11 reports full screen as a normal window, so we ask `is_fullscreen()`. A maximised window has
  the size of the screen, so we keep the size that it had before.
- X11 gives every screen the same id, and Wayland gives some none. We then compare their sizes.
- Wayland tells no app where its windows are, and takes no place for them.
- `native_window_state()` keeps the Space of a window on macOS. We do not use it: the other two
  systems have nothing like it, and it is a block of bytes in a file that people can read.

## Messages and screen readers

Tried on 2026-12-29 with GPUI Kit 1.2.0, and read on its page about
[accessibility](https://gpui-kit.com/docs/accessibility/).

- A `Notification` has the role of an alert, and nothing in it is marked as live. The page says
  that a role alone does not make a system speak. So the words of our messages are in a
  `LiveRegion`. **No screen reader was tried yet.**
- The close button of a `Notification` only shows under the mouse. Ours is always visible.

## Look and fonts

Read on 2026-12-29 in the source of `gpui` 0.3.0, its `gpui_platform_*` crates and
`gpui-component` 1.2.0.

- **Light or dark:** GPUI reads it on all three systems. On Linux it comes from the desktop
  portal, a moment after the start.
- **Strong contrast:** GPUI reads it on no system. `WindowAppearance` knows light, dark and
  the two vibrant forms of macOS. [ADR 0055](adr/0055-look-of-the-system.md) has what we do.
- **macOS with "Increase contrast":** the system has more appearances for it. GPUI takes
  every name that it does not know as light. Whether a dark Mac with this setting shows a light
  app is not tried.
- **Text size of the system:** only Linux with Wayland tells it, as `text_scale_factor`. X11 puts it in the
  size of the whole window. Windows has a "Text size" under Accessibility, apart from the size of the screen,
  and GPUI does not report it.
- **Motion:** GPUI Kit reads it on all three systems, and follows changes on Linux only. On macOS and Windows
  `apply_system_reduce_motion` has to be called again (`gpui-base`, `reduce_motion.rs`).
- **Title bars on Windows:** GPUI colours them as the system is, and `set_window_appearance`
  does something on macOS only. So every window of ours on Windows draws its own title bar.
- **Sizes in GPUI Kit:** `Theme::font_size` is the root size. `text_sm` is 0.875 of it and
  `text_xs` is 0.75, and both are fixed. So 13 and 12 pixels cannot come from one number.
- **A selected row:** `apply_config` makes `list.active.background` at most 20 percent visible.
  We set it after that. A theme holds every colour twice, in `colors` and in `tokens`, and
  `Theme::update` copies one to the other, depending on which changed. So we set both.
- **Text of `Diff`:** its own size is the root size times `mono_font_size` / 16. When both
  grow, the text grows twice: 12 pixels at 100 percent and 48 at 200. A `Diff` gets
  `text_normal()`, which replaces it.
- **Fonts in one file:** GPUI on Linux draws a variable font in one weight only, as
  `system_font.rs` of GPUI Kit says. We ship a file for each weight.
- **Missing letters:** without a list of our own, CoreText, DirectWrite and `cosmic-text` each
  look in the fonts of the system. `cosmic-text` asks for Noto fonts by name first.
- **Two fonts with one name:** on macOS (`text_system.rs`) and Windows (`direct_write.rs`)
  GPUI looks in our fonts first. On Linux (`cosmic_text_system.rs`) our fonts join the
  installed ones in one list, and the first best match wins, which is the installed one. We
  tried it on 2026-12-29 with that text system: a font of another shape called "Inter", added
  first, drew the text. So the build gives ours the names Wrensmith Sans and Wrensmith Mono.

| What we ship | Version | Origin | Licence | Size |
| --- | --- | --- | --- | --- |
| Inter: regular, medium, semibold, italic | 4.1, 2024-11-16 | <https://github.com/rsms/inter/releases/tag/v4.1> | OFL-1.1 | 1.7 MB |
| JetBrains Mono: regular, bold, italic, bold italic | 2.304, 2023-01-14 | <https://github.com/JetBrains/JetBrainsMono/releases/tag/v2.304> | OFL-1.1 | 1.1 MB |

The files in the repository are unchanged, and `build/fonts.rs` renames the copy in the program.
OFL-1.1 allows a changed font under another name and asks that it keeps this licence and the
copyright. Neither font reserves its name. Together they add about 1.3 MB to a compressed
download. A font for Chinese, Japanese and Korean would add far more, and every system but a small Linux has one.
OFL-1.1 lets us ship a font inside an app and asks that its licence comes along, so our
installers have to carry `Inter-LICENSE.txt` and `JetBrainsMono-LICENSE.txt` from
`crates/wrensmith/fonts/`. These are the files of the makers, with the copyright of 2016 for
Inter and of 2020 for JetBrains Mono, the same as inside the fonts. `LICENSES/OFL-1.1.txt`
names the font of the website only. No installer exists yet. <https://openfontlicense.org>

### Work of others inside our libraries (2026-12-30)

`cargo-about` reads the licence that a package names, and misses what stands inside it. `clarify` in
`about.toml` adds a text from the package or from its repository, with a checksum
(<https://embarkstudios.github.io/cargo-about/cli/generate/config.html>). It only warns when the
checksum differs, so `scripts/site/build.sh` fails on that warning.

- `gpui-kit-assets` 1.2.0 holds the icons of Lucide (ISC, `LICENSE-LUCIDE`).
- `bevy_text` 0.20.1 holds a part of Fira Mono (OFL-1.1) with `default_font`. The engine needs it: a text
  in a scene that names no font is drawn with it, as in the game.
  <https://github.com/bevyengine/bevy/blob/v0.20.1/CREDITS.md>
- `bevy_core_pipeline` 0.20.1 holds tables of Tony McMapface (MIT or Apache-2.0), AgX and Blender's
  Filmic, with `tonemapping_luts`. Its `luts/info.txt` says where they come from. AgX has no licence:
  <https://github.com/sobotka/AgX/issues/20>, <https://github.com/MrLixm/AgXc/issues/29>.
- `bevy_anti_alias` 0.20.1 holds the tables of SMAA with `smaa_luts`. The features for the tables of blue
  noise, of area lights and of `F_AB` (`stbn`, `ltc`, `dfg`) are off, so those are not in the engine.
- `scripts/checks/notices.py` holds the page to the source of Bevy, GPUI and GPUI Kit, and writes the notices
  in the files of all 804 libraries into one text for the page. It found work of others that
  the page did not name: the W3C (names of keys and pointers), Tailwind Labs, David Koloski (`rkyv`),
  Björn Ottosson (`ok_color.h`), Playdead and MJP (the smoothing over time), Morten S. Mikkelsen, the
  Vulkan Samples and `dirs-sys` in Bevy. In GPUI and GPUI Kit it found Microsoft, Eric Lengyel, Brainium,
  Martin Gallagher, Stephen M. Coakley, shadcn, Mike Bostock and arboard. `libm` and `petgraph` are named in words only, so we found those by reading. There can be more.
- 96 libraries had a licence without the name of a holder. Apache-2.0 asks for no such name, and 74 of them offer
  it. Thirteen others have the real text in their repository or package. Nine name nobody there either.

### Two parts without a clear licence (2026-12-31)

[ADR 0050](adr/0050-parts-without-a-clear-licence.md) keeps them. An AI read these pages and is no lawyer.

**The tables of AgX and Filmic**

- The repositories of [AgX](https://github.com/sobotka/AgX), of
  [the table that Bevy took](https://github.com/MrLixm/AgXc) and of
  [Filmic](https://github.com/sobotka/filmic-blender) have no licence. People asked:
  [AgX](https://github.com/sobotka/AgX/issues/20) (closed, without an answer),
  [the table](https://github.com/MrLixm/AgXc/issues/29) (open) and
  [Filmic](https://github.com/sobotka/filmic-blender/issues/20) (open). MrLixm answered that the original
  names none on purpose, and that he could not say which part of his work is his alone.
- [`CREDITS.md`](https://github.com/bevyengine/bevy/blob/v0.20.1/CREDITS.md) of Bevy 0.20.1 does not name
  AgX. Its shader `tonemapping.wesl` names both makers, and is there without the feature too.
- [Blender](https://projects.blender.org/blender/blender/src/branch/main/release/datafiles/colormanagement/config.ocio)
  names Troy Sobotka for both, and Zijun Eary Zhou, Mark Faderbauer and Sakari Kapanen for its version of
  AgX. It points to a file `ocio-license.txt`, which we did not find.
- [Godot](https://github.com/godotengine/godot/blob/master/servers/rendering/renderer_rd/shaders/effects/tonemap.glsl)
  and [Filament](https://github.com/google/filament/blob/main/filament/src/ToneMapper.cpp) calculate the
  colours with numbers from [the program for Blender's table](https://github.com/EaryChow/AgX_LUT_Gen),
  which has no licence either.
  [three.js](https://github.com/mrdoob/three.js/blob/dev/src/renderers/shaders/ShaderChunk/tonemapping_pars_fragment.glsl.js)
  follows Filament.

**More work inside Bevy 0.20.1**

- `sectional_color_grading` in `tonemapping.wesl` follows the
  [compositor of Blender 4.2](https://github.com/blender/blender/blob/v4.2.0/source/blender/compositor/realtime_compositor/shaders/library/gpu_shader_compositor_color_correction.glsl),
  a file under GPL-2.0-or-later: three parts with a border of 0.1, and then saturation, contrast, gain, lift and
  gamma. Three things differ. Between dark and middle, Bevy 0.20.1 gives the rest to the light part and Blender
  to the dark one, a fault that [Bevy repaired](https://github.com/bevyengine/bevy/pull/26477) on 2026-11-10.
  Bevy has no mask, and it adds the exposure. Bevy has this since 0.14.0, and its
  [pull request](https://github.com/bevyengine/bevy/pull/13121) says that the source of Blender was a
  reference. Blender 2.64 of 2012 has the steps already. The line with gain, lift and gamma is the formula of
  the [ASC CDL](https://en.wikipedia.org/wiki/ASC_CDL). We found no other source for the three parts.
- [XeGTAO](https://github.com/GameTechDev/XeGTAO/blob/0d177ce06bfa642f64d8af4de1197ad1bcb862d4/Source/Rendering/Shaders/XeGTAO.h)
  has the function for the Hilbert curve that `bevy_pbr` has too, under MIT, with the address
  `shadertoy.com/view/3tB3z3`. The terms of Shadertoy did not open for us.
- The letters of the gizmos are the [Hershey set](https://paulbourke.net/dataformats/hershey/), which that page
  calls public domain.
- The fog has formulas from Microsoft, [Catlike Coding](https://catlikecoding.com/unity/tutorials/license/), whose
  code is under MIT-0, and iquilezles.org, which did not open. A ray and a triangle meet as in
  a paper of 1997, after scratchapixel.com, which did not open either. These are formulas and methods.
- The article about [the ring](http://apparat-engine.blogspot.com/2013/04/procedural-meshes-torus.html) names no
  licence. The one about the capsule answered with 403.
- The code for `parallax_mapping.wesl` comes from sunandblackcat.com. Its page has a copyright and no licence.

**The descriptions of KDE**

- `wayland-protocols-plasma` 0.3.12 says MIT. Of its descriptions 17 say LGPL-2.1-or-later, and others
  MIT-CMU, BSD-3-Clause or MIT. `fullscreen-shell.xml` says nothing. GPUI 0.3.0 uses only `blur.xml`.
- [Debian](https://metadata.ftp-master.debian.org/changelogs/main/r/rust-wayland-protocols-plasma/stable_copyright)
  and [Fedora](https://src.fedoraproject.org/rpms/rust-wayland-protocols-plasma/blob/rawhide/f/rust-wayland-protocols-plasma.spec)
  ship it, and name each licence.
- Zed, the editor of the makers of GPUI, has version 0.3.9 in its
  [`Cargo.lock`](https://github.com/zed-industries/zed/blob/a83ce67129ca2ba66addf5f5707cd2aa775f9f5b/Cargo.lock).
  It makes its list of licences with `cargo about`, and
  [the settings for that](https://github.com/zed-industries/zed/blob/a83ce67129ca2ba66addf5f5707cd2aa775f9f5b/script/licenses/zed-licenses.toml)
  name neither this library nor the LGPL.
- About the same question for `wayland-protocols-misc`, a maintainer
  [says](https://github.com/Smithay/wayland-rs/issues/796) that such a file is only read while building,
  and that nothing of it is in the program. The issue is open.

`serde_json` 1.0.157 (MIT or Apache-2.0, by the Serde project) makes our theme in the form of
a theme file of GPUI Kit. The colours of code have private fields, so there is no other way to
set them. GPUI Kit uses the same crate, so it adds nothing to the build.


### Contrast, text size and motion of each system

Read on 2026-12-31, and tried on computers of GitHub with Windows Server 2025, Ubuntu 24.04 and Ubuntu 26.04.

- **Windows:** [`AccessibilitySettings.HighContrast`](https://learn.microsoft.com/en-us/uwp/api/windows.ui.viewmanagement.accessibilitysettings)
  works in a desktop app, and its event gives "Element not found". `UISettings.ColorValuesChanged` comes within half
  a second when a contrast theme goes on or off.
  [`TextScaleFactor`](https://learn.microsoft.com/en-us/uwp/api/windows.ui.viewmanagement.uisettings.textscalefactor)
  goes from 1 to 2.25. One look takes 0.2 to 0.5 ms.
- **The colours of a contrast theme** come from
  [`UISettings.UIElementColor`](https://learn.microsoft.com/en-us/uwp/api/windows.ui.viewmanagement.uisettings.uielementcolor).
  The page of [`GetSysColor`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getsyscolor) names
  the eight that count in Windows 10 and 11, and Microsoft says
  [which ones belong together](https://learn.microsoft.com/en-us/windows/apps/design/accessibility/high-contrast-themes).
  That page shows the themes as pictures without numbers. Their files in `C:\Windows\Resources\Ease of Access Themes`
  have the colours. A test holds those of Windows Server 2025 and 2022, read on 2027-01-01. "Aquatic" is
  `hcblack.theme`, with `#202020` behind `#ffffff` and the selection `#8ee3f0` with `#263b50`.
- **The [portal for settings](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Settings.html)**
  has `contrast` and `reduced-motion` in `org.freedesktop.appearance`. What answers depends on the desktop:

  | | `contrast` | `reduced-motion` |
  | --- | --- | --- |
  | GNOME 46, on Ubuntu 24.04 | Yes | No, and `enable-animations` of GNOME comes through |
  | GNOME 50, on Ubuntu 26.04 | Yes | Yes |
  | Portal of GTK 1.15.1, on Ubuntu 24.04 | No, and `high-contrast` of GNOME comes through | No, as above |
  | Portal of GTK 1.15.3, on Ubuntu 26.04 | Yes | No, as above |
  | KDE 5.27, on Ubuntu 24.04 | No | No |
  | KDE 6.6, on Ubuntu 26.04 | No, also not in 6.7 | Yes |

## Opening, making and building a project

Read on 2026-12-30, with Cargo 1.101, `rustup` 1.29 and Bevy 0.20.1.

| Crate | Version | Licence | What it does for us, and who keeps it | What replacing it costs |
| --- | --- | --- | --- | --- |
| [`semver`](https://docs.rs/semver/1.0.28/semver/) | 1.0.28 | MIT or Apache-2.0 | Versions as Cargo reads them. David Tolnay | High, and Cargo uses it too |
| [`glob`](https://docs.rs/glob/0.3.4/glob/) | 0.3.4 | MIT or Apache-2.0 | The patterns of a workspace. The Rust project | One function |
| [`gix-config`](https://docs.rs/gix-config/0.63.0/gix_config/) | 0.63.0 | MIT or Apache-2.0 | Reads the settings of Git without Git. The `gitoxide` project | One file |
| [`gix-sec`](https://docs.rs/gix-sec/0.17.0/gix_sec/) | 0.17.0 | MIT or Apache-2.0 | Says on Windows whether a folder belongs to the user, without `unsafe` in our code. The `gitoxide` project, and `gix-config` brings it along | One function |
| [`icu_properties`](https://docs.rs/icu_properties/2.4.0/icu_properties/) | 2.4.0 | Unicode-3.0 | Tells an accent from a sign that nobody sees. The Unicode project, and other crates of ours use it already | One function |
| [`winapi-util`](https://docs.rs/winapi-util/0.1.11/winapi_util/) | 0.1.11 | Unlicense or MIT | The number of a folder on Windows, without `unsafe` in our code. Andrew Gallant | One small file |
| [`cap-std`](https://docs.rs/cap-std/4.0.3/cap_std/fs/struct.Dir.html) | 4.0.3 | Apache-2.0 with the LLVM exception, Apache-2.0 or MIT | Opens, lists and renames files from an open folder, without `unsafe` in our code. The Bytecode Alliance. It brings about nine small crates | Two files, when `std::fs::Dir` is stable |
| [`cargo_metadata`](https://docs.rs/cargo_metadata/0.23.1/cargo_metadata/) | 0.23.1 | MIT | The types of Cargo's JSON messages. Oliver Schneider, last release November 2025 | One file |

**The start of a game for a phone,** read on 2026-12-31 in Bevy 0.20.1:

- [`#[bevy_main]`](https://docs.rs/bevy/0.20.1/bevy/prelude/attr.bevy_main.html) adds the function that Android calls,
  and changes nothing on other systems. The function has to be called `main`.
- Bevy's [example for phones](https://github.com/bevyengine/bevy/tree/v0.20.1/examples/mobile) has it in `src/lib.rs`, and a
  `src/main.rs` that uses it, which is the start on iOS.
- The example also has `crate-type = ["lib", "cdylib"]`. Our templates leave it out, because each build on a computer would then
  link the game twice. [`cargo rustc --crate-type`](https://doc.rust-lang.org/cargo/commands/cargo-rustc.html) can ask for it in a
  build for Android. We have not tried that.
- [Subsecond](https://docs.rs/subsecond/0.7.10/subsecond/) 0.7.10 cannot replace the code of such a game while it runs: "Crate setups that
  have a `main.rs` importing a `lib.rs` won't patch sensibly".
- Cargo 1.100.1 builds a library for `cargo run` and `cargo check` of the program beside it, also when its only type is `cdylib`. Tried on
  macOS with `-v`.

Who owns a repository, read on 2026-12-30 in the source of
[Git 2.98.0](https://github.com/git/git/tree/v2.98.0) and in the documentation of
[`safe`](https://git-scm.com/docs/git-config#Documentation/git-config.txt-safedirectory), and tried with
Git 2.54:

- `ensure_valid_ownership` in `setup.c` looks at the `.git` file, the working folder and the
  repository, and for a bare one only at the repository. When a `.git` file names a link, the owner of
  the real folder counts (`read_gitfile_gently`). It does so only when Git finds the repository
  itself, so not with `GIT_DIR`.
- `safe.directory` counts from the settings of the computer, the user and the command line. An empty
  value takes back what came before, `*` allows everything, and `/*` at the end allows what lies below.
  `.` allows the folder where Git runs. Another path that is not a full one is passed over.
- `safe.bareRepository` is `all` unless somebody sets `explicit`, which will be usual in Git 3.0. A folder named `.git`, and the ones of
  worktrees and submodules in it, are allowed all the same.
- `git-compat-util.h` compares the owner of the link itself with the effective user, and takes `SUDO_UID`
  only for the administrator.
- `compat/mingw.c` also takes the home folder, and the group of administrators for a member of it, also
  when the program has no raised rights. On a disk without owners, such as FAT, it says so and stops.
  `gix-sec` 0.17.0 does the same.
- [Git for Windows 2.56.1](https://github.com/git-for-windows/git/blob/v2.56.1.windows.2/compat/mingw.c)
  adds one rule. A path that starts with the name of a computer belongs to nobody, so that Windows does
  not sign in there. `gix-sec` does not have that rule, so it is ours.
- On macOS a disk with exFAT is connected with `noowners`, and each file belongs to whoever asks. We
  made one, and `git status` worked there.
- `git var GIT_CONFIG_SYSTEM` and `git var GIT_CONFIG_GLOBAL` name the files with settings. They came
  with Git 2.42. <https://git-scm.com/docs/git-var>

- Cargo reads settings in the folder where it runs and in every folder above. An `include` key brings
  in more files. Variables count more than files.
  <https://doc.rust-lang.org/cargo/reference/config.html>
- `include` is a list of texts or tables, also as `[[include]]`, and an included file can include
  others. A path is seen from the file that names it. Cargo takes the first of `config` and
  `config.toml` in each folder. We read `src/context/mod.rs` of
  [Cargo 1.101](https://github.com/rust-lang/cargo/tree/6b5fa4792). It reads no other file of a
  project for its configuration. The `credentials.toml` that it reads lies in the user's folder.
- `build.target` can name a `.json` file, and such a description of a target names the linker. Cargo
  takes it only with an unstable option.
- `rust-analyzer` takes `rust-project.json` or `.rust-project.json` from a folder above in place of
  `Cargo.toml`, and the settings that start programs only from the `rust-analyzer.toml` of the
  workspace. Read in its source of 2026-12-28.
  <https://rust-analyzer.github.io/book/non_cargo_based_projects.html>
- Git reads `.git/config.worktree` with `extensions.worktreeConfig`, and `.git` can be a file that
  names a folder. An address such as `ext::sh -c ..` runs a command, and `url.<address>.insteadOf` has
  it in the name of a setting. <https://git-scm.com/docs/gitremote-helpers> We went through the 527
  settings in the documentation of Git 2.55.
- A repository names its worktree back in the file `worktrees/<id>/gitdir`, and the repository of a
  submodule does so with `core.worktree`. <https://git-scm.com/docs/gitrepository-layout> A repository made
  with `git init --separate-git-dir` names nothing back. We tried all three with Git on macOS.
- Git takes a folder for a repository when it has a valid `HEAD`, and `objects` and `refs` that it may
  enter, there or where `commondir` leads. It passes over a `.git` folder without them and looks
  further up, also for a bare repository above the project. A broken `.git` file ends the search with an
  error. Everything after `gitdir: ` is the name, also a second space. We held this against Git 2.54 with
  6,000 random layouts.
- Windows takes `..` out of a path before it follows links, and leaves out a dot or a space at the end of
  a name. macOS and Linux do neither. <https://doc.rust-lang.org/std/path/fn.absolute.html>
  <https://learn.microsoft.com/en-us/windows/win32/fileio/naming-a-file> Git on Windows did the first in our
  tests, with a link in a `.git` file. Cargo takes `..` out itself, on every system.
- Moving a file without writing over another one, read on 2026-12-30: `renameat2` with `RENAME_NOREPLACE`
  on Linux (<https://man7.org/linux/man-pages/man2/rename.2.html>), `renamex_np` with `RENAME_EXCL` in the
  manual of macOS, and `MoveFileExW` without a flag on Windows
  (<https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-movefileexw>). The standard
  library has only `std::fs::rename`, which replaces.
- Git 2.34.1 and 2.98.0 write the list `sequencer/todo` for the next commit before they write
  `sequencer/abort-safety`, so after a kill the two can disagree. `cherry-pick --continue` always passes over
  the first line of that list, and `rebase --continue` over the last line of `rebase-merge/done`. Read in
  `sequencer.c` on 2026-12-30 (<https://github.com/git/git/blob/v2.98.0/sequencer.c>), and tried with Git
  2.34.1 and 2.54.0: the commit of the killed step is missing in the end.
- `save_todo` in the same file writes `git-rebase-todo` without the present step first, and adds it to `done`
  after that. A kill that was aimed at that moment left the step in neither list in 138 of 408 tries.
  `rebase-merge/end` counts the steps of both lists, with `exec`, `label` and `update-ref` and without
  comments. Git writes it at the begin and with each `--continue`. `--edit-todo` does not write it, and keeps
  the list from before as `git-rebase-todo.backup`. Read and tried on 2026-12-30.
- `git revert` stops without `REVERT_HEAD` at a commit that is undone already, and `git revert --skip` goes on
  from there. Tried with Git 2.54.0 on 2026-12-30.
- `core.lockfilePid` writes the number of the process beside a lock, as `index~pid.lock`. Git 2.54.0 and
  2.98.0 have it, and 2.34.1 does not. Read on 2026-12-30.
  <https://git-scm.com/docs/git-config#Documentation/git-config.txt-corelockfilePid>
- Tried on macOS 27.2 on 2026-12-30 with Git 2.54.0: a commit signed with an SSH key, a project from a real
  OpenSSH 10.5 server on the same computer with a new server and a key with a passphrase, and Git LFS 3.8.1
  for looking, committing and throwing away. Not tried: a signature
  with GPG, a hardware key, a real sign-in program such as the key store of a system, a server on the internet,
  and SSH and Git LFS on Windows and Linux. The test of the signature runs on all three systems.
- With `GIT_DIR` Git looks for no repository, and takes the current folder as the working one unless
  `GIT_WORK_TREE` or `core.worktree` says another. <https://git-scm.com/docs/git#_the_git_repository>
- `include.path` and `includeIf` can name any file, seen from the file that includes it, and Git passes
  over a missing one. <https://git-scm.com/docs/git-config#_includes>
- Since Git 2.52.0 a setting with a path, such as `core.hooksPath`, can begin with `:(optional)`. Git takes the
  word off, and passes over the setting when nothing stands there. Git 2.51.0 reads the whole value as a name.
  `include.path` does not know the word. Read on 2026-12-31 in `config.c` of 2.43.0, 2.51.0, 2.52.0 and 2.98.0
  (<https://github.com/git/git/blob/v2.98.0/config.c>), in `config.c` of Git for Windows 2.54.0 and 2.56.1, and
  tried with Git 2.54 on macOS.
- Git sees a relative `core.hooksPath` from the working folder. When `core.worktree` names one, it is that folder while
  Git runs inside it. Without a working folder Git stays where it runs, and does not go into the repository
  (`setup.c` of 2.56.1.windows.2). Held on 2026-12-31 against Git 2.56.1 on Ubuntu 24.04 and 26.04 with 198,693 random
  layouts.
- Git puts a relative `include.path` behind the folder of the file that names it, as text, and lets the system
  follow it. This is the same in Git for Windows 2.54.0.windows.1 and 2.56.1.windows.2. The second one also has
  `includeIf "worktree:..."`. We read an included file whatever its condition says.
- `std::fs::Dir` opens files from an open folder too, and Rust 1.101 has it only behind the unstable feature
  `dirfd`, so we use `cap-std` until it is stable.
  <https://doc.rust-lang.org/std/fs/struct.Dir.html>
- `cap-std` 4.0.3 opens files on Windows from the handle of the folder (`NtCreateFile`), and lists, renames
  and deletes by its path. Its page asks for a handle without `FILE_SHARE_DELETE`, so that nobody moves the
  folder in between. <https://docs.rs/cap-std/4.0.3/cap_std/fs/struct.Dir.html#method.from_std_file> Read in
  `cap-primitives/src/windows/fs` on 2026-12-30.
- On a network share that path of `cap-std` 4.0.3 is wrong, so making, renaming, removing and listing fail.
  It is known (<https://github.com/cap-std/cap-std/issues/453>) and has an open repair
  (<https://github.com/cap-std/cap-std/pull/454>). 4.0.3 is the newest version. `OpenFolder` does these four
  with the path that it opened itself, which nobody can move meanwhile. Read on 2026-12-31.
- On macOS `cap-std` 4.0.3 cannot go through a folder that may be passed and not read (rights `0311`). A
  repair is merged and not released (<https://github.com/cap-std/cap-std/pull/457>). Such a folder in a project
  is rare, so we wait for it. Read on 2026-12-31.
- `cap-std` opens a folder on Linux with `O_PATH`, and such a one cannot be flushed.
  <https://man7.org/linux/man-pages/man2/open.2.html> `OpenFolder::to_flush` opens it once more to read.
- Tried on macOS 27.2 on 2026-12-30: a program that holds a folder open does not keep it from being moved or
  deleted, and keeps its disk from being ejected.
- The number of a folder on Windows is only certain together with its disk, and a disk can give it
  to another folder later.
  <https://learn.microsoft.com/en-us/windows/win32/api/fileapi/ns-fileapi-by_handle_file_information>
- `--message-format=json` has compiler messages, finished parts, build scripts and the end. It has no
  number of all parts. <https://doc.rust-lang.org/cargo/reference/external-tools.html> With
  `CARGO_TERM_PROGRESS_WHEN=always` and a width, Cargo draws `Building [==> ] 5/16: name` also when
  nobody sees it. We tried it with 1.101.
- Without a network, Cargo ends with 101 and a line such as `[6] Could not resolve hostname`. The
  number is that of curl. <https://curl.se/libcurl/c/libcurl-errors.html>
- `RUSTUP_AUTO_INSTALL=0` keeps `rustup` from downloading a toolchain.
  <https://rust-lang.github.io/rustup/environment-variables.html>
- `rust-analyzer.toml` in a project can replace the commands that `rust-analyzer` runs.
  <https://rust-analyzer.github.io/book/configuration.html>
- `vswhere.exe` has a fixed place since Visual Studio 2017 15.2. <https://github.com/microsoft/vswhere>
- Bevy names the libraries for each Linux.
  <https://github.com/bevyengine/bevy/blob/v0.20.1/docs/linux_dependencies.md> It advises
  `opt-level = 1` for your own code, 3 for the rest, and `dynamic_linking` for faster builds that you
  never give to others. <https://bevy.org/learn/quick-start/getting-started/setup/>
- Bevy also advises another linker. It has to be installed first, and a new project has to build
  without that, so the templates do not set one.

Files that AI tools read in a project:

| Tool | Can start programs | Only texts | Page |
| --- | --- | --- | --- |
| Claude Code | `.mcp.json`, most of `.claude/` | `CLAUDE.md`, `CLAUDE.local.md`, `AGENTS.md`, `.claude/rules` | <https://code.claude.com/docs/en/claude-directory> |
| Codex | `.codex/config.toml`, `.codex/hooks.json`, `.codex/rules` | `AGENTS.override.md`, `AGENTS.md` | <https://learn.chatgpt.com/docs/config-file/config-advanced> |
| Antigravity | `.agents/mcp_config.json`, `.agents/hooks.json` | `AGENTS.md`, `GEMINI.md` | <https://antigravity.google/docs/hooks> |
| Gemini CLI | `.gemini/settings.json` | `GEMINI.md` | <https://geminicli.com/docs/reference/configuration/> |
| GitHub Copilot | `.mcp.json`, `.github/mcp.json`, `.github/hooks`, `.github/copilot` | `.github/copilot-instructions.md`, `AGENTS.md` | <https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-config-dir-reference> |
| OpenCode | `opencode.json`, `opencode.jsonc`, `.opencode/` | `AGENTS.md` | <https://opencode.ai/docs/plugins/> |
| Cursor | `.cursor/mcp.json` | `.cursorrules` | <https://docs.grok.com/build/agents-window/mcp> |

`.cursorrules`, `.github/agents` and `.github/skills` come from general knowledge or a list of
others. We show them, and found no page of the maker on the day above that confirms the exact names.
The page about Cursor stands at an address of Grok, because the address of Cursor itself leads there.

Claude Code reads `AGENTS.md` by itself when there is no `CLAUDE.md`, since version 2.1.277. So a new
project gets one file for all tools. <https://code.claude.com/docs/en/memory>

### How a folder is written

VS Code writes the home folder as `~` on macOS and Linux, and never on Windows. Read on 2026-12-30 in
[`labels.ts`](https://github.com/microsoft/vscode/blob/main/src/vs/base/common/labels.ts). We do the same.

### Recent projects in the systems

Read on 2026-12-30 in the source of GPUI 0.3.0 and GPUI Kit 1.2.0.

- `App::set_dock_menu` fills the menu of the Dock on macOS. `App::update_jump_list` sets the jump
  list of Windows and returns what the person removed from it (`src/app.rs`).
- Windows refuses a list that has an entry which the person just removed, so the app takes that
  project out of its own list too.
  <https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-icustomdestinationlist-beginlist>
- `App::update_jump_list` needs one command of the app at least. Without one, GPUI 0.3.0 gives Windows an
  empty list of tasks, Windows answers "The parameter is incorrect" (0x80070057), and no project arrives.
  Microsoft asks for "one or more". We saw it on 2027-01-01 on Windows Server 2025, and the newest source of
  GPUI does the same. Microsoft also advises commands that never change, because they stand there when the
  app does not run.
  <https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-icustomdestinationlist-addusertasks>
- GPUI starts the app once more with `--dock-action` and the number of the command. Its
  `App::perform_dock_menu_action` works only in an app that has its list already, so we hand our own word to
  the app that runs.
- Apple advises a few commands in the Dock menu that are useful without a window, beside the recent ones.
  Read on 2027-01-01. <https://developer.apple.com/design/human-interface-guidelines/dock-menus>
- `App::add_recent_document` is there as well. We do not use it, because it takes no name and cannot
  say that a project is missing.
- GPUI has no such menu for Linux. The list is in the app and in File > Open recent there.
- `icon_assets!` takes single icons from the full set, beside the default ones of `Assets`
  (`gpui-kit-assets`, `src/lib.rs`). <https://gpui-kit.com/docs/assets>
- `COLLAPSED_WIDTH` of `Sidebar` is 48 pixels at every text size (`gpui-component`,
  `src/sidebar/mod.rs`).

### Questions, windows and running a game

Read on 2026-12-30.

- Firefox keeps the buttons of a dialog off for 1000 milliseconds, with
  `security.dialog_enable_delay`.
  <https://github.com/mozilla-firefox/firefox/blob/main/modules/libpref/init/all.js>
- AppKit asks an app whether it ends after its last window, and either answer is allowed
  (`applicationShouldTerminateAfterLastWindowClosed`). The page about windows in the Human Interface
  Guidelines says nothing about an app without windows.
  <https://developer.apple.com/documentation/appkit/nsapplicationdelegate/applicationshouldterminateafterlastwindowclosed(_:)>
- `cargo run` builds what changed and starts the program in the folder where Cargo was started. It sets
  `CARGO_MANIFEST_DIR` for the program too, which our own test shows.
  <https://doc.rust-lang.org/cargo/commands/cargo-run.html>
- Cargo writes "Running" with the program to its errors just before it starts it, and "could not
  determine which binary to run" when a project has several (`src/ops/cargo_run.rs`, Cargo 1.101,
  tried here).
- `mount` of macOS lists every disk with `getmntinfo` and `MNT_NOWAIT`, so it waits for none of them.
  `sysinfo` 0.40.5 asks each disk and leaves out those of a network.
  <https://github.com/apple-oss-distributions/diskdev_cmds/blob/main/mount.tproj/mount.c>
- An area with a scroll bar of GPUI Kit 1.2.0 scrolls to what gets the focus with the keyboard, and a
  plain `overflow_y_scroll` does not (`gpui-base`, `src/reveal_tab_focus.rs`).

## When a pipe of Windows closes

Read on 30 December 2026 in the documentation of Microsoft and the source of `interprocess` 2.4.11.

- `FlushFileBuffers` on a pipe returns only when the other side has read everything, and has no
  time limit.
  <https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-flushfilebuffers>
- `interprocess` does not close a pipe with unread data when it is dropped. It gives the pipe to a
  thread that calls this function first. One thread serves several pipes in turn, so a pipe that
  nobody reads also keeps the next one open. Windows closes them all when the process ends.
- A read that waits in another thread keeps the pipe open too, and the library cannot end it.
- So neither side can take closing for a sign while the other process still runs. The app writes one
  byte on the connection for pictures when it leaves.

## The compiler for DirectX 12

Read on 30 December 2026. The newest release of the DirectX Shader Compiler is v1.10.2611 of
2 December 2026, with libraries for x64, ARM64 and x86. `dxcompiler.dll` has 22.5 MB for x64 and
23.8 MB for ARM64. wgpu 30.0.2, which Bevy 0.20.1 uses, asks for v1.8.2502 or newer in the
documentation of `Dx12Compiler`. <https://docs.rs/wgpu-types/30.0.2/wgpu_types/enum.Dx12Compiler.html>
<https://github.com/microsoft/DirectXShaderCompiler/releases/tag/v1.10.2611>

The download has two licences. The source is under the licence of LLVM (NCSA). `LICENSE-MS.txt`
covers the finished files, allows bringing them along in an app for Windows, and lists duties for
that. So we build it from the source ([ADR 0040](adr/0040-directx-compiler.md)).

The other way is the crate `mach-dxcompiler-rs` 0.1.4, which wgpu takes for its feature
`static-dxc`. Its `build.rs` fetches a library with `curl` from
<https://github.com/DouglasDwyer/mach-dxcompiler/releases> and compares no hash.

### Our own build of it

Read and tried on 31 December 2026, with the source at `v1.10.2611`, commit
`b6a4228f970e6900a4caaf54e8ba95bf0d22f939`.

- **The hash that Windows checks.** Microsoft [announced its open source code](https://devblogs.microsoft.com/directx/open-sourcing-dxil-validator-hash/)
  in July 2024. Since 1.8.2505 the compiler "will now always use the internal validator instead of searching for
  an external DXIL.dll" ([release notes](https://github.com/microsoft/DirectXShaderCompiler/blob/v1.10.2611/docs/ReleaseNotes.md)).
  A real hash needs no Agility SDK. Version 1.615 only adds a way to go without one
  ([INF-0004](https://github.com/microsoft/hlsl-specs/blob/main/proposals/infra/INF-0004-validator-hashing.md)).
- **Tried on Windows Server 2025 (build 26100) and 2022 (20348)**, without developer mode. The engine draws, and loads our file and
  no `dxil.dll`. Windows takes our hash, and answers `E_INVALIDARG` when one bit of it changes. Nine small shaders
  came out the same from our file and from that of Microsoft, but for the name of the compiler and the hash
  that follows from it. Server 2022 offers shader model 6.2, and refuses 6.4 to 6.6 from both files.
- **From which Windows on.** wgpu says Windows 10 1607 (`Dx12Compiler`), and the README of the compiler the
  Creators Update. Nobody tried Windows 10 or 11 here.
- **The time to the whole first picture**, in a release build, first start, four rounds on each computer:

  | Computer of GitHub | FXC | Microsoft | Ours, 17.7 MB | Ours, 14.5 MB |
  | --- | --- | --- | --- | --- |
  | Server 2025, EPYC 9V74, two of them | 8.8 to 9.1 s | 2.3 to 3.4 s | 2.2 to 2.5 s | 2.3 to 3.7 s |
  | Server 2025, EPYC 7763 | 11.2 to 11.6 s | 3.9 to 4.0 s | 3.9 s | 4.0 to 4.1 s |
  | Server 2022, EPYC 7763 | 12.0 to 12.7 s | 2.1 s | 2.0 to 3.7 s | 2.2 to 3.9 s |

- **The build** took 14 to 28 minutes, and two computers made the same file. With SPIR-V it has 22.5 MB.
- **Its licences** are in `LICENSE.TXT` and `ThirdPartyNotices.txt`. Without SPIR-V, no file of SPIRV-Headers, SPIRV-Tools or
  DirectX-Headers goes into it. We compared this with the list of files that the build read. `include/dxc/DxilHash/DxilHash.h` says "Derived from: RSA Data
  Security, Inc." and names its MD5, `lib/DxilHash/DxilHash.cpp` names the same algorithm without "derived", and neither list of
  licences names RSA.
- **Who signed a tag.** GitHub calls a signature verified only when the address in it belongs to an account that has the key
  (`no_user`, `unverified_email` and `bad_email` are its reasons to refuse), so that address names the account.
  <https://docs.github.com/en/rest/git/tags>, read on 31 December 2026.
- **Who may make a tag.** With "Restrict creations", "only users with bypass permissions can create branches or tags whose name matches the
  pattern". A bypass counts for "the rules in the ruleset", and the rules of several rulesets are aggregated. So making a tag and moving
  it stand in two rulesets. Read on 31 December 2026.
  <https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-rulesets/available-rules-for-rulesets>,
  <https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-rulesets/about-rulesets>
- **Who may publish.** "Only branches and tags that match your specified name patterns can deploy to the environment."
  <https://docs.github.com/en/actions/reference/workflows-and-actions/deployments-and-environments>
  An environment that a job names and that is missing gets made, and "will not have any protection rules".
  <https://docs.github.com/en/actions/how-tos/deploy/configure-and-manage-deployments/manage-environments>
  A job can ask before that with its own token: both questions want "Actions" (read), and none for public resources.
  <https://docs.github.com/en/rest/deployments/environments>, <https://docs.github.com/en/rest/deployments/branch-policies>.
  Read on 31 December 2026.

### The C++ libraries of Microsoft in our programs

Read on 31 December 2026. An AI read it, and is no lawyer.

- **In our `dxcompiler.dll`:** parts of `libucrt`, `libvcruntime`, `libcmt`, `libcpmt`, `atls` and `comsupp`, as its map shows.
- **In our two programs:** `crt-static` links the [C runtime](https://doc.rust-lang.org/reference/linkage.html#static-and-dynamic-c-runtimes) into them.
  The library of Rust 1.101.0 has `libc` 0.2.191, which names `libcmt` for that ([source](https://docs.rs/crate/libc/0.2.191/source/src/windows/mod.rs)), and Microsoft
  says that the linker then uses "`libcmt.lib`, `libvcruntime.lib`, and `libucrt.lib`"
  ([CRT library features](https://learn.microsoft.com/en-us/cpp/c-runtime-library/crt-library-features)). The C++ library `libcpmt` comes "if you include one of the C++ standard library header
  files". Of all our libraries for Windows only `blake3` builds C or assembly, and none builds C++. We did not make a map of the two programs.
- The [terms of Visual Studio Enterprise 2026](https://visualstudio.microsoft.com/license-terms/vs2026-ga-pro-enterprise/), which
  the computers of GitHub have, are a Word file, last updated on 1 October 2025. For each part of the "Distributable Code" that you distribute you must "add significant primary functionality to it in your applications",
  "require distributors and external end users to agree to terms that protect the Distributable Code at least as much as
  these license terms", and "indemnify, defend, and hold harmless Microsoft from any claims, including attorneys’ fees, related to the distribution or use of your
  applications, except to the extent that any claim is based solely on the Distributable Code".
- The [list of that code](https://learn.microsoft.com/en-us/visualstudio/releases/2026/redistribution) names DLLs and
  packages. We did not find `libcmt`, `libvcruntime`, `libcpmt`, `atls` or `comsupp` on it, so it is unclear what
  counts for these. The [list of the Windows SDK](https://learn.microsoft.com/en-us/legal/windows-sdk/redist) names the
  `.lib` files in the folder `ucrt`, "when built as part of your program". The
  [terms of the SDK](https://learn.microsoft.com/en-us/legal/windows-sdk/license) ask the same about end users.

Read again on 1 January 2027, for the text that our users agree to (ADR 0040):

- **Which terms:** our installer was built on the image `windows-2025-vs2026`, version 20261213.340, with Visual Studio Enterprise 2026. Its terms are the
  [Word file](https://visualstudio.microsoft.com/wp-content/uploads/2026/07/Visual_Studio_2026-License-Enterprise_Professional_ENU-2-1.docx)
  "Last Updated: October 1, 2025", with the SHA-256 `dd2ab92a7c2bb90dd509e16572707a34b13bc0bc09b9199d115f25594ac39053`. They can change at any time, so
  somebody has to look at them again with a new Visual Studio.
- **What protects the code there** ("Scope of license"): use "only as expressly permitted", and no way to "work around any technical limitations", "reverse engineer, decompile, or
  disassemble the software, or otherwise attempt to derive the source code", "remove, minimize, block, or modify any notices", use it "in any way that is against the law", or "share, publish, rent, or
  lease" it. "Applicable law" can give more rights.
- **What we may pass on:** "You may permit distributors of your applications to copy and distribute the Distributable Code as part of those applications."
- **How a person agrees** is not in the terms. They say "require distributors and external end users to agree", and nothing of a box, a window or an update.
- **The page of the installer:** WiX 7.0.1 has the text, a box and a button that is off until then on one page,
  [AdvancedWelcomeEulaDlg](https://github.com/wixtoolset/wix/blob/v7.0.1/src/ext/UI/wixlib/AdvancedWelcomeEulaDlg.wxs). We use its conditions, and not the page, because ours has another
  design. The field for a long text shows [RTF](https://learn.microsoft.com/en-us/windows/win32/msi/scrollabletext-control).

## What Bevy draws wrong with DirectX 12

Measured on 30 December 2026 on the runner `windows-latest`, which draws with the Microsoft Basic Render
Driver, and read in the source of Bevy 0.20.1 and naga 30.0.2.

With two sprites in a scene, the one that Bevy draws last was missing. With three, the second stood in the
place of the third, and the third was missing. A small program with only Bevy shows the same, with FXC and
with DXC, also when all sprites are there from the start. Shapes with `Mesh2d` are right.

- **The cause:** naga, the part of wgpu that writes shaders for DirectX 12, adds the number of the first
  instance at each use of `instance_index`. `sprite_material.wesl` of Bevy keeps that number in a `let`, so
  it is added twice, and sprite 1 reads the place of sprite 2. We translated a small shader with both
  versions: naga 30.0.2 adds it twice, and 31.0.1 once.
- **Real graphics cards have it too,** because the text of the shader is wrong before a driver gets it. The
  reports name three, from NVIDIA and Intel. With Vulkan it is right.
- **Known at Bevy:** reported in <https://github.com/bevyengine/bevy/issues/26509>, and repaired on its main
  branch in <https://github.com/bevyengine/bevy/pull/26657>. No release has that yet.
- **Known at wgpu:** repaired in <https://github.com/gfx-rs/wgpu/pull/11090>, which came with 31.0.0. Bevy
  0.20.1 uses 30.0.2.
- **What else it hits,** drawn on 31 December 2026 on `windows-latest` with only Bevy and two add-ons, 13
  pictures there and 13 on Linux:
  - Of eight sprites four were missing.
  - Of eight models with morph targets one kept its old shape. They all had the same target at every point, so
    this could not show a wrong shape. By reading, a model can get one: the number of its point is too small,
    and `get_morph_target` in `morph.wesl` then reads a target that lies earlier, which can be that of another
    model. `decompress_vertex` of Bevy reads the number
    of a point outside the entry of the shader, and there naga never adds the first one
    ([Bevy 26798](https://github.com/bevyengine/bevy/issues/26798), open). The repair for sprites does not
    change that.
  - Every outline of `bevy_mod_outline` 0.14.0 was missing. `outline.wesl` keeps `instance_index` in a
    `let`. With only that `let` taken out, all of them were there.
  - Models, shadows, shapes, letters, the interface, the lines of gizmos and the particles of
    `bevy_hanabi` were right.
  - With the repair of naga 31 put into 30.0.2, models with their shadows and all eight morph targets were
    right too.
- **Who sees it:** wgpu sorts by the kind of card first, and takes Vulkan before DirectX 12 for the same kind
  (`request_adapter` in `wgpu-core/src/instance.rs`). So it is a computer whose best card has no Vulkan
  driver. `WGPU_BACKEND=vulkan` brings no driver. It helps only when another card there has one.
- **What we do:** the engine tells the user, and takes it back when the scene has no such thing any more
  (`scene/directx.rs`). The test for several sprites is off on
  Windows, and another test fails as soon as our Bevy is newer than 0.20.1 or its naga than 30.0.2. We keep no changed copy of Bevy,
  because the games of the user would have the fault all the same.

## Why GPU clustering is off

Read in the source of Bevy 0.20.1 on 31 December 2026, and shown by a test on an Apple M5 Pro.

- **What a person saw:** now and then a lamp gave no light in the 3D view, also in the picture that stays
  ([#363](https://github.com/Vernum-Projecten/wrensmith/issues/363)).
- **The cause:** Bevy sorts the lamps by their depth, up to the depth of the farthest one in the picture before. With GPU clustering the
  card measures that. `assign_objects_to_clusters` (`bevy_light/src/cluster/assign.rs`, line 813) still writes a zero in its place in each
  round of the main world, because the processor counted nothing. `extract_clusters_for_gpu_clustering`
  (`bevy_pbr/src/cluster/gpu.rs`, line 1591) writes the measured depth over it, and it runs only when a picture is drawn. After a round
  without a picture the depth is `first_slice_depth`, which is 5 m, and lamps farther away give no light.
- **Our engine has such rounds,** because it draws only when something changed (`update` in `crates/wrensmith_engine/src/pace/mod.rs`). That is
  the only place in our code that leaves pictures out.
- **A game that a person makes does not have this fault,** by reading. `bevy_winit` calls `App::update`, which runs the main world and then the
  part that draws, in each round. Our `wrensmith_loader` does not change that. A game that draws less often by itself, as our engine does, would have it.
- **A second reason, which we read and did not see:** `update_from_metadata` in `gpu.rs` makes the lists of the lamps larger only after the
  card said that they were too small. Its own warning says that the light can be wrong for a few pictures.
- **What we do** (`crates/wrensmith_engine/src/start/lamps.rs`): `GlobalClusterSettings::gpu_clustering` is `None`, so the processor sorts the
  lamps and knows the depth itself.
- **The price** (release build, 2560 by 1600). Other programs kept the computer busy, with a load of 23 to 61, so only large differences count.
  Median of three rounds, before and after:

  | Scene | Input to picture | One core while the view moves |
  | --- | --- | --- |
  | 5,000 things, no lamp | 18.0 and 17.0 ms | 83 and 71% |
  | 5,000 things, 100 lamps | 18.0 and 17.4 ms | 82 and 78% |
  | 5,000 things, 1,000 lamps | 19.8 and 18.3 ms | 91 and 87% |
  | 400 things, 100 lamps | 16.7 and 21.9 ms | 73 and 67% |
  | 400 things, 1,000 lamps close together | 35.9 and 40.0 ms | 86 and 97% |

- **On a quieter computer** (a load of 4 to 7), two rounds of each: 400 things with 100 lamps took 13.5 and 14.1 ms before and after, and
  with 1,000 lamps 28.6 and 28.7 ms.
- **When it can come back:** when Bevy keeps the measured depth in a round without a picture. The test in `lamps.rs` shows whether it does.
  The open pull requests [26463](https://redirect.github.com/bevyengine/bevy/pull/26463) and
  [26794](https://redirect.github.com/bevyengine/bevy/pull/26794) repair another case of an old depth. Neither changes this line.

## Apple's cache of shaders

Read and tried on 1 January 2027, with macOS 27.2 on an Apple M5 Pro, for [#372](https://github.com/Vernum-Projecten/wrensmith/issues/372).

**What happened.** The engine ended four times while it made shaders, in Apple's code: with SIGSEGV on 31 December 2026 at 04:29 and 16:50
(`fscache_release` in `libCoreFSCache`), and with SIGBUS on 1 January at 00:03 and 06:46 (`MTLCompilerFSCache::getElementImpl` in Metal). Our tests had started the last three. What
started the first one is not known. It came twice more, both with SIGSEGV in `fscache_release`, with macOS 27.2 (26B123) and while several agents worked:
on 1 January at 17:22, when Metal prepared a copy to a texture, and on 2 January at 07:56, when the engine made a compute shader in the full run of our tests.

**What is shown:**

- **Metal keeps compiled shaders on the disk,** in the folder that `getconf DARWIN_USER_CACHE_DIR` names. A program in an `.app` has a folder with the name of its
  bundle. All other programs of a user share `com.apple.metal`, so all our tests and development builds do.
- **Processes change these files under each other.** The names, sizes and file numbers were watched. Files were made shorter in place, and others were replaced by new ones.
  In the shared folder a `.data` file got shorter or was replaced 53 to 69 times in each ten minutes, while several agents worked and tested.
- **Apple's code alone ends the same way.** A Swift program of 15 lines that only makes shaders ended with SIGBUS once in 360 starts, 12 at a time, and with SIGSEGV once in 1,440
  starts, 24 at a time. In the second of the SIGBUS another process had made `functions.data` shorter in place, from 2.4 MB to nothing. It happened only with a cache that was
  in use already. With an empty one there were no such ends in 1,180 starts.
- **With two at a time it did not happen:** one of these programs made new shaders all the time, and another one started 4,413 times beside it.
- **Our engine did not end that way** when it was started on purpose, with a cache of its own:

  | Engines at once | Cache at the start | Starts | Ended by a signal |
  | --- | --- | --- | --- |
  | 8 | Empty | 320 | 0 |
  | 8 | In use | 320 | 0 |
  | 2 | Empty | 200 | 0 |
  | 1 | Empty | 100 | 0 |

**What it means, and this is a conclusion:** many processes that make shaders at once in one folder cause it. That is how our tests work. The app has its own folder, for itself
and one engine for each open project, so a person should meet it very rarely. For two engines at once, zero in 200 starts still allows up to about 1 in 67.

**What others say:** [rune#4074](https://redirect.github.com/anomalyco/rune/issues/4074) has the same place in Apple's code, with about 60 processes at once, and found no repair.
Apple's pages say that Metal keeps shaders by itself ([WWDC20](https://developer.apple.com/videos/play/wwdc2020/10615/)). Nothing was found there about several processes. wgpu and Bevy have no
report of it.

**What we do:** the app starts an engine again that ended like this, also one that ended before it joined, and the scene opens again. Tests hold both. Other ways are not used:

- Another folder for each engine needs a function of Metal that is not public, and `unsafe` code.
- Starting engines one after the other does not help, because an engine makes shaders later too, such as for a new material.
- A second try for our tests after such a signal could hide a fault of our own.

## Checkpoints

Read and measured on 2026-12-30, on macOS 27.2 with an M5 Pro, APFS and a virus scanner. Other work ran
on the computer, so the times are rough.

| Crate | Version | Licence | What it does for us, and who keeps it | What replacing it costs |
| --- | --- | --- | --- | --- |
| [`ignore`](https://docs.rs/ignore/0.4.35/ignore/) | 0.4.35 | Unlicense or MIT | The rules of `.gitignore`. Andrew Gallant, for ripgrep, and it was in `Cargo.lock` | One file |

**What Git offers,** in the manual of Git 2.54 and the source of
[2.98.0](https://github.com/git/git/tree/v2.98.0):

- With `GIT_DIR`, `GIT_WORK_TREE` and `GIT_INDEX_FILE`, `git add` records a folder in a store elsewhere. It
  still reads `.gitattributes` and goes into repositories inside the folder.
  <https://git-scm.com/docs/git#_the_git_repository>
- `git fast-import` takes contents from a program and reads no file of the project itself. It ran in a
  store of its own. <https://git-scm.com/docs/git-fast-import>
- A repository can use SHA-256 with `--object-format`, and cannot share objects with one that uses SHA-1.
  <https://git-scm.com/docs/git-init>
- Git has no empty folders. `git repack -a -d` writes a store again to free its room.
  <https://git-scm.com/docs/git-repack>
- A file that changes twice in one moment has the same size and time, so Git reads it again.
  <https://git-scm.com/docs/racy-git>
- The rules for ignored files: <https://git-scm.com/docs/gitignore>

**20,000 files and 13 models of 210 MB,** 3,056 MB together for ours. Git and `cp` got another project of
the same form, with 2.9 GB:

| Work | Time | The store after it |
| --- | --- | --- |
| `git add -A` with a store elsewhere | 63 s | 2.9 GB |
| `git fast-import`, SHA-256, without compression | 112 s | 2.8 GB |
| `git fast-import`, SHA-256, with compression 1 | 90 s | 2.8 GB |
| `git fast-import`, SHA-1, with compression 1 | 104 s | 2.8 GB |
| Copying all files with `cp -c`, which shares their room | 75 s | |
| Ours, the first checkpoint | 8 to 44 s | 3,063 MB |
| Ours, when nothing changed | 0.2 to 0.6 s | 3,063 MB |
| Ours, after ten small files and one model changed | 0.3 to 0.9 s | 3,273 MB |
| Ours, bringing those 11 back | 0.7 to 2.2 s | 3,273 MB |
| Ours, bringing all 20,013 back | 34 to 105 s | 3,271 MB |

`rustic_core` 0.15.0, in a release build with the second project and its usual settings:

| Work | Time | The store after it |
| --- | --- | --- |
| The first snapshot | 50 s | 2.8 GB |
| Nothing changed | 9 s | the same |
| After ten small files and one model changed | 1.7 s | 0.34 MB more |

Its [README](https://github.com/rustic-rs/rustic_core) calls it early, and
`commands/restore.rs` writes into the files that are there. The
[format of restic](https://github.com/restic/restic/blob/master/doc/design.rst) is always encrypted and cuts
a file into pieces of about 1 MiB. [`rustic_cdc`](https://crates.io/crates/rustic_cdc) 0.3.1 (MIT) does the
cutting alone, and had its last release in November 2024. For `gix` we read its
[list of what is done](https://github.com/GitoxideLabs/gitoxide/blob/main/crate-status.md).

The size of our store is that of its files. On APFS the models share their room with the project until one
of them changes. We did not measure how much that saves.
`cargo nextest run --release -p wrensmith_checkpoint --run-ignored only --no-capture size` measures again.

**What others do:**

- [Cline](https://docs.cline.bot/features/checkpoints) commits to a Git repository of its own after each
  step, and warns that this is slow and large in a large project.
- [bunshn](https://github.com/Bunshn/bunshn) does the same before and after each turn, with a limit of 60
  seconds for each Git command.
- [Claude Code](https://code.claude.com/docs/en/checkpointing) keeps the files that its own tools change,
  for 30 days. A file that only a command changed is not in it.

**From the systems:**

- `std::fs::copy` shares the room of a copy on APFS when the new name does not exist yet, and on Linux where
  the disk can. It opens by name and follows a link, so only Windows uses it. The others open the file once,
  and use `fclonefileat` and `FICLONE` of `rustix`. <https://doc.rust-lang.org/std/fs/fn.copy.html>, and `sys/fs/unix.rs` of Rust 1.101
- `CACHEDIR.TAG` marks a folder that a program can make again. Cargo writes one into `target`.
  <https://bford.info/cachedir/>
- Cargo builds a file again when it is newer than the last build, so a file that comes back gets the present
  time. We read it in
  [its source](https://github.com/rust-lang/cargo/blob/6b5fa4792/src/compiler/fingerprint/mod.rs).
- `rename(2)` of macOS and Linux exchanges two files in one step (`RENAME_SWAP`, `RENAME_EXCHANGE`) and can
  refuse a name that is taken. FAT and HFS+ on macOS answer that they cannot exchange. The safe calls are in
  [`rustix`](https://docs.rs/rustix/1.1.7/rustix/fs/fn.renameat_with.html).
  <https://man7.org/linux/man-pages/man2/rename.2.html>, and `renamex_np(2)` of macOS 27.2
- `ReplaceFileW` keeps the old file under a second name, and gives the new one the access list and the
  streams of the old one. After error 1177 the old file has its second name already.
  <https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-replacefilew>
- `MoveFileExW` without a flag refuses a name that is taken. [`winsafe`](https://crates.io/crates/winsafe) has
  both. <https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-movefileexw>
- `clonefile(2)` of macOS copies the marks of a locked file, so nobody can remove such a copy.
- The standard library tells the moment of the last change of a file on Windows only in its nightly version.
  <https://github.com/rust-lang/rust/issues/121478>
- Windows makes a symbolic link only with a right that most users get through its developer mode.
  <https://learn.microsoft.com/en-us/windows/win32/fileio/creating-symbolic-links>

### A second name for a file

Read on 2026-12-31, for the copy of a store of checkpoints.

- **Rust 1.101:** `std::fs::hard_link` calls `CreateHardLink` on Windows and `linkat` on macOS and Linux. Both
  names have to be on one disk. <https://doc.rust-lang.org/std/fs/fn.hard_link.html>
- **Windows:** NTFS has hard links, at most 1,023 for a file. FAT32, exFAT and ReFS have none. Deleting one name
  leaves the others.
  <https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-createhardlinkw>
  <https://learn.microsoft.com/en-us/windows/win32/fileio/filesystem-functionality-comparison>
- **Linux:** a disk without them answers `EPERM`, and one with the most of them `EMLINK`.
  <https://man7.org/linux/man-pages/man2/link.2.html>
- **macOS 27.2:** `link(2)` makes a second name for the same file, and deleting the first one leaves the
  second.

### The number of a file on Windows

Read and tried on 2026-12-31, on `windows-latest` of GitHub with Defender on and off, for the question whether a
file changed.

- `GetFileInformationByHandle` gives 64 bits. On NTFS a file keeps them until it is deleted. ReFS has 128 bits, and
  the 64 are "not guaranteed to be unique" there. On FAT they are the place of the entry in the folder, and can
  change with a new name.
  <https://learn.microsoft.com/en-us/windows/win32/api/fileapi/ns-fileapi-by_handle_file_information>
- A disk without such a number says 0. All ones stand for a file for which there is no unique one. Both have to
  be ignored.
  <https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-fscc/2d3333fe-fc98-4a6f-98a2-4bb805aff407>
- On a network the answer can fail or have only a part.
  <https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getfileinformationbyhandle>
- **Tried:** two files with the same size and times on NTFS, ReFS, FAT32, exFAT, and a share of the same computer
  that lies on NTFS and on FAT32. On NTFS, ReFS and the share on NTFS each file kept its number when it got
  the name of the other. On FAT32 and exFAT it got a new one. A share says which kind of disk it lies on.
- **Not tried:** a share of another computer or of Samba, and a file on ReFS without a unique number.
- Asking for the number of 20,000 files took 0.3 seconds, with Defender on and off: a checkpoint without any
  change took 1.55 seconds in place of 1.25.

## The text of scenes

Read on 30 December 2026, in `main` of Bevy at `dcba42879860faf8513a4b53c1cc2b8b04567c04` and in version
0.20.1. We also ran the reader. [ADR 0042](adr/0042-scene-document.md) has the state of each change.

- The reader for files is the crate `bevy_bsn`, merged as `81f440285` on 15 October 2026. Nothing in
  its folder changed since. There is no loader and no writer for it.
  <https://github.com/bevyengine/bevy/pull/26043>
- It has no comments, no `@` and `~`, no types in `<...>`, no `#Name` as a value, no values in round
  brackets without a type, and no ranges. The macro has them all.
  <https://docs.rs/bevy/0.20.1/bevy/scene/macro.bsn.html>
- `-5` and `1e5` are refused, `1.0e999` becomes endless, and `trueish` becomes two signs. `\x` before
  a letter of more than one byte can end the program. What is left over at the end is passed over
  without a word. The open repairs are #27278, #27279 and #27280.
- Neither the reader nor the macro has a form for a list of values, such as the points of a path.
- The documentation says that files will not hold expressions of Rust, and that a name with a space
  goes into the component `Name`. All names in one file belong together.
- A thing in a scene has no lasting id. `#Name` counts only while a scene is made.
- The macro takes commas and round brackets around things, and warns that they go. We refuse both and
  say so.

How long a scene takes, with 100,000 things in 15 MB, on 31 December 2026 on a MacBook with an M5 Pro that was
busy with other builds. The example that measured it is gone.

| What | Time |
| --- | --- |
| Open, or read by `wrensmith_bsn` alone | 0.14 s |
| Write as text | 12 ms |
| Set one value, the first time | 0.1 ms |
| A step of a drag, of 1,000 | 4 microseconds, 29 at most |
| Set a value of all things, and undo | 0.46 s, 0.06 s |
| Duplicate one thing, which counts all names once | 38 ms |
| Rename one thing after that | 0.03 ms |
| 100 new names in one command, which counts all names once | 40 ms |
| Add 100 things, or duplicate 200, after that | 0.3 ms, 10 ms |
| Paste 10,000 things with one name into an empty scene | 33 ms |
| Duplicate 10,001 things | 47 ms |
| Move half of the things | 0.31 s |
| Remove all things, and undo | 0.09 s, 0.05 s |
| Read the file again with one new thing | 0.40 s |
| Make recovery data after the last removal, and open it | 0.03 s, 0.26 s |

Before the names were counted, 8,000 duplicates took 44 s, and 200 of them in this scene 6.6 s.

An open scene of this size takes 252 MB at most while it opens, with its text of 15 MB counted.

### Lists of values in a `.bsn` file

Read on 2 January 2027, in `main` of Bevy at `2ff3ec1f6`, and in `bevy_reflect` 0.20.1, the version that we use.

- A value of a file is a number, `true` or `false`, a text, or a type with its values. There is none for a list.
  <https://github.com/bevyengine/bevy/blob/2ff3ec1f6/crates/bevy_bsn/src/types.rs>
- A type takes any number of values without names, also none. So `wrensmith_loader::List(1, 2)` and
  `wrensmith_loader::List()` are read, and we ran Bevy's reader on them. Its `parse.rs` is the same there as in the copy in our
  tests, which is from `81f440285`.
- `[#A, #B]` can stand in the macro since #26056, as what a function takes, and not in a file.
- #27302 asks for lists in the macro. It was open and had no answer.
  <https://github.com/bevyengine/bevy/issues/27302>
- `list_try_apply` keeps the rows of a longer list, while the same for maps and sets takes them out.
  <https://docs.rs/bevy_reflect/0.20.1/bevy_reflect/list/fn.list_try_apply.html>
- `SmallVec` and arrays register no `ReflectFromReflect`. The layers of a camera are a `SmallVec`.

## Scenes in a game

Read on 30 December 2026 in the source of Bevy 0.20.1, and tried with it. [ADR 0049](adr/0049-scenes-in-games.md)
has the decision.

- `bevy_scene` spawns a file that `bsn!` names, or a `ScenePatchInstance`, when its `ScenePatch` is loaded. It has no
  loader that makes one from a file. <https://docs.rs/bevy_scene/0.20.1/bevy_scene/>
- After a file changed, Bevy loads it again and leaves the things that were spawned as they are.
- `AssetServer` panics when it is asked for a file of a type whose plugin is missing, and has no question for it.
  With `reflect_auto_register` the components of that plugin are known all the same.
  `get_asset_loader_with_extension` says whether a kind of file has a loader.
- A child gets its place on the screen only when everything around it has a `Transform`.
  <https://bevy.org/learn/errors/b0004/>
- The watcher of files waits 300 ms for more changes. On a Mac with a load of 30 to 35, a changed file often did
  not show within 4 seconds. So only one of our tests uses the real watcher.
- A watcher can lose changes, and each system says that the program then has to look at everything again: macOS with
  `kFSEventStreamEventFlagMustScanSubDirs` (`FSEvents.h` of the SDK), Linux with `IN_Q_OVERFLOW`
  ([inotify(7)](https://man7.org/linux/man-pages/man7/inotify.7.html)). Bevy does not do that. Looked at on 2027-01-01:
  - `notify` 8.2.2, which Bevy 0.20.1 uses, hands both on as an event of the kind `Other` with `Flag::Rescan`.
    [`file_watcher.rs`](https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_asset/src/io/file/file_watcher.rs)
    passes over that kind, and `AssetSourceEvent` has none for it. The main branch of Bevy does the same.
  - On Windows that version makes no such event for a full buffer
    ([#1092](https://github.com/notify-rs/notify/issues/1092)). `notify` 9 does.
  - We let every event on macOS arrive with that flag, with a changed copy of `notify`. Our loader then showed no change
    in 241 seconds, and with the events as they are it took 1.4 seconds.
- A busy Mac is also late without that flag. With `notify` 8.2.2, macOS 27.2 and a load of one minute between 14 and 50 on 2027-01-01,
  one file was swapped every 8 seconds, 25 times. In 3 of these times nothing came, and in the others the first news
  took up to 7 seconds. The flag never came. News can belong to an earlier swap, so this does not say which ones were lost.
- Cargo takes a crate from a Git repository by its name, and writes the commit into `Cargo.lock`.
  <https://doc.rust-lang.org/cargo/reference/specifying-dependencies.html#specifying-dependencies-from-git-repositories>

## The server of SonarQube Cloud for AI tools

Checked on 30 December 2026. `.mcp.json` holds the address of Sonar's own server and no key. Each person
signs in with their own account, and the AI tool can do what that person can do. Claude Code is on Sonar's
list of programs that can sign in this way.

- <https://docs.sonarsource.com/sonarqube-mcp-server/setup/sonarqube-cloud-hosted>
- It can also change something: `change_sonar_issue_status` and `change_security_hotspot_status` close a
  warning. The owner says yes to each one first.
  <https://docs.sonarsource.com/sonarqube-mcp-server/reference/tools>

## The Figma server for AI tools

Checked on 30 December 2026. `.mcp.json` holds the address of Figma's own server and no key. Each person signs
in with their own account.

- The server can read a file, and it can write layers into one.
  <https://developers.figma.com/docs/figma-mcp-server/tools-and-prompts/>
- A Starter plan, and a View or Collab seat, may read 20 times a month. Some tools that write do not count.
  <https://developers.figma.com/docs/figma-mcp-server/rate-limits-access/>
- A file can be opened to anyone, to view or to edit.
  <https://help.figma.com/hc/en-us/articles/360040531773-Share-files-and-prototypes>

## Numbers of folders on FAT and exFAT

Read on 2026-12-30.

- The source of Linux 6.12 for [exFAT](https://github.com/torvalds/linux/blob/v6.12/fs/exfat/super.c) and
  [FAT](https://github.com/torvalds/linux/blob/v6.12/fs/fat/inode.c): the first folder always has the
  number 1, and the others get one with `iunique` when they are read. On exFAT the first folder is born
  when the disk is connected. FAT gives it no moment.
- On macOS the first folder of each such disk has the same number, and no moment that means anything.
  Seen on real disks.

## Disks for the tests

Read on 2026-12-30. The tests of the checkpoints make their disks themselves.

- macOS: `hdiutil`. macOS 27 says that `diskutil image` takes its place. The computers of GitHub have
  [macOS 26](https://github.com/actions/runner-images/blob/main/README.md), so the tests stay with it.
- Linux: [`mount`](https://man7.org/linux/man-pages/man8/mount.8.html) with a file, which needs the
  administrator.
- Windows: [`diskpart`](https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/diskpart)
  with `create vdisk` and
  [`assign mount`](https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/assign).
- GitHub gives `sudo` without a password on Linux and macOS, and the rights of an administrator on
  [Windows](https://docs.github.com/en/actions/reference/runners/github-hosted-runners).
- [nextest](https://nexte.st/docs/configuration/test-groups/) has test groups, and one of them lets one
  disk test run at a time.

## Exchanging two files on macOS

Tried on 2026-12-30 with a small program, on the computers of GitHub and on a Mac of ours.
It asked each disk to exchange two files with `renameatx_np` and `RENAME_SWAP`.

| macOS | FAT | exFAT | HFS+ | APFS |
|---|---|---|---|---|
| 15.8.3, 26.7.3, 27.0.1 | **The old file is gone, and the answer is that all went well** | Refused | Refused | Done |
| 27.2 | Refused | Refused | Refused | Done |

- `RENAME_EXCL` refused a place where a file was already, on all of them. A file that comes in the same
  moment was not tried this way. FAT before 27.2 does not promise the flag and still says that it moved the
  file, so it possibly only looks first.
- What the disk promises was right on every version. `getattrlist(2)` tells it, and Foundation too:
  [`volumeSupportsSwapRenamingKey`](https://developer.apple.com/documentation/foundation/nsurlvolumesupportsswaprenamingkey).
  We ask Foundation, because `objc2-foundation` has a safe call for it and `getattrlist` needs unsafe code.
  A list of the kinds that can do it would work too, but it would say nothing about a network disk.
- The rule of Apple in `rename(2)` is to use the flag where the disk supports it. So we ask first.

## Telling a disk apart from another one

Tried on 2026-12-30 with images of disks on macOS 27.2, two of each kind. The rest is from the pages named.

- On FAT and exFAT the first folder of a disk always has the same number, and no real moment when it was made.
  The next folder had the number 2 on both disks with FAT and 6 on both with exFAT.
- On APFS and HFS+ a project that `ditto`, `cp -Rp` or `rsync -a` copied to a new disk had the same number on
  both disks, and the same moment with its fractions. Plain `cp -R` makes a new moment.
- macOS gives each disk a UUID:
  [`NSURLVolumeUUIDStringKey`](https://developer.apple.com/documentation/foundation/nsurlvolumeuuidstringkey).
  `objc2-foundation` has a safe call for it. On FAT it follows from the 32-bit number of the disk, which
  anybody can set, and with the number 0 there is none.
- macOS can give the number of a disk (`st_dev`) to the next one after the first is gone. The file of the disk
  in `/dev` got another number of its own each time that a disk was connected: 42073, 42077 and 42081, always
  as `/dev/disk8`. No page of Apple promises it.
- `f_fsid` of `statfs(2)` holds the folded UUID on
  [ext4](https://github.com/torvalds/linux/blob/v6.12/fs/ext4/super.c),
  [Btrfs](https://github.com/torvalds/linux/blob/v6.12/fs/btrfs/super.c) and
  [tmpfs](https://github.com/torvalds/linux/blob/v6.12/mm/shmem.c). On
  [XFS](https://github.com/torvalds/linux/blob/v6.12/fs/xfs/xfs_super.c), f2fs and FAT it is the number of the
  device, which another disk can get. Nobody needs rights to ask. `/dev/disk/by-uuid` has the UUID of XFS and
  f2fs, and needs `udev`. With Linux 7.0 on a computer of GitHub two disks with XFS had the same `f_fsid`, two
  with f2fs too, and each had its own name in that list. Two with Btrfs had their own `f_fsid`. `FS_IOC_GETFSUUID` tells it from Linux 6.9 on, and needs unsafe code.
- `mkfs.ext4` gives the first folder a moment in whole seconds, so two new disks can look the same without the
  UUID. That happened on a computer of GitHub with Ubuntu 26.04.
- Linux makes up the number of a folder on
  [FAT](https://github.com/torvalds/linux/blob/v6.12/fs/fat/inode.c) and
  [exFAT](https://github.com/torvalds/linux/blob/v6.12/fs/exfat/inode.c) each time that it reads the folder. That
  can happen while the disk stays connected. The next part says what is steady there. The first folder of a
  disk has no moment on FAT, and the moment of connecting on
  [exFAT](https://github.com/torvalds/linux/blob/v6.12/fs/exfat/super.c).
- [OpenZFS](https://github.com/openzfs/zfs/blob/zfs-2.3.4/module/os/linux/zfs/zfs_vfsops.c) puts the number
  `ds_fsid_guid` into `f_fsid` (looked up on 2026-12-31). It is random, has 56 bits, and
  [stays on the disk](https://github.com/openzfs/zfs/blob/zfs-2.3.4/module/zfs/dsl_dataset.c) for each file
  system of a pool. When two have the same one at the same time, the second gets another random number. So
  a project there is known again, and at worst the app asks once more. We did not try it on a real pool.
- Linux 6.8 has `STATX_MNT_ID_UNIQUE`, a number for each time that a disk is connected, which it never uses
  twice while the computer runs. An older one gives the number of `STATX_MNT_ID` to the next disk.
  <https://man7.org/linux/man-pages/man2/statx.2.html>
- Windows shows a whole disk at a folder as a link to `\\?\Volume{GUID}\`.
  <https://learn.microsoft.com/en-us/windows/win32/fileio/volume-mount-points>
- A folder of WSL, as `\\wsl.localhost\Ubuntu-24.04`, has the number 0 for its disk on Windows. A shared folder
  has the number of the disk that it lies on. Tried on 2026-12-31 on `windows-latest`, with a share of the
  computer itself. A shared folder of a virtual machine was not tried.
- The 64-bit number of a folder on Windows may not be unique on ReFS.
  <https://learn.microsoft.com/en-us/windows/win32/api/fileapi/ns-fileapi-by_handle_file_information>

## What keeps a folder the same on Linux

Measured on 2026-12-31 on computers of GitHub with Ubuntu 24.04 and 26.04, both with Linux 7.0. Each kind of
disk had two folders. We made a file, moved one in, let Linux forget its folders with
[`drop_caches`](https://docs.kernel.org/admin-guide/sysctl/vm.html#drop-caches), renamed a folder, and let two
change places.

| Disk | Number after forgetting | Moment when it was made |
|---|---|---|
| exFAT | **Another one each time** | **Moves when a file is moved into the folder** |
| FAT (`vfat`) | **Another one each time** | Steady |
| exFAT with `exfat-fuse` | **Another one each time** | None |
| NTFS with `ntfs-3g`, f2fs | Steady | None |
| NTFS with `ntfs3`, XFS, Btrfs, ext4 | Steady | Steady |

- The moment moves because `exfat_rename` sets `i_crtime` of the folder that gets the file, in
  [line 1339 of v6.8](https://github.com/torvalds/linux/blob/v6.8/fs/exfat/namei.c#L1339) and
  [line 1271 of v7.0](https://github.com/torvalds/linux/blob/v7.0/fs/exfat/namei.c#L1271). FAT has no such line.
  Cargo saves `Cargo.lock` by moving it into place, so a first build is enough.
- FAT has the moment in steps of 10 milliseconds, so two folders can share it.
- **A held folder keeps its number, on all of them.** An open folder does it, also one that is open with `O_PATH`,
  and a watch of [inotify](https://man7.org/linux/man-pages/man7/inotify.7.html) too. With an open folder `umount`
  says "target is busy". With a watch it works, and the watch says `IN_UNMOUNT` and then `IN_IGNORED`.
- After the disk was away, a folder on exFAT and FAT has another number, held or not, and every connection has a
  new number.
- A person has at most
  [`max_user_instances`](https://man7.org/linux/man-pages/man7/inotify.7.html) of inotify, often 128.

## Packages of Ubuntu in the checks

Read and tried on 31 December 2026, on `ubuntu-24.04` and `ubuntu-26.04` of GitHub (apt 2.8 and 3), after a job got 102 MB at 89 kB a second and was
stopped after 20 minutes.

- **What GitHub does.** Its computers have a [list of servers](https://github.com/actions/runner-images/blob/main/images/ubuntu/scripts/build/configure-apt-sources.sh)
  with the one of Azure first, and [15 seconds of silence and one new try](https://github.com/actions/runner-images/blob/main/images/ubuntu/scripts/build/configure-apt.sh).
  So apt leaves a server that is silent. We found no setting for the least speed, and a slow server keeps the job. `timeout` ends it.
- **What is large.** Of the 102 MB, Noto CJK is 61, Mesa 23 and Noto Core 13. `open_window` needs the letters and the driver. No crate
  of the app links OpenSSL, zstd, ALSA, Wayland or `libX11-xcb`, so their five packages went from its list. The app builds, passes its
  tests and opens without them.
- **What apt checks.** For a package that lies in its own folder already, it compares only the size (`pkgAcqArchive` in
  [`acquire-item.cc`](https://github.com/Debian/apt/blob/3.1.0/apt-pkg/acquire-item.cc)). From a source `file:` it checks the hash. We changed
  one byte of a package, of a list and of `InRelease`, without a network: "Hash Sum mismatch" twice, and "BADSIG".
- **The lists have to stay as they came.** apt unpacks them, and 24.04 packs them again as lz4, and the signature covers neither there.
  [`KeepCompressedAs` and `CompressionTypes`](https://github.com/Debian/apt/blob/main/doc/acquire-additional-files.md) keep them as `xz`.
- **Who can change the cache.** One that a pull request makes "can only be restored by re-runs of the pull request", and not by the
  base branch. Any job on `main` can write there, and unpacking a cache can write any file of a job, so apt's check does not help against
  somebody who has that. <https://docs.github.com/en/actions/reference/workflows-and-actions/dependency-caching>
- **The lists never end by themselves.** `InRelease` of Ubuntu has a `Date` and no `Valid-Until`, so apt takes an old mirror without a word. We
  make it new each night, and a job warns when it is older than 14 days.
- **What a folder can do.** [sources.list(5)](https://manpages.ubuntu.com/manpages/resolute/man5/sources.list.5.html) knows `Trusted: yes`, which turns the check of the
  signature off. So no name from the cache goes into that file, only `main` and `universe`.
- **A download of the cache that hangs** ends after ten minutes, or after `SEGMENT_DOWNLOAD_TIMEOUT_MINS`.
  <https://github.com/actions/cache/blob/main/tips-and-workarounds.md>
- **The time** for the packages of the job `test`: 11 to 28 seconds in five runs before, and 12 to 35 from the mirror without a network. So a good day
  gets no faster. With 400 kB a second from the first server it took 151 seconds, and with 90 kB from each it stopped after 360 with its message.
- **Not used:** an image of our own for the jobs (`container:`), because we would have to look after it and the jobs mount disks. The
  [snapshots of Ubuntu](https://snapshot.ubuntu.com) fix the versions and need the network as well.

## What the caches of the checks hold

Read and measured on 31 December 2026, with Cargo 1.101 and `rust-cache` 2.9.3.

- **Where the room went.** The caches had 10.51 of the 10 GB that GitHub gives. The set of `test` on Linux had 6.4 GB of builds, and 2.2 GB with each library once.
  876 of its 1182 libraries were from the day before.
- **Why.** Since Cargo 1.100 each build stands in `build/<library>/<hash>`, and the [layout is internal to Cargo](https://doc.rust-lang.org/cargo/reference/build-cache.html).
  [`cleanup.ts`](https://github.com/Swatinem/rust-cache/blob/d1527c8f67ef9af357290475d4af4b0fab8f12e0/src/cleanup.ts) keeps a folder with the name of a library that is in use, with
  every hash in it, and looks at the age of the outer folder only. 2.9.3 is the newest release.
- **What tells the old ones.** [`--message-format=json`](https://doc.rust-lang.org/cargo/reference/external-tools.html#artifact-messages) names every file of a build, also those that
  Cargo did not build again. We moved the others away and built again: no library was compiled. The builds of `test` on Linux went from 1.95 to 0.87 GB, packed and with our own
  crates, which `rust-cache` leaves out.
- **Each set also has the crates that Cargo downloaded**, 240 MB packed. We found no setting that shares them between jobs.
- **Not used:** [`cargo clean gc --max-build-age`](https://doc.rust-lang.org/nightly/cargo/reference/unstable.html#gc) deletes builds that were not used for some time. It needs `-Zgc`, which
  only the nightly Cargo has. When it is stable, it can take the place of our script. A key with the hash of `Cargo.lock` in front keeps the sets small as well, but then a pull
  request that changes one library builds all of them.

## Pictures and reports with a pull request

Read on 2026-12-30: [the announcement](https://github.blog/changelog/2026-12-15-pull-request-artifacts-public-preview/),
[how to add one](https://docs.github.com/en/pull-requests/how-tos/review-pull-requests/adding-artifacts-to-a-pull-request)
and [the reference](https://docs.github.com/en/pull-requests/reference/pull-request-artifacts).

- A pull request has an Artifacts tab with reports in Markdown or HTML, each for one commit. It is a
  public preview and can change. Each person turns it on under Feature preview.
- `github/gh-pr-artifact` 0.5.1 is GitHub's own extension (MIT), and works with `gh` 2.0 and later.
- An artifact has nothing to do with the artifacts of GitHub Actions, which are files of a run.

## Names for settings

Read on 2026-12-30.

- Godot 4.8: [EditorSettings](https://docs.godotengine.org/en/stable/classes/class_editorsettings.html)
  "holds the project-independent editor settings", in the menu "Editor Settings".
  [Project Settings](https://docs.godotengine.org/en/stable/tutorials/editor/project_settings.html)
  stand in `project.godot`.
- Unreal Engine 5.9:
  [Editor Preferences](https://dev.epicgames.com/documentation/en-us/unreal-engine/cinematic-editor-and-project-settings-in-unreal-engine)
  count on your own computer only. Project Settings count for everybody.
- Unity 6.7:
  [Preferences](https://docs.unity.com/en-us/engine/current/manual/unity-editor/editor-settings-reference/preferences)
  are personal and "apply to your computer across all projects". On macOS the item is "Settings".
  Project Settings are a window of their own.
- [Apple](https://developer.apple.com/design/human-interface-guidelines/settings): the item is
  "Settings" in the menu of the app, people expect Command and comma, and options of one document go
  in another menu.

## Several things in other editors

Looked at on 2027-01-02.

- Unity 6.5 shows the components that all selected things have, and a message when some are hidden. A value that differs
  is a dash. A right-click on the name of a value sets it to that of one of them.
  <https://docs.unity.com/en-us/engine/6000.5/manual/unity-editor/editor-windows-views-reference/using-the-inspector/inspector-items>
- Unreal Engine says "Multiple Values" in such a field, and a number that you enter replaces the value of all.
  <https://dev.epicgames.com/documentation/en-us/unreal-engine/transforming-actors-in-unreal-engine>
- Godot 4.5 lists what all of them have and shows the value of the first one, without a mark.
  <https://github.com/godotengine/godot/blob/4.5-stable/editor/inspector/multi_node_edit.cpp>
- Blender 4.5 lines up the one side, the middle or the other side along an axis of the world. The manual refused our
  reader, so this comes from the summary of a search.
  <https://docs.blender.org/manual/en/4.5/scene_layout/object/editing/transform/align_objects.html>

## Views of files in other programs

Looked at on 2027-01-02, for the views of the assets.

- Unreal Engine has Tiles, List and Columns, and five sizes from Tiny to Huge, all in the menu Settings.
  <https://dev.epicgames.com/documentation/en-us/unreal-engine/content-browser-settings-in-unreal-engine>
- Unity has a slider at the bottom of the window. All the way to the left it shows a list.
  <https://docs.unity.com/en-us/engine/current/manual/unity-editor/editor-windows-views-reference/project-view>
- Godot 4.5 has one button between "a grid of thumbnails" and "a list". The size is in the settings of the editor.
  <https://github.com/godotengine/godot/blob/4.5-stable/editor/docks/filesystem_dock.cpp>
- The Finder has Icon, List, Column and Gallery, and a slider "Icon size" in its view options.
  <https://support.apple.com/guide/mac-help/mchldaafb302/mac>

## Words for the trash

Read on 2027-01-02. Each system has its own word for the place where a deleted file waits:

| System | Word | Page |
|---|---|---|
| Windows | Recycle Bin | [`SHFILEOPSTRUCTW`](https://learn.microsoft.com/en-us/windows/win32/api/shellapi/ns-shellapi-shfileopstructw) |
| macOS | Trash | [Delete files and folders on Mac](https://support.apple.com/guide/mac-help/delete-files-and-folders-on-mac-mchlp1093/mac) |
| Linux with GNOME | Trash | [Delete files and folders](https://help.gnome.org/gnome-help/files-delete.html) |

## Names of games and packages

Read on 2027-01-01.

- Cargo allows letters, digits, `-` and `_` in the name of a package, and `cargo new` wants a name that Rust can use for
  a crate. [Source](https://doc.rust-lang.org/cargo/reference/manifest.html#the-name-field)
- Cargo ignores the table `package.metadata` and leaves it to other tools.
  [Source](https://doc.rust-lang.org/cargo/reference/manifest.html#the-metadata-table)
- Windows keeps `CON`, `PRN`, `AUX`, `NUL`, `COM1` to `COM9` and `LPT1` to `LPT9`, also with ¹, ² or ³ as the digit.
  [Source](https://learn.microsoft.com/en-us/windows/win32/fileio/naming-a-file)
- `deunicode` 1.6.2 (BSD-3-Clause) writes any text with the letters of ASCII: "Æneid" becomes "AEneid". It reads Japanese signs the
  Chinese way. [Source](https://docs.rs/deunicode/1.6.2/deunicode/)
- `heck`, which is in our tree, only divides a name into words. It keeps letters that Rust does not have.

## Games for the web, phones and headsets

Read on 31 December 2026 for [ADR 0052](adr/0052-games-for-web-and-phones.md), in the source of Bevy 0.20.1 and on the pages named here.
Nothing was built or run for these systems. "Summary" means that a search showed the text and the page itself was not opened.

**What Bevy has**

- [bevy.org](https://bevy.org/) names Windows, macOS, Linux, web, iOS and Android. The steps are in the
  [README of the examples](https://github.com/bevyengine/bevy/blob/v0.20.1/examples/README.md). WebGPU is "currently experimental".
- Its [checks](https://github.com/bevyengine/bevy/blob/v0.20.1/.github/workflows/validation-jobs.yml) build the example for Android, install the
  one for iOS in a simulator, and run four examples in Chromium and Firefox. They use no real phone.
- Its [Android project](https://github.com/bevyengine/bevy/blob/v0.20.1/examples/mobile/android_example/app/build.gradle) has `targetSdk 33` and the Android
  Gradle Plugin 8.4.0. Both are too old for Google Play today.
- A game has to name `android-game-activity` or `android-native-activity`. Neither is in the default features, and
  `android-activity` 0.6.2 does not compile without one.
- Automatic registration of types works on Android, iOS and WebAssembly, says
  [`bevy_reflect`](https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_reflect/src/lib.rs). Our loader needs it.

**What is open or missing in 0.20.1**

| Subject | State |
| --- | --- |
| New Android phones | Galaxy S25 Ultra hangs ([26691](https://redirect.github.com/bevyengine/bevy/issues/26691)), Pixel 10 crashes ([23754](https://redirect.github.com/bevyengine/bevy/issues/23754)), Pixel 11 Pro XL stops before the first picture ([25788](https://redirect.github.com/bevyengine/bevy/issues/25788), reported for 0.19.1) |
| Shadows and MSAA on Android | Off in the example, because some devices crash ([8214](https://redirect.github.com/bevyengine/bevy/issues/8214), [8229](https://redirect.github.com/bevyengine/bevy/issues/8229)) |
| Keyboard on the screen | Missing on phones ([13822](https://redirect.github.com/bevyengine/bevy/issues/13822)) |
| Safe areas | Missing ([23003](https://redirect.github.com/bevyengine/bevy/issues/23003)). `bevy_ios_safearea` 0.8.0 has them for iOS |
| Controllers | `gilrs-core` 0.6.8 has nothing for Android and iOS |
| Saved settings | `bevy_settings` finds no folder on phones ([25606](https://redirect.github.com/bevyengine/bevy/issues/25606)). A change was merged on 30 December and is in no release ([26303](https://redirect.github.com/bevyengine/bevy/pull/26303)) |
| Changed assets on Android | ["Watching for changes is not supported"](https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_asset/src/io/android.rs) |
| Web | One thread, so sound can stutter. One build has WebGL2 or WebGPU and never both ([13168](https://redirect.github.com/bevyengine/bevy/issues/13168)) |
| Apple TV | An open wish ([13058](https://redirect.github.com/bevyengine/bevy/issues/13058)) |

**Tools**

| Tool | Newest | Licence | Use |
| --- | --- | --- | --- |
| [`cargo-ndk`](https://github.com/bbqsrc/cargo-ndk) | 4.1.2, August 2025 | MIT or Apache-2.0 | Yes. Bevy's own steps use it, and it asks for pages of 16 KB |
| [`wasm-bindgen`](https://github.com/wasm-bindgen/wasm-bindgen) | 0.2.132, December 2026 | MIT or Apache-2.0 | Yes |
| [Bevy CLI](https://github.com/TheBevyFlock/bevy_cli) | 0.1.0-alpha.2, September 2025 | MIT or Apache-2.0 | To be tried for the web. It calls itself unofficial, and has nothing for phones |
| [`cargo-mobile2`](https://github.com/tauri-apps/cargo-mobile2) | 0.23.0, November 2026 | MIT or Apache-2.0 | No. "We currently cannot offer support or fix issues for uses outside of Tauri" |
| [`cargo-apk`](https://github.com/rust-mobile/cargo-apk) | 0.11.0, December 2026 | MIT or Apache-2.0 | No. Bevy calls it deprecated |
| [`bevy_mod_openxr`](https://github.com/awtterpip/bevy_oxr) | 0.6.0, June 2026 | MIT or Apache-2.0 | Later. It is for Bevy 0.19, and [0.20 is an open pull request](https://redirect.github.com/awtterpip/bevy_oxr/pull/212) |

**Rules and costs**

- Google Play: [25 USD once](https://support.google.com/googleplay/android-developer/answer/6112435), an
  [app bundle](https://developer.android.com/guide/app-bundle), and [API 36](https://developer.android.com/google/play/requirements/target-sdk) since 31 August 2026.
  From 1 February 2027 it refuses updates without [pages of 16 KB](https://developer.android.com/guide/practices/page-sizes). A new personal account needs
  [12 testers for 14 days](https://support.google.com/googleplay/android-developer/answer/14151465).
- Google [checks who makes an app](https://developer.android.com/developer-verification/guides/faq) also outside its store, since 30 September 2026 in some
  countries and in 2027 everywhere. `adb` stays free of it.
- The Android tools need about 1.0 GB on Windows and Linux and 1.3 GB on macOS, by Google's
  [list of packages](https://dl.google.com/android/repository/repository2-3.xml), without Java, Gradle and Rust. Android Studio is not needed.
- Apple: [99 USD a year](https://developer.apple.com/programs/enroll/) for the store and TestFlight. Without it a game runs on your own device
  [for 7 days](https://developer.apple.com/support/compare-memberships/). [Xcode 27](https://developer.apple.com/support/xcode/) needs macOS 26.6.
- The [agreement for Xcode](https://www.apple.com/legal/sla/docs/xcode.pdf) (EA2002, 2.7) forbids to "install, use or run the Apple Software" on a computer that is
  not Apple's. GitHub has Macs with Xcode 27 under the label
  [`xcode-27`](https://github.com/actions/runner-images/blob/main/images/macos/xcode-27-arm64-Readme.md).
- With [Play App Signing](https://developer.android.com/studio/publish/app-signing) Google keeps the real key, and a lost upload key can be replaced.

**Pictures.** Bevy packs them as BCn, or as ASTC when the variable `BEVY_COMPRESSED_IMAGE_SAVER_ASTC` is set
([note](https://github.com/bevyengine/bevy/blob/v0.20.1/_release-content/release-notes/compressed_image_saver.md)). The choice counts for a whole run. For the web Bevy
advises Basis Universal. ASTC works on [more than 80 % of Android devices](https://developer.android.com/guide/playcore/asset-delivery/texture-compression).

**Our crates.** By `cargo tree --target`, `wrensmith_bsn` and `wrensmith_loader` bring only Rust code and Bevy on Android, iOS and the web.
`wrensmith_link` uses a Unix socket on the same computer, so it cannot reach a phone.

**Folders for Gradle and Xcode in other tools.** Expo [makes them again and ignores them in Git](https://docs.expo.dev/workflow/continuous-native-generation/). Tauri
[makes them once](https://v2.tauri.app/start/project-structure/). Godot puts a Gradle project
[into the game](https://docs.godotengine.org/en/stable/tutorials/export/android_gradle_build.html) when somebody needs it.

**Consoles.** Godot received finished code for consoles on
[4 December 2026](https://godotengine.org/article/godot-foundation-receives-donation-of-console-porting-technology-from-w4-games), and gives it only to developers
with a licence of the maker. Microsoft's console tools come "under confidential license" (summary of its
[GDK pages](https://learn.microsoft.com/en-us/gaming/gdk/docs/gdk-dev/development-downloads/access-resources?view=gdk-2604)).

## Wrensmith on ARM

Read on 31 December 2026 for [ADR 0053](adr/0053-wrensmith-on-arm.md). Nothing was built or run.

| Part | Windows on ARM | Linux on ARM |
| --- | --- | --- |
| [Rust](https://doc.rust-lang.org/stable/rustc/platform-support.html) | Tier 1 with host tools | Tier 1 with host tools |
| [wgpu 30.0.2](https://github.com/gfx-rs/wgpu/blob/v30.0.2/.github/workflows/ci.yml) | Tier 2 | Tier 1 |
| Bevy 0.20.1, GPUI 0.3.0, GPUI Kit 1.2.0 | Not in their checks. [Zed 1.33.0](https://github.com/zed-industries/zed/releases/tag/v1.33.0) ships with GPUI for it | The same |
| [Blender 5.3.1](https://download.blender.org/release/Blender5.3/) | Yes | No download |
| [Claude Code](https://code.claude.com/docs/en/setup), [Codex 0.180.0](https://github.com/openai/codex/releases/tag/rust-v0.180.0) | Yes | Yes |
| [Antigravity](https://antigravity.google/download) | The app. The page names no processor for the CLI | The same |
| WiX 7.0.1, `appimagetool` 1.9.1 | [Knows ARM64](https://github.com/wixtoolset/wix/blob/v7.0.1/src/api/wix/WixToolset.Data/Platform.cs) | [Has an `aarch64` file](https://github.com/AppImage/appimagetool/releases/tag/1.9.1) |

- **Our `Cargo.lock`.** `cargo tree` for both programs gives nearly the same crates as for x86-64. Of C code, Windows has only `blake3`, which has its own for ARM.
  `ring` and `aws-lc-sys` need Clang there, and neither program uses them.
- **The picture.** [bevy#24777](https://redirect.github.com/bevyengine/bevy/issues/24777) is open. On 27 December 2026 somebody confirmed it with Bevy 0.20.1 on a Snapdragon X Elite. With
  a driver of September, solid things are gone with DirectX 12, and see-through ones with Vulkan. With the driver of November, Vulkan stops the graphics card. Both draw well with
  `GpuPreprocessingMode::None`, `NoIndirectDrawing` and no GPU clustering.
- **What our engine does about it** (`crates/wrensmith_engine/src/start/qualcomm.rs`, read in the source of Bevy 0.20.1).
  `GpuPreprocessingSupport` has to be in the render world before Bevy's plugins finish, because `init_resource` in `bevy_pbr/src/render/mesh.rs` keeps
  what is there, and again after `init_gpu_resource` in `RenderStartup`. `extract_cameras` in `bevy_render/src/camera.rs` then adds `NoIndirectDrawing` to each
  camera itself. [GPU clustering is off](#why-gpu-clustering-is-off) on every computer. The number of the maker is `0x5143`, or `0x4D4F4351` with
  DirectX 12, as in the [list of Dawn](https://dawn.googlesource.com/dawn/+/refs/heads/main/src/dawn/gpu_info.json). Nobody has seen it on such a computer yet.
- **Emulation.** [Windows 11 runs x64 programs](https://learn.microsoft.com/en-us/windows/arm/apps-on-arm-x86-emulation) "without any modifications", and "doesn't support drivers". No measurement for
  a program like ours was found.
- **GitHub.** [`windows-11-arm` and `ubuntu-24.04-arm`](https://docs.github.com/en/actions/reference/runners/github-hosted-runners) have 4 processors and 16 GB, and are "free and unlimited on public
  repositories". A Team plan runs [60 jobs at once](https://docs.github.com/en/actions/reference/limits).
- **Our checks.** The [run of 31 December](https://github.com/Vernum-Projecten/wrensmith/actions/runs/53024907567) took 14 minutes. Its 15 jobs for the three systems used 119 minutes of
  computers: Windows 51, macOS 46 and Linux 22.
- **Raspberry Pi.** Bevy crashed on a Pi 5 ([18867](https://redirect.github.com/bevyengine/bevy/issues/18867), open, for 0.16) and was slow on a Pi 4
  ([14253](https://redirect.github.com/bevyengine/bevy/issues/14253)). Zed had broken pictures there ([39806](https://redirect.github.com/zed-industries/zed/issues/39806), closed).
- **Macs with Intel.** macOS 26 is Apple's last version for them (summary of the
  [release notes](https://developer.apple.com/documentation/macos-release-notes/macos-26_4-release-notes)). A game can still be built for them: Rust has the target in tier 2.

## Still to verify

- Who accepts the terms of Microsoft for `dxcompiler.dll`, and how our users see them.
- That a game with `wrensmith_loader` runs on Android, iOS and the web ([#328](https://github.com/Vernum-Projecten/wrensmith/issues/328),
  [#329](https://github.com/Vernum-Projecten/wrensmith/issues/329)).
- Which reasons a game made with Bevy has to give in Apple's
  [privacy file](https://developer.apple.com/documentation/bundleresources/describing-use-of-required-reason-api).
- That a program for x86-64 has the fault of Qualcomm graphics too. All reports are of programs for ARM.

- The terms for the logos of GitHub and GitLab. The logos come from `@primer/octicons` 19.44.0
  and `@gitlab/svgs` 3.177.0, both MIT, but the rules for the logos are separate. GitHub writes
  that its logos need permission. <https://brand.github.com/foundations/logo> Until this is
  clear they are only in the designs.
- The terms for using the MCP logo. The logo files are in the
  [MCP repository](https://github.com/modelcontextprotocol/modelcontextprotocol/tree/main/docs/logo),
  whose licence file covers code and text. No rules for the logo were found. A
  trademark application for it is
  [listed in Canada](https://ised-isde.canada.ca/cipo/trademark-search/2415610).
  Until this is clear the logo is only in the designs.

These come from general knowledge. The official pages could not be read by an
automated client on the date above.

- Blender's flags for background mode and for disabling embedded scripts.
  <https://docs.blender.org/manual/en/latest/advanced/command_line/arguments.html>
- Which hardened runtime entitlements the macOS app needs.
  <https://developer.apple.com/documentation/security/hardened-runtime>

## Name

On the date above, `wrensmith` was unused on crates.io, and a GitHub repository
search found nothing. A user account with that name exists on GitHub, and
`wrensmith.com` is registered by someone else. The owner registered `wrensmith.eu` the
same day. A web search found no product with the name. A
trademark register search is still needed before the public release.

# King: changes from ReVIctory

## Rename

- The program builds as `king.exe` (`cargo build --locked --release -p victory`;
  the package keeps its name so `Cargo.lock` does not change). The linker settings
  that carry the icon, the Agility SDK exports and the delay-loaded `d3d12.dll` now
  name `king`; without that, `king.exe` would have built without them.
- Window titles, the launcher, the in-game overlay, Discord status, message boxes,
  scripts and the README say King.
- The per-user folder is `%LOCALAPPDATA%\King`. On first start (of `king.exe` or of
  any script in `scripts\`), an existing `%LOCALAPPDATA%\revictory` is renamed to it,
  so settings, logs, the shader cache, the pipeline library and saves carry over. If a
  ReVIctory build is still running and holds the old folder open, that run keeps using
  the old folder and the move happens next time. (`crates/victory-core/src/appdir.rs`.)
- The launcher's "check for updates" button asked the ReVIctory project for new
  releases and would have offered their builds over this one. It now says King has no
  release feed yet. Set `KING_RELEASES_REPO` in `apps/victory/src/launcher/window.rs`
  once King has its own GitHub repository.
- Not renamed, on purpose: the `VICTORY_*` settings, `victory.toml`, the crate
  names, and the shader-replace ABI (`revictory_abi.hlsli`, `REVICTORY_*` macros)
  that existing shader packs include.
- Still showing ReVIctory: the logo images (`apps/victory/assets/logo.png`,
  `crates/victory-gpu/assets/boot-logo.png`). Replace them with King art of the
  same size. Until then, a `boot-logo.png` in `%LOCALAPPDATA%\King` overrides
  the in-game one.
- The AMD driver keeps its shader cache per executable name, so the first run of
  `king.exe` rebuilds the driver's cache once.

## Checked

- Type-checked for Windows (`x86_64-pc-windows-msvc`, Rust 1.98.1, workspace, all
  targets). Clippy reports the same warnings as the original tree and no new ones.
  Nine of them are pre-existing errors under `-D warnings` with Rust 1.98.1, so CI
  as written fails on the original too.
- `victory-core` tests (45, including four for the folder move) and the asset-policy
  tests pass.
- Not run: the Windows-only test suites and the game itself (no Windows or GPU
  available where this was done).

## Crash 0x887A0005 in the opening cutscene (log play-1796685613)

What the log shows:

- The device was removed because the GPU hung (`0x887A0006`). About 13 s earlier,
  14 submissions had been sent ahead (`VICTORY_RELAY`, on by default), and the release
  build has no breadcrumbs that name the command.
- The run was in Series S mode at 1920x1080 on a 16 GB card (from saved launcher
  settings; the default is Series X).
- The title's own console FSR 4 path ran ("DeserializeComputePipelineStateX FAILED ...
  falling back to NewBE"). It called two methods the emulator does not implement: a
  pipeline-state method (slot `0x58`) and the command list's
  `ClearUnorderedAccessViewUint` (slot `0x1a8`). Those clears are dropped, so FSR's
  buffers start with whatever was in them.
- Nearly every pipeline was missing from the pipeline library (`0x80070057` = not
  in the library) and compiled during play, at up to 600 ms each.

Not established: which command hung. The next step is a diagnostics build that names it:

```powershell
cargo build --locked --profile diag -p victory --features diagnostics
.\scripts\play.ps1 -Log -More @{ VICTORY_D3D12_DRED = 'light' }
```

## Faces missing in cutscenes

In the same log the renderer dropped draws whose pipelines were still compiling
(`9 dropped (no_pipe=9)`). The Fast preset waits only 5 ms per frame
(`VICTORY_PIPELINE_WAIT_MS=5`), and with the library cold, slow shaders such as the
face skin shaders miss that window. Separately, the project already lists "cutscene
speech mouths stay still" as a known issue on the RX 9070 XT.

## Screen size, keyboard prompts and icon (2026-12-07)

- "Native (Monitor)" is the screen's real size: the title's process is DPI-unaware,
  and `GetSystemMetrics` told it 1280x800 on a 2560x1600 screen at 200%, so the game
  drew at a quarter of the screen's pixels. `primary_monitor_size` now reads the
  display mode (`EnumDisplaySettingsW`).
- 2560x1600 stopped the title while starting (`int3` at +0x2473e88, the render-target
  alias pool). Every size outside the title's own modes now gets the 1024 MiB pool.
- Under 2160 lines the interface is fitted by the `fwui` layout scale again, not the
  root size: with the root size the logo, menus, loading screens and pause menu were
  drawn small in the top-left corner. `VICTORY_UI_FIT=root` brings the root size back.
- Tried and dropped: 3456x2160 and 3840x2400 for a 16:10 screen ran the title out of
  one of its own memory pools while starting (`int3` at +0x2219650, called from the
  allocator at +0x4fac3c0).
- In a borderless window, a picture bigger than the window and of another shape (the
  stock 3840x2160 on a 16:10 screen) now keeps its shape with bars, instead of being
  stretched.
- Button prompts default to Keyboard. Saved files from before (no `prompts_v`) that
  hold the old default, Auto, start on Keyboard once.
- The exe icon was already King's; Explorer showed its cached copy (`ie4uinit -show`
  refreshes it).

## AMD: wave-wide texture index in pixel shaders only

- On AMD cards a texture index without the non-uniform mark is read once for the
  whole wave (`VICTORY_HEAP_FIRST_LANE`, a crash workaround). It used to apply to
  every shader. It now applies to pixel shaders only. In compute shaders such an
  index is often the thread's own (a ray hit's material, a light's texture), and
  the first thread's value gave every other thread the wrong texture: magenta and
  dark ray-traced light on foliage, boats and windows.
  `VICTORY_HEAP_FIRST_LANE=all` brings back the old behaviour. The shader cache key
  changes, so the first start after this recompiles shaders.
  Ported from iceboerg00/larp-amd commit 5d7f95f (GPL-3.0, like King).

## Water: no black blocks along the waterline

- The water's transmission passes keep two shared words (the tile's min and max depth)
  that only thread 0 of a tile sets up. When thread 0 is a dry pixel and takes the
  other copy of the code, nothing sets them, and the pass draws black 16x16 blocks
  along the waterline, around arms and boat hulls in front of water. Now every lane
  that the console narrowed down to thread 0 writes the same constants, as
  iceboerg00/larp-amd does by patching those programs (`by_hash/code.rs`, GPL-3.0).
  Only for the 8x8 water tiles larp-amd checked (thread 0 writing 0 and -1, the
  identities of the tile's max and min), on hosts with 64-lane waves.
  `VICTORY_LDS_INIT=thread0` brings back the old behaviour. Translator version 26.

## Less RAM on 32 GB PCs

- The title's streaming heap is all pinned RAM. On a PC with 40 GB of RAM or less
  it is now Series S's 3,977 MiB instead of the title's 6,236 MiB when
  `VICTORY_TILE_HEAP_MB` is unset (about 2.2 GiB back). `VICTORY_TILE_HEAP_MB=title` keeps the title's size.
  (`crates/victory-loader/src/memory_budget.rs`.)
- The smaller PC's sizes (`residency::limited_host_ram`: 16 MiB shared slabs
  instead of 64 MiB, smaller spare pools, at most 128 MiB of texture staging a
  frame) now apply on 32 GiB PCs without `VICTORY_RESIDENCY=1`; the shared slabs
  had grown to 4 GiB of the PC's memory. The burial lag and pipeline retention stay
  as before unless `VICTORY_RESIDENCY=1`. `VICTORY_RESIDENCY_LIMITED=0` keeps the
  larger sizes.

- The stats log now has a `process RAM` line (working set and private commit) every
  5 s beside the video memory line.

## Ready-made pipeline list (2026-12-08)

- King can ship a list of every pipeline the title creates beside `king.exe`
  (`king-pipelines.bin`). Before each warm it is merged into the cache folder's
  book (`known-pipelines.bin`), so the one warm at first launch (or after a driver
  or translator change) makes all of them, not only those of places already driven
  to. (`crates/victory-gpu/src/pipeline/known/list.rs`, `apps/victory/src/shipped.rs`.)
- The list holds pipeline keys, shader hashes and graphics state only. The shader
  code is taken from the player's own game files during the merge (as `king shaders`
  finds it), so no game code is shipped. Pipelines whose shaders are not found there
  are left out and made as before; the game files are not searched again for the
  same list.
- Make it from a full book: `king warm --export-list king-pipelines.bin`, and put it
  beside `king.exe`. `*.bin` is ignored by git, so it never ends up in the repository.
  `VICTORY_PIPELINE_LIST` names another file (`0`: none).
- `king warm --check` counts listed pipelines not merged yet as missing, so the
  launcher's Play warms first when a new list arrives.
- Not checked on Windows: the new code was type-checked and its tests run on Linux
  in a stand-in crate; the Windows build and the warm itself were not run.

## Ray tracing off by default (2026-12-08)

- With the launcher's Ray Tracing box unchecked on a DXR 1.1 card, runs started
  with hardware ray tracing on anyway: `standby` restored the last F5 choice and
  turned it on when none had been made. It now always starts off; F5 / F1 turn it
  on for that run only. (`crates/victory-gpu/src/hwrt.rs`, `live_at_start`.)
- `VICTORY_RT_PRESET=nort` stays dropped under `standby`. Keeping it (tried
  2026-12-08) gave grey, washed-out lighting and blue smears in the sky once ray
  tracing was turned on mid-run: the preset is made for runs that never trace.
  So with the box unchecked the title's indirect-light passes still run against an
  empty structure, and F5 off saves little frame time.
- Not changed: neither touches the shader translator, so no re-warm.

## Performance mode keeps water and far detail (2026-12-08)

- Performance mode's startup Low preset no longer lowers the water levels (all six
  `water*` knobs), `terrainQuality`, `terrainShadowQuality`, `treeQuality`,
  `imposterQuality`, `textureQuality` or `mirrorQuality`: they keep the title's own
  Series X levels. At 0 the water was milky with no sky reflections and distant
  scenery was low-detail and artifacting. The other levels (volumetrics, shadows,
  GI, particles, hair, ...) still drop to Low. The F1 Graphics menu can still lower
  any of them by hand. (`crates/victory-hle/src/title_settings.rs`,
  `kept_by_performance_mode`.)
- PC quality no longer sets `VICTORY_LOD_SCALE=0.85`, so level-of-detail is no
  longer pulled in closer. `VICTORY_SMALL_CULL=1.35` is unchanged.
  (`apps/victory/src/launcher/choices.rs`, `PC_QUALITY`.)

## Ray tracing back on at start (2026-12-08, later)

- Runs start with ray tracing on again (`hwrt::live_at_start`); F5 / F1 turn it
  off for that run. Turning it off saved no frame time (49 against 49-50 fps at the
  same spot), and without it shaded sides went near black, foliage red-tinted and
  bright blocks showed along shorelines.

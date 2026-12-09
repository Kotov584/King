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

## Sparse texture blocks given back over the line (2026-12-08)

- From play-1796766753 (RX 9070 XT 16 GB, 32 GB RAM, 14:55:30): budget 13,886 MB,
  line 11,803 MB (85 %), in use 11,964 MB (86 %), 6,221 MB of PC memory shared with
  the card. In 19 looks in a row it was over the line and the drain let go of 46
  textures, 2 MB, and gave back no block. Texture blocks 2,992 MB, holes 1,804 MB
  (61 %), 1,294 MB of them in 43 blocks of 32 MiB under half full; 37 of those held
  nothing held (1,132 MB of holes). Repacking had moved 5,823 copies (1,196 MB).
- Over the line, the sweep now first empties whole sparse blocks of copies nothing
  holds and nothing used for 2 s, up to what is over the line (less what is going
  back already) plus four blocks a look; then the drain as before, less what that
  gave back. Under the line, from 80 %, as before. `VICTORY_POOL_EVACUATE=0` turns
  both off. They count in the ledger's "emptied ... since the start" and in the
  policy line's "let go over the line". (`crates/victory-gpu/src/vram.rs`,
  `evacuation`; `crates/victory-gpu/src/resource.rs`, `let_go_idle`,
  `sweep_textures`.)
- The census in the same log found no copy used lately or idle in those 37 blocks
  at all (0 MB and 0 MB): their ~109 MB of live bytes belong to no copy the
  textures' table has. Those are most likely old copies replaced by the repacking,
  by a copy with more levels or by one without the levels the title let go of
  (`REPLACED`), that a slot or a list still shows; neither the sweep nor the
  repacking can see them. So this change alone may not empty those blocks. The
  ledger line now says how much of the sparse blocks' live bytes is no texture's
  copy now and how many blocks hold only such, to show this in the next run.
- Not changed: no shader changes, so no re-warm.

## Replaced copies that slots still show are let go (2026-12-08)

- From play-1796768177 (the sparse-blocks build, 15:16-15:19): 32 sparse blocks under
  half full; 23 of them held nothing held (700 MB of holes), and those same 23 held
  only bytes that are no texture's copy now, 44 MB in all, for minutes. Holes 1,393 MB
  (51 %, from 61 %); the evacuation emptied 88 textures, 11 MB.
- Cause: a copy replaced by one with more levels (`want_level`), by the repacking
  (`repack_sparse`) or by one without the levels the title let go of (`shrink_held`)
  leaves the textures' table, but a descriptor slot that shows it keeps a reference
  (`HostHeap::kept`), and the copy's piece of its block goes only with the last one.
  The repacking makes the moved texture's slots due through the remapping, but that
  leaves out slots draws read through a table ("left to their draws"), and a draw
  that finds its slot made from the same record makes nothing. So such slots showed
  the old copy, and kept its block, for good.
- Now (`VICTORY_ORPHAN_LET_GO`, on; `0`: off): every replaced copy with memory of
  its own is noted with one reference (`resource::note_orphan`). From 3 s after it
  was replaced, the texture pass walks the title's slots (32,768 a pass) for those
  that still show one, and makes each again from the record it was made from, as a
  flip does, only once the texture's new copy exists and has landed
  (`copy_ready_for_flip`): no gray stand-in, no unfilled memory, no copy made for
  it. One whose new copy is not there yet is looked at in the next round. The note
  is dropped once nothing else holds the copy, and the copy goes after the running
  submissions. (`crates/victory-gpu/src/resource.rs`, `orphans_due`;
  `crates/victory-gpu/src/descriptor/host.rs`, `texture_slots_orphaned`,
  `remake_orphaned`; `crates/victory-gpu/src/draw.rs`, after the flips.)
- New ledger line, "replaced copies no texture has (orphans, VICTORY_ORPHAN_LET_GO=1,
  on)": copies noted and MB; freed and MB, and of those the ones a slot showed until
  the pass made it again; slots made again; times a slot waited for the new copy;
  blocks of textures empty once they went; noted now. The census's "no texture's
  copy now" figure should fall toward 0 and the 23 blocks go back.
- Stutter in the same log (109 frames over 50 ms, against 44): most of it was
  15:18:17-15:18:33, while the title streamed a new area in. Its texture level pool
  went from 2,265 MB to 3,852 MB (limit 3,977), our texture refreshes took 10-18 ms a
  frame (2-4 ms otherwise), copies up to 7.6 ms / 64 MB a frame, and 34, 32 and 13
  new pipelines were built at 15:18:18, :22 and :26. The card went to 90 % (12,896 MB,
  over the line in 40 of 50 looks) and the sweep let go of 29,229 textures in those
  5 s. Not the evacuation: it emptied nothing after 15:17:06. The repacking moved
  about 100 MB per 5 s then, the same as at quiet times. The let-go itself is not the
  stall either: at 15:18:32-15:18:42 the sweep let go of 17,866 and 18,606 textures
  with no frame over 45 ms. So nothing was tuned for it in this build.
- Tests: new `a_table_slot_lets_go_of_a_replaced_copy` (a table's slot that shows a
  replaced copy is made again from its view once the new copy has landed, not
  before 3 s, and only once). The vram, pool, resource and descriptor-host tests
  pass (170). In the whole `victory-gpu` lib, 897 pass and one fails:
  `list::groups::gpu::strip_depth_write_avoids_target_drain_and_preserves_companion_or_other_writes`.
  It is in a file this change does not touch, and it fails on its own as well.
- Not changed: no shader changes, so no re-warm.

## Dark boat and player: what the logs show, and two diagnostics (2026-12-08)

The user's test: the boat hull and the player are near-black on the side away from the sun, with ray tracing on and off. No fix is in this build, because nothing in the logs or the code ties a specific resource to that shading. These were checked and ruled out or left unproven:

- Ray tracing: the F5 test shows the darkness with RT off too.
- The ambient stand-in (`ambient::on`): it runs only with `VICTORY_AMBIENT` set.
- `clean_rt`: it touches magenta pixels only.
- Stand-in and null slots: 194 bindless slots waiting for unmapped memory show null (black). Nothing links them to lighting.

The strongest RT-independent finding:

- **Compute shader `39f0e9aeb156a61c` is dropped every frame on AMD.** It is on the `AMD_HANG` list (`pipeline/make.rs`; making its pipeline removes the RX 9070 XT). In play-1796769475 the frame line shows `1 dropped (no_pipe=1)` on 40 of 50 lines, from the first minute of play to the end. All six recent runs show it.
- From its disassembly (`dxc -dumpbin` of `%LOCALAPPDATA%\King\shader-dump\39f0e9aeb156a61c.compute.dxil`), it reads about 15 2D textures and typed buffers and packs 13-bit x/y and flags. It stores one value per group and adds to a per-cell counter with an atomic. That looks like binning items into a grid. If what it bins is lights or ambient volumes for moving objects, its absence would match the dark shaded side. That is not proven.
- It never ran on this card before it was left out either: its pipeline took about 340 s to make, then the card was removed.

Every run since play-1796712331 also has one copy-back that cannot be tiled (`e=Unsupported`): the target texture is in an XOR swizzle mode, which `Layout::tile` does not address. Its texels never reach title memory. The warning fired once per run, so the kinds and counts were unknown.

Diagnostics added (always on, log only):

- `draw::note_dispatch_dropped`: dropped dispatches are counted per pipeline. The warning repeats at each power of two of the count and gives the shader hashes (`pipeline::shader_hashes`), the groups and the largest groups seen.
- `texback::note_untiled`: copy-backs that cannot be tiled are counted per kind (width, height, depth, mips, element bytes, swizzle). The warning repeats for each new kind and at each power of two.

Tests: `draw::dispatch_dropped_tests`, `texback::tests::untiled_copy_backs_are_counted_by_kind`.

## The AMD-hang shader runs with one loop budget (2026-12-08)

`39f0e9aeb156a61c` (compute) was left out on AMD (`pipeline/make.rs` `AMD_HANG`) and dropped every frame of play. It now runs in a budgeted translation. `VICTORY_AMD_HANG_FORM=0` leaves it out again, and `VICTORY_AMD_HANG_SHADERS=1` keeps its old meaning: it runs in the plain translation.

What the shader is:
- An outer loop of 2,732 blocks over items whose count is read from a buffer (dword 500).
- Inside it, a 1,355-block loop that probes a hash and walks a voxel grid. It tests neighbour cells' occupied bit (bit 29) and has about 400 early exits merging in two blocks.
- Two small list walks of `-1`-terminated lists.
- At the end it bins results into a grid: 13-bit x/y packed per group, plus an atomic count per cell.
- My best reading is a visibility/occupancy pass over a voxel grid with random directions (`sin`/`cos`, hash), feeding something placed per grid cell. Lighting probes are a plausible use, but that is not proven.

Root cause of the device removal, as far as can be found without running it in the game:
- The translator caps each loop at 4,096 iterations on its own.
- Loops inside loops multiply that cap: up to 4,096^3 iterations a lane when the counts it reads are not what the console had. No GPU finishes that before Windows resets it.
- The card was removed 6 s after the pipeline was made (play-1796691878).

The long build is the driver's compiler on this code size. Pipelines made on the RX 9070 XT by `pipeline::compile_probe`, with no dispatch:

| Run | Time |
|---|---|
| As translated in the game | 243 s |
| Again, same code | 210 s, then 0.0 s from the driver's cache |
| Without loop limits | 327 s, so the limits are not the slow part |
| Budgeted form, beside 450 s of 256 MiB copies from another process | 201 s, no removal |

Five builds at once beside the running game did remove the device (16:09:01, play-1796771003), so the probe now refuses to run while king.exe does.

Change:
- `victory_shader::emit::with_loop_budget(budget, f)`: every counted back edge also adds one to a per-lane private slot (`Shader::loop_budget_slot`, zeroed at entry). The lane leaves through the loop-limit abort once the slot reaches `budget`.
- `shader_cache::host_shader_as` translates the `AMD_HANG` shaders so when not on NVIDIA. They are translated anew each run and not cached, like the culling floor.
- The budget is `VICTORY_AMD_HANG_BUDGET`, default 4,096.
- A `shader-replace` file for the shader is ignored in this form, and it is logged. The game folder's `39f0e9aeb156a61c.compute.dxil` is the plain translation.
- The pipeline key carries the budget.
- Other shaders translate exactly as before (tested), so `TRANSLATOR_VERSION` is unchanged.

Remaining risk:
- The first run makes the pipeline for about 3-4 minutes in the background. The shader is dropped until then, as before.
- If the removal was not a runaway loop but a driver miscompile, the card can still be removed when it first runs. `VICTORY_AMD_HANG_FORM=0` turns this off.

Tests:
- `emit::lower::tests::a_loop_budget_counts_back_edges_into_one_slot_and_validates`: DXIL validated with dxil.dll; the scope ends after the call.
- `pipeline::make::tests::the_amd_hang_shader_runs_budgeted_unless_forced_plain_or_the_form_is_off`.
- `pipeline::compile_probe` (ignored; makes a pipeline on the card).

### Follow-up: the budgeted form is off by default again (2026-12-08, 17:10)

The first run with the budgeted form hung the card at the shader's first dispatch (play-1796774291):

| Time | Event |
|---|---|
| 16:58:11 | Run starts |
| 16:58:45 | Budget logged; first dispatch dropped, still waiting for the pipeline (4,000 groups) |
| 17:03:32.359 | Pipeline made, after 286,861 ms; the pipeline library could not store it (0x80070057) |
| 17:03:34.984 | Device removed (`DXGI_ERROR_DEVICE_HUNG` 0x887A0006); the submitting thread had been idle for 2,584 ms |

`VICTORY_AMD_HANG_FORM` now defaults to off, and `=1` turns the form on. The shader is left out as before, with the same build of everything else.

The next test is `VICTORY_AMD_HANG_FORM=1 VICTORY_AMD_HANG_BUDGET=64`. If the card still hangs at 64 iterations a lane, the loops are not the cause and the driver's code for this shader is.

## King's own lighting layer off by default (2026-12-08, 17:25)

The boat and the player were near black with RT on and with RT off. larp-amd 4.6 (commit d9a350d), which the owner says lights them as the console does, has neither of King's two passes over the title's indirect light. Both are now off by default:

- **The no-RT stand-in** (`crate::ambient`, `VICTORY_AMBIENT`): its own indirect light, crease shading and low-light fill. The launcher's BASE set, `scripts/play.ps1` and `scripts/portable/victory-settings.cmd` set it to 0.8; they now set 0. `VICTORY_AMBIENT=1`, or a share such as 0.8, turns it on again.
- **The RT clean pass** (`clean_rt`, `VICTORY_RT_CLEAN`): it rewrote the title's resolved diffuse light where it judged pixels magenta. It is now off unless `VICTORY_RT_CLEAN=1` (or `on`).

With both off, no King pass runs after the title's indirect-light dispatches (`ambient::wanted_after` is false). Checked for other King passes that could darken the picture: `VICTORY_EXPOSURE` is a presentation offset, unset with nothing saved in overlay.txt; HDR10 is off; the light probe (`lightprobe.rs`) only reads.

Not ported from larp: its RT replacement shaders (King translates all of them: "fell back 0"), `heap_first_lane` (same in both), the loop limits (same), and the RX 9000 leave-out of mesh 06a8af4c912176a2 (no King log shows it crashing).

Tests: `ambient` group (9) and the launcher group (46) pass.

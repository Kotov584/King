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
- **The RT clean pass** (`clean_rt`, `VICTORY_RT_CLEAN`): it rewrites the title's resolved diffuse light where it judges pixels magenta. Off for one build; on again since 17:34 (see below).

With both off, no King pass runs after the title's indirect-light dispatches (`ambient::wanted_after` is false). Checked for other King passes that could darken the picture: `VICTORY_EXPOSURE` is a presentation offset, unset with nothing saved in overlay.txt; HDR10 is off; the light probe (`lightprobe.rs`) only reads.

Not ported from larp: its RT replacement shaders (King translates all of them: "fell back 0"), `heap_first_lane` (same in both), the loop limits (same), and the RX 9000 leave-out of mesh 06a8af4c912176a2 (no King log shows it crashing).

Tests: `ambient` group (9) and the launcher group (46) pass.

### Follow-up: the RT clean pass on again (2026-12-08, 17:34)

With `clean_rt` off, grass came out purple (the scene with Gates before Lucia leaves prison). The pass rewrites only magenta and maroon pixels, so it was not what made the boat dark. It is on again by default, and `VICTORY_RT_CLEAN=0` (or `off`) turns it off. The no-RT stand-in (`VICTORY_AMBIENT`) stays off. The owner saw the boat only a little brighter without both, so the main cause of the dark boat is still open.

Series S: the first Series S run on this PC (play-1796776182) stopped 5 s in, at 17:29:47, with no error, panic or Windows crash record. The last lines are the title-cheats catalogue scans. In a Series X run the next step is making the FidelityFX upscaler context. The cause is not known yet; the launcher shows the exit code.

### Series S without the wide-aspect patches (2026-12-08, 17:38)

The launcher set `VICTORY_ULTRAWIDE=1` in Series S mode too, because the owner has ultrawide on (output 2560x1600). The Series S run applied the "ultrawide aspect-ratio snap" patch, then ended 5 s in with nothing said. `run.rs` already notes that Series S starts with pictures larger than 1920x1080 die while starting. Series S mode now never sets `VICTORY_ULTRAWIDE`; Series X is unchanged. The launcher tests (46) pass, including a new check. The cause is likely, but no Series S run has proved it yet.

Shadows, checked offline against larp-amd: the sampler translation (comparison function, border colour, LOD) is the same. King maps the console's half-border modes to clamp, where larp passes them through. Depth bias comes from the console's state in both. Nothing offline explains a fully shadowed boat.

### A worst-case run of the AMD-hang shader, for the card (2026-12-08, 17:50)

`pipeline::compile_probe::dispatch_probe` (ignored; run it with `--exact`) runs a translation of `39f0e9aeb156a61c` (`KING_PROBE_DXIL`) on the card and times it. It refuses to start while king.exe runs. All 38 heap views the translation makes are in place, each in its own slot (`the_hang_shaders_views_get_slots_of_their_own`): typed and raw buffers, textures, and the written buffers. Every word they hold is `KING_PROBE_FILL`, so data the loops read never ends them early. The group count goes 1, 8, 64, 512, 4000 (the game's) and only steps up while the next run, scaled from the last, stays under 400 ms. The card resets at about 2 s.

The budgeted translation of 64 and of 4096 (byte for byte the build that hung the card at 17:03) are in the session's scratchpad. `run-dispatch.ps1` runs them one at a time with five fills, smallest budget first, and stops at the first failure.

### F10 saves one frame's targets, in the normal build (2026-12-08, 18:10)

F10 now works in every build, not only diagnostics ones. It saves every texture the next whole frame renders to or writes into `%LOCALAPPDATA%\King\captures\shot-<time>-f<frame>`, as PNGs at half size, at that frame's present. `VICTORY_SHOT_FOLDER` overrides the folder. That covers the gbuffer, the depth and shadow maps (the first slice of an array), and the lighting results. Until F10 is pressed, the only cost is one atomic load where a target is set. The save stalls that one frame for a moment. In a diagnostics build with `VICTORY_MARK_FRAME_DIR` set, F10 still marks as before. F10 no longer reaches the title (Windows would otherwise open its menu mode on it). `capture.rs` is compiled in every build now; what the normal build doesn't use is allowed as dead code there. Test: `a_f10_shot_takes_one_frame_into_a_folder_of_its_own`.

### Card runs of the AMD-hang shader, and what it is (2026-12-10)

`dispatch_probe` on the RX 9070 XT, with king.exe closed and one run at a time:
- **Budget 64**, ten fills: every run took 0.5–0.6 ms, from 1 to 4,000 groups.
- **Budget 4096** (the build that hung the card in game at 17:03 on 12-08), five fills: the same.
- The pipeline took 201–203 s to make. Nothing reset.

The shader leaves on a per-group record word that is negative or NaN; the other fills pass that check. With one value in every buffer, the shader never reaches what hung the card in game, so these runs prove nothing about the game's data. It stays left out.

What the shader does (from its translation): one group per probe or surfel. The record holds 13-bit x/y and an 8-bit normal. It builds a tangent frame from the normal (the branchless orthonormal basis), draws random directions with an LCG hash, and marches them through about 17 textures. Each group writes `cell << 8 | value8` to a typed buffer at its group index, and atomic-adds the value into a per-cell grid. This is likely the dynamic-object GI or visibility update the boats and characters read: with it left out, that grid stays as it was.

The last two starts, at 18:11 on 12-08, were in Series S mode. Both stopped about 5 s in on a breakpoint in the title's code (0x80000003; dump `victory-1796778703-16928-crash.dmp`). Leaving out the wide-aspect patches didn't fix Series S.

### Series S: Quality in place of Native (2026-12-10)

All three Series S starts on this PC died about 5 s in, on the title's breakpoint after its out-of-memory call (`title+0x2219650`, called from its write-combined heap allocator `title+0x4fac3c0`). The request was 0x882000 bytes at 64 KiB alignment: a 2048x1088 32-bit picture, one full-size 1920x1080 target. The overlay had saved `fsr_profile=native`, so the title drew at the full output size. Its Series S heaps, at 1,277 MB against Series X's 2,199, are sized for its two-thirds render. `run.rs` `series_s_profile` now turns Native into Quality in Series S mode, with a warning; other profiles are kept. Test: `series_s_renders_below_its_output`. Not yet proven by a run. The first Series S start builds a new image (`fsr-quality-4k-sdr`).

### F10 also keeps the left-out GI shader's inputs (2026-12-11)

The F10 shot of 00:04 shows the boat's albedo right: white hull, blue stripe, the right clothes. The final picture shows the boat backlit and nearly black, with no sky or bounce light even on surfaces facing up. Water, sky and bridge are normal. The light missing on moving objects is the indirect light, which `39f0e9aeb156a61c` (left out on AMD) makes.

An F10 shot now also saves the dispatches of the AMD-hang shaders that were dropped in its frame (`capture::note_dropped_dispatch`, at most 4). Each goes into its own folder `dispatch-<hash>-<n>`, holding:
- `info.txt`: the groups, the descriptor tables, and every descriptor of the first 160 in each table.
- every buffer they view, as title memory at the present.

Textures are named, not saved. `dispatch_probe` with `KING_PROBE_CAPTURE=<that folder>` replays it with those bytes, each view a piece of its own. Missing ones are zeros, and textures are the fill. The group ramp ends at the game's count. The game asks for 3,600 groups a frame (log of 00:01). Not tested yet: a placed view's address is taken as its first byte.

### Replay of the real frame (2026-12-11, 00:17)

With king.exe closed, `dispatch_probe` replayed `KING_PROBE_CAPTURE=shot-1796973385-f9642\dispatch-39f0e9aeb156a61c-0`, one run at a time. Budget 64 and budget 4096 both took 0.5 ms from 1 to 3,600 groups. Nothing reset.

All 38 views were found. The buffers the CPU writes hold data: the loop count at byte 500 is 4, plus the scene and constant buffers. The buffers earlier GPU passes make are all zeros in title memory: the per-group records (cb1+320), the probe lists (cb1+160, cb1+64/96, cb0+384/1600), and the three it writes. King keeps those on the card only, so the replay ran with every record at zero. That shows nothing about the hang, which needs the card's copies of those buffers. The shader stays left out. No stand-in is built yet: the format of its output grid can't be read from zeros.

### F10 reads the card's copies; replay with real probe data (2026-12-11, 00:40)

When a buffer has a host copy (`shadow::Shadow::card_place`), an F10 shot now also saves the card's bytes of it as `card-<addr>.bin`. The replay prefers those. The boat shot `shot-1796974541-f8567` holds 1,418 live probe records of 3,600; the other 2,182 are -1, the early exit.

With king.exe closed, `dispatch_probe` (which now reads back what the shader wrote) ran one at a time:
- budget 64, then 4096;
- 1 to 3,600 groups;
- 0.5 ms each;
- no reset.

The shader worked: 726,000 of 1.84 M dwords of cb1+384 were written, plus the atomic count at cb1+448.

The game hung with budget 4096 on 2026-12-08, and the replay doesn't. So the difference lies in what the replay lacks:
- the 17 textures (the replay gives them stand-in bytes);
- the typed views' real formats (it reads all of them as RGBA32F).

The shader stays left out by default (`VICTORY_AMD_HANG_FORM=1` turns it on). Budget 64 has not been tried in the game.

Binoculars, `shot-1796974748-f17908`:
- The lighting (339, R11G11B10) and the half-size colour (370) are right.
- The first wrong target is 364 (RGBA8, the zoom view with "ZOOM" drawn), then 406 (the final picture).
- So the false colour is made in the binocular pass's last steps, not in the lighting.
- The log has no mismatched placed views (`a placed texture lies where…`).

### Shader 39f0e9aeb156a61c on by default at budget 64 — an in-game test the owner chose (2026-12-11, 00:47)

The owner answered "Yes, try it in game" to trying the budgeted form at loop limit 64. `VICTORY_AMD_HANG_FORM` is now on unless it is `0`, and `VICTORY_AMD_HANG_BUDGET` defaults to 64. The build is swapped in as 59E5E888…; the build before it is `king-backup-20261211-0047.exe`.

An F10 shot now also writes `passes.txt`: in order, the textures shaders read (`read <title texture> <w>x<h> f<format>`) and the targets they write (`write <title texture>`). The addresses are the ones in the saved targets' file names. This is for the rainbow binocular view: it shows what the pass that writes 364 reads.

### 39f0e9aeb156a61c dropped for good (2026-12-11, 01:00)

At budget 64 the card was removed too, the same way as at 4,096. The log is `play-1796975598`:
- 00:58:41.5: pipeline made after 283.8 s.
- 00:58:44.1: device removed (ERROR, no breadcrumbs), 2.6 s after it was made.

So loop budgets don't help. The driver makes this shader wrong, or it needs inputs King doesn't give it. The owner asked to drop it. `VICTORY_AMD_HANG_FORM` is back to off unless it is `1`, and it should not be turned on again. `passes.txt` in F10 shots stays.

What the dropped shader writes, from the descriptors in `shot-1796974541-f8567\dispatch-39f0e9aeb156a61c-0\info.txt`:
- cb1+384: R32_UINT, 1,843,200 elements. That is 2560×1440÷2, one value for each pair of pixels at the output size.
- cb1+416: R16_UNORM, 1,843,200 elements, the same layout.
- cb1+352: R16_UNORM, 14,400 elements (4 for each group).
- cb1+448: R32_UINT, 15 counters.

The shader also reads cb1+384 back through table 0 (+224, +4320), which looks like a temporal history. Its output is half-resolution per-pixel lighting (packed colour plus an amount), not a probe grid. A constant stand-in would light every pixel the same, rooms and shadows too. A stand-in that looks right would need the pass that combines it: which one it is, and how it unpacks the R32_UINT.

### What 39f0 is, from its translation (`shader-dump\39f0.host.ll`), and why no sky stand-in was shipped (2026-12-11, 01:30)

39f0 is the ray generator of the title's GI radiance cache, not a lighting pass. For each probe (group), its 32 lanes write ray records into cb1+384 (R32_UINT, index `(slot<<7) + lane + 32k`).

The packing (lines 1365–1391, 17980–17998, 18740–18767):
- 13-bit x and y: an octahedral direction, `4095.5*(oct+1)`.
- bits 26–28: the octahedral fold (0–3), plus 4 when its sign term is above 0.
- bit 31: a flag.
- For probes it skips (record word1 negative), the slots are filled with 0x81FFEFFF (line 18112) and cb1+416 (R16_UNORM) with 0xFFFF (lines 226–229).

It also writes cb1+352 (one value per probe) and atomically adds to cb1+448, 15 counters. Those 15 dwords look like the counts or indirect arguments the next passes run by.

Its main path never writes cb1+416, so a later pass does: the tracer, which writes hit distances. Its consumers are the title's own tracer and integrator. They take its rays and its counters.

So a "sky colour × facing up" fill has no target to go into. A stand-in means writing a replacement ray generator: directions around each probe's normal, the flags, cb1+352, and the cb1+448 counters exactly as the tracer expects them. The counters' meaning can't be read from the shader alone. Nothing is shipped for it. The build stays C654C69F… (39f0 left out).

AMD removals in all the logs: 8 runs.
- 6 came after 39f0 was made: 18:10 Dec 8, 17:03 Dec 8, 00:58 Dec 11, and the owner's three retries at 01:03, 01:04 and 01:05 Dec 11.
- 2 had 39f0 left out: `play-1796713280` (00:04 Dec 8) and `play-1796771003` (16:09 Dec 8). Both are 0x887A0006 with no breadcrumbs, 3–6 min into play, and no run since then (Dec 9–11) shows one. Their cause isn't known. mesh 06a8af4c912176a2 is not named in either.

### Toward a replacement ray generator for 39f0 (2026-12-11, offline)

Ray count per probe:
- `%1126 = WaveReadLaneFirst(fptoui(saturate(a+b) * (88 or 96)))`: 0–96 rays.
- 96 unless bit 0 of `%164` is set; then 88.
- `a` and `b` come from the history textures.

Per probe:
- cb1+352[g] = `tile<<8 | rays`.
- cb1+448[tile] gets `rays` added atomically.
- tile = `y*W + x`, a jittered cell in a W×H grid. W and H are read from constants at byte 144 (`%39`); W×H = 15.

Per ray: cb1+384[`g*128 + lane + 32k`] (R32_UINT), packed as:
- bits 0–12: `fptoui(4095.5*(v+1))`;
- bits 13–25: `fptoui(4095.5*(u+1))`;
- bits 26–27: the quadrant of (u,v) (1, 2 or 3; else 0);
- bit 28: |u|+|v| > 1;
- bit 31: set on rays whose `%12198` is 0.

Unused slots hold 0x81FFEFFF. A skipped probe sets cb1+416 to 0xFFFF for 4×32 entries.

The shader pack holds 2,792 translated compute shaders. I dumped them all with dxc to text in the scratchpad; 64 use ray queries. `0862cf39720de844` (and an identical `557a957626c157eb`) is a ray-query shader that unpacks `>>26` and `&8191` and reads the same table offsets 320 and 384. It is the likely tracer, but not proven.

Still unknown before anything can ship:
- which way the tracer reads the direction (the axis the hemisphere bit is about, and whether it is the probe's normal or the world);
- what bit 31 means;
- whether the tracer's ray count comes from cb1+448 via a prefix sum, or from cb1+352.

A generator that gets any of these wrong feeds the tracer rays it reads wrong. Nothing is built or shipped.

Binoculars: no saved binocular shot has `passes.txt` (the 0047 build's runs made none), so its last pass's inputs can't be named from what's on disk.

### Neutral probe light (2026-12-11, 01:40)

The owner asked for a "neutral probe light" in place of the dropped ray generator. It is built without rays: `clean_rt`, which already runs after the title's GI temporal resolve with hardware RT on, now ends with `probe_floor`, `max(light, level × (0.14, 0.15, 0.17))`. That is a neutral, faintly sky-tinted least amount of diffuse bounce light, in the units of `secondary_shade`'s neutral fill (0.16, 0.15, 0.14). It is straight-line per-pixel code with no loops but the existing fixed 3×3, so it cannot hang.

- `VICTORY_PROBE_FLOOR`: unset or `on` means 1; `0` or `off` turns it off; a number scales it (at most 8).
- It acts only while 39f0 is left out on the host (`pipeline::amd_hang_left_out_here`), and only with hardware RT on (`clean_rt`). The log says `neutral probe light … level=…`.
- Tests: `ambient` group (10), including `the_passes_compile`, which compiles every pass, and the new `the_neutral_probe_light_is_on_unless_turned_off`.

Its strength is not calibrated in game. 1 is the same scale as King's existing neutral fill. It also lifts rooms and deep shadows to that floor.

The ray-generator replacement stays not built; see the section above for why.

Follow-up (01:45): in the owner's first run with it (`play-1796978333`), `clean_rt` ran on the 2560×1440 resolved diffuse light with `level=1.0` (01:39:33) and RT stayed on. The boat was still too dark, and some green showed. The floor takes each channel's max with a bluish grey, so it can only make colours less saturated, never greener. The green has another cause: candidates are the foliage fix's (0.9, 1.0, 0.8) tint, which predates this, and the AMD pixel heap-index first-lane rule (`heap_first_lane=true`). The default is now 4 (`PROBE_FLOOR_DEFAULT`); the build is 2CD30C6E….

Follow-up (01:55): the owner saw 4 change cutscenes only, and green on grass.
- The default is back to 1. Until this build swaps in, the strength-1 build `A8F842FE…` is back in the game folder; the 4× build's backup is `king-backup-20261211-0151.exe`.
- Likely why gameplay was missed: King's Resolve hook required the light texture to be the size of the depth texture, and the checkerboard resolve (`Role::Resolve { cb: true }`) is not. With the no-RT stand-in off, only `clean_rt` and the floor run there, per texel of the light alone. That check now lets any size through (`draw.rs`). Each kind of resolve met is logged once ("GI resolve met by the light clean-up and the neutral probe light", with cb, sizes, format and whether it was reached), so the next run's log tells.
- Green: `clean_rt`'s foliage repair painted repaired pixels (0.9, 1.0, 0.8), a slightly green grey. It is a true grey now. The AMD pixel heap-index first-lane rule (`heap_first_lane`) is unchanged.

### The skipped shader's outputs as the card holds them (2026-12-11, 02:30)

These are the card's copies in both F10 shots taken with 39f0 skipped:
- cb1+448, the 15 tile counters: all 0.
- cb1+352, per probe: all 0.
- cb1+384, the ray slots: 342,000 of 1.84 M dwords nonzero; no 0x81FFEFFF filler.
- cb1+416: 61,200 nonzero.

So something clears the counters every frame already. With them at 0, whatever runs by them traces no rays. Clearing them again, as proposed, changes nothing. The ray slots hold another pass's data, not 39f0's filler. Overwriting them with the filler could break that pass, so it isn't done.

The neutral probe light reached gameplay (`play-1796980820`: one kind of resolve, cb=false, 2560×1440 light and depth, R32_UINT, reached) and made no visible difference to the boat. The owner sees blocks and boxes in lighting and reflections. That fits screen probes that get no rays: each covers a square of the screen and keeps stale or empty light.

### A stand-in for the screen-probe ray generator (2026-12-11, 03:00)

The tracer `0862cf39720de844` reads each probe's ray words (`g*128 + lane`) and decodes bits 0–12 and 13–25 with Clarberg's equal-area octahedral map, straight to a world-space direction. Its only skip test is word > 0x3FFFFFFF, so 0x81FFEFFF is skipped. With 39f0 left out, those words are whatever the buffer held, and the probes trace junk or one fixed direction. That fits the blocks the owner sees.

`pipeline/probe_rays.hlsl` (compiled with the SDK's dxc into `probe_rays.dxil`, 4 KB, embedded) goes in place of 39f0's code when it would be left out. The translation still gives the interface, checked as a replacement file would be (`shader_replace::apply_built_in`). If the check fails, the shader gets no code and stays out, never the translation. It writes what 39f0 writes, through the same heap offsets and view types:
- cb1+416: 0xFFFF in every slot of each layer.
- Probes with a negative depth end there.
- cb1+384: 88 or 96 rays per probe, cosine-weighted around the record's normal, stratified on a spiral with a per-probe turn; the rest are filler.
- cb1+320: word 0 with bit 31, as 39f0's usual path.
- cb1+352: `tile << 8 | rays`, plus an atomic add into the tile counters at cb1+448.

No loop runs longer than 16. Unlike 39f0, it doesn't take direction importance from the history; that costs noise, not hangs. `VICTORY_PROBE_RAYS=0` turns it off. With it on, the neutral probe light is off (`amd_hang_left_out_here` is false).

Tests:
- The tracer's decode, mirrored in Rust, reads back 4,000 directions within 0.5°, and skips the filler.
- The program fits the translation's interface.

Card replay (king.exe closed) of `shot-1796974541-f8567`: made in 0.0 s; 1 to 3,600 groups in 0.5 ms each, no reset. It wrote:
- all 1,418 live records;
- 181,504 ray slots (1,418 × 128);
- every distance slot;
- 11 tile counters.

### Edge blocks on hands and shoulders: the edge light fix (2026-12-11, 03:10)

The owner reports the boat lit with the ray stand-in, but bright stair-step blocks remain along near things' edges against water and sky (hands, shoulders, the rail).

39f0 also refreshes probe layers 1–3 (`%1420` loop: `slot = layer*W*H + g`). It places extra probes in a tile where the pixels' depth differs from the grid probe's (`%1087`, from the depth-change textures at cb1+192/256), and invalidates the rest (`-1.0`). In the boat shot all 10,800 records of layers 1–3 are -1. So no tile has a probe on the near thing, and its edge takes the far probe's light, a tile wide (cells of 32 px; grid 80×45, 5×3 tiles of the counters). Placing those probes needs 39f0's screen march through its textures, which is what hung the card, so it isn't copied.

`clean_rt` (after the title's GI resolve, gameplay and cutscenes) now has `edge_fix`. It applies to a pixel with a farther surface 16 or 32 px away (8 directions each, reverse depth < 0.85×). That pixel keeps at most 1.25× the light of the darker two samples on its own surface (depth within 6%), dimmed to no less than 0.35 of its own. It reads depth from the resolve's t0, scaled if its size differs. It uses 16 fixed samples and no loops of its own. `VICTORY_EDGE_FIX=0` turns it off. The passes compile (`the_passes_compile`); not yet seen in game.

### NVIDIA, and light with ray tracing on or off (2026-12-11, 03:20)

- **NVIDIA's left-out shaders** (`VICTORY_LEAVE_OUT` in the NVIDIA preset): `02384a60fda6f2d0` is the VFX triangle-clip heap defrag and `731a39171b568298` the heat-haze in-scattering. Neither is lighting or probes. Also left out on NVIDIA: the tiled water volumetrics on wave32 (`WATER_LIGHT`, which made dark tile blocks) and strand hair. None of them is the probe ray generator.
- **On NVIDIA `39f0e9aeb156a61c` runs natively** (`AMD_HANG` applies off NVIDIA only). There, the probe ray stand-in, the neutral probe light and now the edge fix do nothing. `edge_fix_on` now also needs `probe_rays_stand_in_here()`, since the title's own generator places the edge probes itself. Nothing changes on AMD.
- **Ray tracing off** (F5 / `live::HW_RT` off): King points the title's structure slots at an empty TLAS, so the title's tracer still runs and every ray misses (sky). `clean_rt` and the edge fix don't run then (`hwrt::active`). King's old estimate (`VICTORY_AMBIENT`) stands in only when set. Nothing was changed for RT off: what it looks like has not been seen on this PC since the stand-in, and a blind change could overlight interiors.
- **Not tested on NVIDIA:** all of the above; this PC has an RX 9070 XT. The NVIDIA memory switches (`RELAY_COPY=0`, `WC_NO_BACK`, `NONCOHERENT_NO_BACK`, `CARD_WINDOWS_MB=0`, `RIPE_BLOCKS=0`) change how buffers are copied and kept, not lighting code. Nothing here ties them to the lighting problems, and they are left as they are.
- **NVIDIA mode turned off on an NVIDIA card (03:30):** the launcher already sets `nvidia` from the card it detects and ignores a saved `nvidia=0` (test in `choices.rs`). It only falls back to the saved value when it detects no card. A `VICTORY_NVIDIA=0` from Extra or a start script still reaches king.exe. King can't tell where it came from, so on an NVIDIA card it now logs a warning ("an NVIDIA card with VICTORY_NVIDIA=0 …") and doesn't change the value. Test: `nvidia_mode_turned_off_is_noticed`. Not tested on NVIDIA.

### Sky boxes, a blue tree and shoulder steps (2026-12-11, 03:45)

Owner's screenshot (RT on, AMD, free roam by the boat):
- a stair-step boundary between dark cloud and bright sky above the treeline;
- one tree clump saturated blue;
- white stair blocks on the shoulder.

The resolve's second output, the rough-surface specular light (`ROUGH_SPEC`, R9G9B9E5, the size of the light), was only ever cleaned by King's own lighting layer, which is off. `clean_rt` now binds it to `u6` when present (`extra_u` bit 4, `VICTORY_SPEC_CLEAN`). Only on hosts where the probe ray stand-in runs; on unless 0.
- Garbage colours (NaN, magenta, green, saturated blue: `garbage`) come from the mean of their clean 3×3 neighbours, or else a grey of their own brightness.
- Other pixels get the same edge rule as the diffuse light (`edge_fix(…, spec)`).

The diffuse light's maroon rule already greys blue-dominant diffuse, so a blue clump in the final picture points to the specular light.

**Sky staircase:** not found. Sky pixels have reverse depth 0, and `edge_fix` returns for them. The sky gets no diffuse or specular GI, so these passes don't draw the steps; a cloud, fog or haze pass does. `731a39171b568298` (heat haze, left out on NVIDIA for silhouette blocks) isn't bound in the newest log, and no saved shot shows the steps or has a `passes.txt`, so the pass can't be named yet. Tested: the passes compile. Not seen in game.

### RTX 5080 black world: AMD-made replacement shaders refused (2026-12-11, 04:05)

Friend's log (`play-1796986429.log`, RTX 5080, NVIDIA mode on, DLSS): they had the 867-file `shader-replace` folder (made on AMD), and 675 shaders were replaced. The NVIDIA driver refused 30 compute pipelines with E_INVALIDARG, 27 of them replacements. Their dispatches were dropped, which explains the black lighting.

The cause is `[WaveSize(64)]`: `dxc -dumpbin` of `b8f3f7979d6bbc50` shows `WaveSize=64`, and the card's waves are at most 32 lanes (`host wave lanes min=32 max=32`). The translation already makes wave32 forms where it can.

`shader_replace` now reads `PSV0`'s minimum expected wave lanes and leaves a replacement to the translation when that exceeds the card's `WaveLaneCountMax` (`wave_misfit`). `key_digest` follows, so the pipeline keys stay right. Tests: synthetic, plus the real file on this PC reads 64.

Not covered: 3 refusals not from the folder (`6b82bc7d22016cb5`, `a1bf269d5b19f025`, `eae3498e6553afa8`; translations).

### Specular clean-up off by default

The owner's run at 03:52 with `VICTORY_SPEC_CLEAN` on was removed (0x887A0004, no breadcrumbs) 42 s after it began. That was the first removal since 01:05, when four came on builds without it. The link isn't proven, but it's now `VICTORY_SPEC_CLEAN=1` to turn on.

### Green blocks in the city (2026-12-11, 04:20)

Owner's F10 `shot-1796987656-f32887` (night street, 04:03 build): bright green 8-pixel blocks on a tree behind a van. Scanning every full-size target in the region:
- **absent** from the diffuse light (`0x20c261a0620`, `…112300`, `…112100`, R11G11B10);
- **first seen** in the HDR scene colour `0x209a8116e40` (R16G16B16A16F), then the tonemapped outputs.

So they are added at the lighting composite from another layer; the uncleaned rough-surface specular is the likely one. The capture's PNG of R32_UINT targets shows floats, so the packed specular can't be read back to prove it.

`VICTORY_SPEC_CLEAN` now has three levels:
- **1, the default:** a light form, each pixel alone with no neighbour reads. A garbage colour (green, magenta, saturated blue) becomes the grey of its middle channel; NaN becomes black.
- **2:** the full form (3×3 neighbours plus the edge rule), the one on in the 03:53 removal.
- **0:** off.

Tested: the level parsing; the passes compile. Not seen in game.

### Edge probes in the stand-in (2026-12-11, 04:49)

Green squares traced with the new per-pass shader names (`shot-1796989170-f28976`): `52e4d3db5aca7758` writes the 160×90 probe light grid, and `3932709b61f074d0` spreads it into the scene colour. A probe next to a lit green sign colours its whole cell.

In 39f0's own disassembly, layers 1..L-1 are probes `i*W*H + g`, one candidate per layer:
- an R2 jitter in the cell, checked against the G-buffer;
- the record stored like layer 0, with depth -1.0 when there is none;
- rays at `(p<<7)+lane`, filler when there are none;
- not added to `probes[g]` or the tile counters (only layer 0's rays are).

Our stand-in left these empty. `probe_rays_edges.dxil` (`-D EDGE_PROBES=1`, `VICTORY_EDGE_PROBES`, on unless 0) fills them:
- each layer probe is a copy of a neighbouring cell's probe across a depth edge (relative difference ≥ 0.25, best first; any live neighbour when the cell itself is sky);
- 64 cosine rays around that probe's normal;
- otherwise depth -1 and filler.

Bounded: 8 neighbours, 3 layers. Card replay of the boat capture: 0.5 ms for 3600 groups, no reset. Records written went from 1418 to 7625 dwords. The harness's ray view covers layer 0 only, so layer rays aren't visible there. Not seen in game; the extra probes may cost tracer time.

### Discord status (2026-12-11, 05:00)

`apps/victory/src/discord.rs` already had Rich Presence over the local IPC pipe, in pure Rust. It stays off without `VICTORY_DISCORD_APP_ID`, and no client ID is in the codebase (Discord's "Playing <name>" title is the application's own name). Changes:
- The default details are "GTA VI on PC by King".
- It reconnects every 30 s when Discord is not running or goes away, but not after a refused ID.
- `VICTORY_DISCORD=0` is an alias for off.
- It logs when it is off or has no ID.
- Launcher catalog: `VICTORY_DISCORD_PRESENCE` (the Discord status switch) now defaults to 1, and `VICTORY_DISCORD_APP_ID` is added. Both are saved in launcher.txt's Extra line.
- Test: `the_discord_status_is_offered_and_kept`.

More rays per probe: not done. The tracer reads 64 slots per probe (`g*128 + lane%64`), and the ray count goes into `probes[g]` and the tile counters, which size the tracer's work. Raising it changes the title's budgets without a way to see the cost here.

### FPS from the logs (2026-12-11, 05:13)

I took the `[gpu] … fps` lines from the last 6 days of focused play (draws ≥ 1000) and compared medians:

| Setup | Samples | FPS | prep | idle | thin |
|---|---|---|---|---|---|
| native, Performance mode on, RT on | 1069 | 48.9 | 4.5 | 9.0 | 3.7 |
| native, Performance mode off, RT on | 333 | 46.9 | 4.8 | 9.2 | 4.2 |
| quality, Performance mode on, RT on | 52 | 65.2 | 3.8 | 4.5 | 2.1 |

What the columns are:
- **gpu** (the lane waiting on the card) is 0 in every row, so it isn't shown.
- **idle** is our submitting thread with nothing to submit: the title is waiting, mostly on the card's fences. It halves at FSR Quality.

What this says:
- Rendering resolution is the limit, not our CPU side. FSR Quality at 2560×1440 renders at 67% and gave +33%.
- Performance mode (the Low preset) changes little.

The only change in this build: the overlay's upscaler labels now say the render scale (67/59/50/33%) instead of 4K heights.

### GPU timings on by default (2026-12-11, 05:24)

The owner wants a steady 60 at native. Rendering is the limit there (see "FPS from the logs" above).

No log had per-pass card time, so `VICTORY_GPU_TIMINGS` is now on unless set to 0. Every 5 s it logs the card's time by category and the top 25 pipelines. King's own passes are tagged `king_rt_clean` and `king_ambient`, and the probe stand-in shows under 39f0's hash. Its cost: one timestamp on each pipeline change, at most 512 a list.

Checked and already in place, so not the gap:
- barriers are joined and precise (gpu_opt);
- wave64 programs run as wave64 on AMD (`host wave lanes min=32 max=64`);
- FP16, fast math and the shader optimizer are on (gpu_opt).

### F10 keeps the costliest dispatches (2026-12-11, 05:50)

The owner chose to keep native and shave 1-2 ms shader by shader. The first session's timings (`play-1796991955.log`) spread about 23 ms of card work flat:
- compute 10.4 ms, mesh 8.2 ms, vertex 2.0 ms;
- `indirect_clamp` 0.86 ms (126 passes), `fsr_upscale` 0.65, `hwrt_tlas` 0.37, `hwrt_blas` 0.25, `king_rt_clean` 0.24;
- no title pipeline over 0.4 ms.

To tune a title shader offline, its inputs are needed:
- The F10 shot now also keeps up to 8 dispatches of compute pipelines from the last top-25 line (`gpu_timings::hot`), as it keeps the AMD-hang ones: `dispatch-<hash>-<n>`.
- Each comes with its shaders as given and as translated (`shader-<hash>.<stage>.cdxil` / `.dxil`).
- The saved buffers are capped at 1 GiB in all.
- No cost until F10.

### King's own passes (2026-12-11, 05:54)

`edge_fix` in `clean_rt` reads its 16 depths first and returns before any light read when no farther surface is around, which is most pixels. The result is the same, so it has no switch. It's 0.24 ms in the timings; the expected saving is a few hundredths of a ms.

Left as they are, for these reasons:
- **`indirect_clamp`** (126 passes a frame, ~7 µs each): one batch per list with indirect work, about 206 lists a frame. Fewer passes would mean clamping across lists, or trusting argument buffers, which weakens hang protection.
- **`hwrt_tlas`**: always a full rebuild by design (stale instance-count and source hazards). The span holds the instance remap and its barriers.

### Less PC memory: 1 MiB windows (2026-12-11, 14:40)

Run `play-1797024654` (RX 9070 XT, 30.8 GB RAM):
- **RAM:** private commit 31.3 GB, working set 20.7 GB.
- **VRAM:** 11.3 GB in use of a 14.0 GB budget (80%). Of that, the PC's memory shared with the card was 7.5 GB, and the windows of title memory outside buffers were 5.4 GB.
- **Window estimate:** the log estimated about 751 MB of those windows lie outside every ask on a 1 MiB grid.

`VICTORY_WINDOW_KB` now defaults to 1024; set 4096 for the old grid. The overlap counters are in the memory line already: memory in more than one window is copied once for each. Not yet seen in game. Tails (`VICTORY_WINDOW_TAILS`) stay off.

### Performance mode keeps the light; 1 MiB windows reverted (2026-12-11, 14:52)

- **1 MiB windows:** the default was taken back. Run play-1797025503 had 5,809 MB of windows on 1 MiB, against 5,370 on 4 MiB in the run before (memory asked for in more windows), and 8.6 GB shared with the card against 7.5. `VICTORY_WINDOW_KB` still sets it.
- **Performance mode:** it no longer lowers `globalIlluminationQuality`, `ambientLightingQuality` or `lightingQuality` (`VICTORY_PERF_KEEP_LIGHT`, on; 0 lowers them as before). At 0 the screen probes are coarser and the light shows in squares. Logs put Performance mode at about 2 fps, all of it together.
- **VRAM and shared memory:** 11.3 GB of 14.0 is on the card and 8.6 GB is shared. Windows move to the card (`VICTORY_WINDOWS_BAR_MB=1024`, gpu_opt) only while a fifth of the budget is free, so at 80% there is no room to move more without pushing textures out.

### Lighting in the launcher; launch wait and leak checked (2026-12-11, 15:05)

- **Launcher lighting entries** (Extra → + Add Override, "Graphics & Lighting", each described starting with "Lighting:"): `VICTORY_PERF_KEEP_LIGHT`, `VICTORY_TITLE_QUALITY` (with Series X and level-2 examples; levels above 1 untested), `VICTORY_PROBE_RAYS`, `VICTORY_EDGE_PROBES`, `VICTORY_EDGE_FIX`, `VICTORY_RT_CLEAN`, `VICTORY_SPEC_CLEAN`, `VICTORY_PROBE_FLOOR`. Defaults are today's. Test: `the_lighting_switches_are_offered`.
- **Launch wait:** the launcher's cache check with the owner's settings and env (`warm --check`) took about 1 s and reported shaders_fresh=1, used_missing=0, known_missing=0. With prepare off, Play starts the game at once: nothing is translated before launch. Start to world is about 44 s (logs), the title's own loading. So a PC speed preset was not added: on this PC there is no pre-launch translation to speed up.
- **Leak check:** the two longest sessions (20 min each, play-1796722436 and play-1796976850) were flat after the first minutes:
  - working set 16-20 GB;
  - private 28.5-29.6 GB;
  - VRAM 10.8-11.4 GB;
  - shared 5.8-6.0 GB;
  - windows 880-897 alive, 3.3-3.4 GB.
  Nothing climbs. `VICTORY_VRAM_RESERVE` is a residency reservation (7.8 GB asked of a 15.4 GB budget), not memory made up front.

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

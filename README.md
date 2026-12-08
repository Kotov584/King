<p align="center">
  <img src="apps/victory/assets/logo.png" alt="King" width="420" />
</p>

**v0.0.1.** King runs your own copy of the title natively on Windows. It is a fork of
[ReVIctory](https://github.com/ReTerryDavis/ReVIctory).

> This repository contains no game files, keys or copyrighted assets. Bring your own
> lawfully obtained copy. King is not affiliated with any console maker, developer or
> publisher.

## Requirements

- Windows 10 or 11 (x64), a CPU with AVX2
- A Direct3D 12 GPU with Shader Model 6.6 and mesh shaders (AMD RX 7000/9000 is the
  main target; NVIDIA RTX 20+ is a work in progress)
- 32 GB RAM (64 GB recommended) and a 32 GB+ pagefile
- To build: [Rust](https://rustup.rs/) and Visual Studio Build Tools (C++)

## Build

```powershell
cargo build --locked --release -p victory
```

The program is `target\release\king.exe`.

## Play

1. Copy `king.exe` into the game's folder and run it.
2. Press **Play**. The first start translates shaders, which takes a while once.
3. For full screen, turn on **Borderless fullscreen** in the launcher. On a screen that
   is not 16:9 (16:10, 21:9), also turn on **Ultrawide Hor+ patch**.

In game: **F1** opens the menu, **F3** shows or hides the stats overlay, and a click
in the window locks the mouse (**Esc** frees it).

## Performance

Measured on an AMD Radeon RX 9070 XT with an AMD Ryzen 9 9950X3D, at 2560x1600 with the
**PC High quality** preset and **Performance mode** on, without upscaling and without frame
generation: **30 to 99 FPS**, depending on the scene.

## Logs

When the game closes, its logs are zipped into `performance-logs` next to the game.
Turn on **Extra diagnostic logging** in the launcher for per-second frame stats.
Settings, caches and saves live in `%LOCALAPPDATA%\King`.

## Credits

Built on [ReVIctory](https://github.com/ReTerryDavis/ReVIctory) (ReTerryDavis &
contributors), [VIctory](https://github.com/Marvisak/VIctory) (Marvisak & contributors),
[fxceless/victory-fork](https://github.com/fxceless/victory-fork),
[DexNom/VIctory](https://github.com/DexNom/VIctory),
[Belobug/VIctory-Belobug-AMD](https://github.com/Belobug/VIctory-Belobug-AMD),
[myokex/victory-amd](https://github.com/myokex/victory-amd),
[FQY55kai/ZJOU-VICTORY](https://github.com/FQY55kai/ZJOU-VICTORY),
[TrustNo1/Darner](https://codefloe.com/TrustNo1/Darner),
[VIctory-xmem](https://github.com/lobomfz/VIctory-xmem),
[monte-alt/vesper](https://github.com/monte-alt/vesper), VIda / VIctory-AMD-UM and
everyone who contributed to them.

## License

GPL-3.0-or-later. See [LICENSE](LICENSE). Bundled FidelityFX and Streamline files keep
their own licenses.

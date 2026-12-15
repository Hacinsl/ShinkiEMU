---
title: Shinki CMVS
description: Formats, platform support, native behavior, and limits of ShinkiEMU's first-party CMVS core.
---

# Shinki CMVS

`plugin_id: shinki.emu.cmvs` · Engine family: CMVS (`cmvs`)

This is a first-party core maintained by the ShinkiEMU team in a standalone repository with no external upstream fork; see [Project-Shinkirou/shinki-emu-cmvs](https://github.com/Project-Shinkirou/shinki-emu-cmvs) for the implementation and [`ORIGINS.md`](../../../ORIGINS.md) for historical origin commits. It coexists with the external [`cmvs-rs`](cmvs-rs.md) core; their executors, configuration, and saves are independent.

## Overview

| Field | Details |
| --- | --- |
| Core identity | `plugin_id: shinki.emu.cmvs` · Display name `Shinki CMVS` · Engine family `cmvs` |
| Source & manifests | Standalone first-party repository [Project-Shinkirou/shinki-emu-cmvs](https://github.com/Project-Shinkirou/shinki-emu-cmvs); build and packaging declarations in [`build/cores.toml`](../../../build/cores.toml) |
| License | `GPL-3.0-only` (includes `LICENSE-GPL-3.0`, `LICENSE-MIT`, `LICENSE-APACHE`, and the SIL OFL license for bundled Noto Sans JP) |
| Desktop | Windows x64, Linux x64, macOS (Apple Silicon / Intel) |
| Android | `aarch64` / `x86_64` (standalone dynamic core; `android_dynamic`: `minimum_release = "0.1.0-beta.5"`, `requires_context = true`) |
| iOS | Bundled with iOS Manager as a signed Framework (standalone core packages are not supported) |
| OpenHarmony | Bundled with OpenHarmony Manager as the signed HAP library `libshinki_emu_core_cmvs.so` (`arm64-v8a`); standalone core package installation is not supported |

## Formats

The first-party CMVS core reads CPZ5 archives and executes PS2A through its native scheduler. `cmvs.profile.json` uses `shinki.emu.cmvs.profile.v2`, with ordered archive roles and role-specific loose files declared explicitly. The default entry is `start.ps3`, with Script slot 0 initialized from `cmvs.cfg`. Script, texture, and native search domains stay distinct; a selected damaged loose resource is never silently replaced by a same-named archive entry.

## Native behavior and limits

The native owner manages the VM, Scene, and media, preserving PS2A return-code stack behavior and native commands 693/694 for saving and loading. Entering a menu suspends the story context; restoration preserves slot objects, texture relationships, and placements rather than treating the menu's temporary scheduler state as story state. Corrupt save candidates cannot partially replace live state or overwrite original files.

Core-owned audio mixes BGM, crossfades, and sound effects, converting to the real output device format. MGV keeps its slot-2 audio clock and existing Theora rules. Cancellation wakes blocked queues, close waits for the VM, audio, and decoders to exit, and CPU frame leases remain returnable after close.

Only one CMVS session may be open at a time. The current reader rejects unsupported CPZ versions, out-of-bounds paths, unknown commands, and unrecovered string domains. All platforms share the same portable rasterizer following GDI's hinted 17-level `GGO_GRAY4_BITMAP` rules, matching GDI glyph advances. Grayscale bitmaps are close but not identical: across all 7,494 CP932 characters of MS Gothic at 12–48 px, inked pixels differ by 0.05–0.43 levels on average, and 64–88% of glyphs share the exact black box. Missing font families fall back to the bundled Noto Sans JP, analogous to GDI's font mapper substituting another typeface. Registry values that the original engine reads from `HKCU\Software\<REG>` are read instead from `.shinki/cmvs/registry.json` inside the game directory. Saves keep the original engine's `game/save/` location and format; Documents/AppData save-root behavior has not yet been reconstructed.

See the [core directory](https://project-shinkirou.github.io/en/shinkiemu/cores/) for build and release status, and [compatibility reports](https://project-shinkirou.github.io/en/shinkiemu/compatibility/) for per-release test results. See also [Core ABI](../core-abi.md) and [User Guide](../user-guide.md).

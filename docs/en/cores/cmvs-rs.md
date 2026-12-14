---
title: cmvs-rs
description: External CMVS/CVNS adapter, upstream coverage and configuration.
---

# cmvs-rs

`plugin_id: cmvs-rs` · Engine family: CMVS / CVNS

This external core adapts [Shizuku-in/cmvs-rs](https://github.com/Shizuku-in/cmvs-rs), through the [Project-Shinkirou fork](https://github.com/Project-Shinkirou/cmvs-rs/tree/shinki). It coexists with ShinkiEMU's own [`shinki.emu.cmvs`](shinki-emu-cmvs.md); selecting one does not replace or configure the other. Their VM, renderer, compatibility and save policies are independent.

The standalone adapter pins the upstream engine crates directly. A Windows headless smoke test opened Amatsutsumi and captured nonblank frames. Full-route and cross-platform compatibility remain unverified.

## Coverage

Only upstream-registered CMVS/CVNS releases are supported. The [upstream game registry](https://github.com/Shizuku-in/cmvs-rs/blob/7887d98425ad15e22f993111d293fbc7a41ab54c/crates/cmvs-profile-research/profiles/games.txt) and [status report](https://github.com/Shizuku-in/cmvs-rs/blob/7887d98425ad15e22f993111d293fbc7a41ab54c/docs/games/README.md) describe the actual formats and per-release limits. A PS2A probe match identifies an engine installation, not a supported or playable release. Upstream rejects unregistered data or executables during open; the adapter keeps this check and adds no title whitelist.

Open maps upstream UnknownGame and UnknownBinary to `NO_MATCH`. I/O, missing-resource and decoding failures remain `CORE_ERROR`.

The worker uses the upstream runtime, CPU compositor and native audio. Frame leases keep the published canvas valid after close.

## Configuration and saves

- `encoding` defaults to `auto`. Upstream checks `encoding.txt`, then `conversion.json`, then the script. The fallback is Shift-JIS. Explicit choices are `shift-jis`, `gbk` and `utf-8`.
- `profile`: optional upstream engine profile override, for research; empty uses upstream detection.
- `font` and `font-face` select a font file and face index. An empty path uses installed CJK fonts, prioritizing Chinese for GBK and Japanese otherwise. If no match exists, the adapter warns and continues without a font.
- `user-data-dir`: optional upstream user data directory, outside the game directory. Default is empty. It is passed unchanged to upstream; no managed save root or `.shinki` redirection is introduced. Without it, upstream write/save barriers remain active. Existing saves are not migrated or overwritten by the adapter.
- `block-unreviewed` / `block-presumed`: upstream command gates, both false by default. Allowing a command does not establish compatibility.

## Host ABI limits

C ABI v3 has no custom cursor bitmap, monitor enumeration/selection or aspect/filter policy fields. Cosmetic cursor shape requests retain the Host default cursor and emit one diagnostic. Other unavailable requests return `UNSUPPORTED`, with the missing capability in the error. Host dialogs use the window service and can be cancelled; a headless host never invents an answer. No native game window is created by the core.

The adapter retains upstream save formats and licensing notices. [Producer pins](../../../build/core-producers.toml) identify the adapter. Its [lockfile](https://github.com/Project-Shinkirou/cmvs-rs/blob/shinki/Cargo.lock) records the engine sources.

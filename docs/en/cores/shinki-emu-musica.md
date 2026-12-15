---
title: Shinki Musica
description: Formats, platform support, frontend gallery, save rules, and limits of ShinkiEMU's first-party Musica core.
---

# Shinki Musica

`plugin_id: shinki.emu.musica` · Engine family: Musica (`musica`)

This is a first-party core maintained by the ShinkiEMU team in a standalone repository with no external upstream fork; see [Project-Shinkirou/shinki-emu-musica](https://github.com/Project-Shinkirou/shinki-emu-musica) for the implementation and [`ORIGINS.md`](../../../ORIGINS.md) for historical origin commits.

## Overview

| Field | Details |
| --- | --- |
| Core identity | `plugin_id: shinki.emu.musica` · Display name `Shinki Musica` · Engine family `musica` |
| Source & manifests | Standalone first-party repository [Project-Shinkirou/shinki-emu-musica](https://github.com/Project-Shinkirou/shinki-emu-musica); build and packaging declarations in [`build/cores.toml`](../../../build/cores.toml) |
| License | `GPL-3.0-only` (includes `LICENSE-GPL-3.0`, `LICENSE-MIT`, `LICENSE-APACHE`, and the SIL OFL license for bundled Noto Sans JP) |
| Desktop | Windows x64, Linux x64, macOS (Apple Silicon / Intel) |
| Android | `aarch64` / `x86_64` (standalone dynamic core; `android_dynamic`: `minimum_release = "0.1.0-beta.6"`, `requires_context = true`) |
| iOS | Bundled with iOS Manager as a signed Framework (standalone core packages are not supported) |
| OpenHarmony | Bundled with OpenHarmony Manager as the signed HAP library `libshinki_emu_core_musica.so`; standalone core package installation is not supported |

## Formats

The first-party Musica core reads PAZ archives and native SC scripts, handling split volumes, archive-role keys, transforms, and bounded decompression. The private `key.toml` uses `shinki.emu.musica.keys.v2`; algorithm parameters and keys must be provided explicitly. Probe recognition never installs keys. Standard loose SC scripts and configured PNG replacement files stay confined to the game root directory.

## Native behavior and limits

A core owner runs the SC VM, hardware offscreen composition, and native audio. The default `launch_mode=direct` executes the configured original entry script; `title` requires release frontend data. Input and frame polling never advance the VM. Logical canvas dimensions are configured independently of host resizing. The settings page and save-card views preserve their recovered native layout, and title hit regions and gallery lists no longer require a 1280-wide canvas. Movie ASS subtitles use actual movie clocks and explicit fonts; BGM subtitle mappings are rejected on this path.

Unknown commands, unsupported effects, and device failures report explicit errors. Audio currently decodes bounded whole resources rather than arbitrary-length streaming.

Ordinary stage foregrounds use alpha blending. `_sc.png` uses screen blending, and `_ad.png` adds foreground RGB weighted by its alpha to the destination. The gallery viewer cannot yet read composite CG entries through these stage rules.

## Frontend data and archive discovery

Data is resolved in order: original resources first, then release-bound Metadata configuration, then Luau correction for nonstandard assets. The core contains no title-based dispatch and no built-in clear flags, replay script lists, movie filename tables, or character rosters.

| Data | Original source and implemented coverage | Preset when unavailable |
| --- | --- | --- |
| Title art, menu actions, rectangles, variants, and unlocks | Script-owned menus run directly as the original SC entry. The recovered PAZ directory supplies only image names and cannot infer actions, rectangles, or global flags; native executable menu tables are not parsed, and image-name patterns are not guessed as menus. | `frontend.titles`: actual background/hover URIs, buttons, and global-variable requirements |
| Recollections | `frontend.replay_index` names an original SC index and reads its `.chain file.sc` entries in source order. Ordinary story filenames are not classified as replays; this index reader does not support `#label` targets. | `frontend.replays`: ordered labels, script URIs, and requirements |
| Movies | Scanning the original script directory finds standalone `.movie` wrappers containing only movie/wait/end commands whose target movie exists; alternatively `movie_index` reads original `.chain file.sc` entries. Normal story scripts that contain movies are excluded. | `frontend.movies`: explicit script entries for releases whose movies require additional setup |
| Music / CG | Actual `.ogg` entries in the `bgm` archive form the music list. General image directories cannot distinguish CGs from backgrounds. | `frontend.bgm` when no original tracks are found; `frontend.cg` for the CG index |
| Characters | Actual `.ogg` filenames in the `voice` archive take the segment before `-`/`_`, or strip the extension and trailing digits when no separator exists. The core does not assign character names. | `voice_characters`: JSON array of `{prefix,label,enabled}` supplying display names, order, and initial toggles |
| Archive roles | `archive_keys` declared in the private `key.toml`; probe and open share the same PAZ 0/1/2 structure, decryption, and index/entry bounds validation. | `archive_keys.<role>.required` defaults to **true**; mark optional archives explicitly as `false`. Missing optional files are skipped, while present malformed files still fail |

Automatic probing reads the game's existing default `key.toml` and verifies a parseable SC command inside the mounted script archive. Encrypted PAZ archives have no universal magic, so archive filenames alone are insufficient; without a default key, probing does not auto-match. Explicitly selecting an external `profile_file` still goes through the same mount validation, and probing never installs keys. CLI imports default every declared role to `required=true`, preserving explicit `required=false` entries from keys.v1/profile.v1 input; GARbro has no optional-role flag, so edit the imported private `key.toml` explicitly. Missing required archives report the role and expected path.

The descriptor declares Chinese presentation labels and defaults: `frontend` is a JSON string (default empty), `voice_characters` is a JSON string (default `[]`), alongside the existing canvas and startup fields. Release values live in `shinki-metadata` at `engines/presets/<vid>/<rid>/shinki.emu.musica.json` using `shinki.emu.presets.v1`; `configuration.frontend` is the JSON-encoded string of this object:

```json
{
  "titles": [{
    "background": "musica:/sys/welcome.png",
    "hover": "musica:/sys/highlight.png",
    "requires": {},
    "buttons": [
      {"rect": [10, 20, 120, 40], "action": "new_game"},
      {"rect": [10, 80, 120, 40], "action": "memories"},
      {"rect": [10, 140, 120, 40], "action": "exit"}
    ]
  }],
  "replay_index": "musica:/scr/memory-index.sc",
  "replays": [],
  "movies": [{"label": "Credits", "resource": "musica:/scr/credits.sc", "requires": {"finished": 1}}],
  "cg": [{"label": "Memory", "resource": "musica:/bg/memory.png"}]
}
```

Titles match in order, adopting the last variant whose `requires` map all match; absent globals evaluate as zero. Button rectangles use logical `[x,y,width,height]` coordinates with actions `new_game`, `load`, `config`, `memories`, and `exit`. Gallery entries contain `label`, `resource`, and optional `requires`; empty categories are omitted. Arrow keys select, Enter/Space activates, Escape returns, and Backspace stops gallery music. Text and pointer rows share a canvas-proportional layout with 12 entries per page. Track numbers and CG page counts are no longer hardcoded.

An executable-owned gallery can set `frontend.gallery_layout` to a game-relative JSON file (up to 1 MiB). The first item in `screens` is the Memories root. Each screen declares `id`, `layers` (resource URIs and optional logical `at: [x,y]` offsets), and `buttons`. Optional full-canvas `hover` art can be set on a screen or an individual button and is clipped to the focused button's hit rectangle. `initial_focus` is an optional zero-based initial focus index. `requires` gates button and thumbnail unlocks without shifting other buttons. For example:

```json
{
  "screens": [{
    "id": "memories",
    "layers": [{"resource": "musica:/sys/memories.png"}],
    "hover": "musica:/sys/memories-over.png",
    "buttons": [
      {"rect": [100, 80, 220, 44], "action": {"kind": "script", "resource": "musica:/scr/credits.sc"}},
      {"rect": [400, 560, 96, 48], "action": {"kind": "back"}}
    ]
  }]
}
```

Button `action.kind` supports `open` (entering a child menu by `screen` ID), `previous_page` and `next_page` (paging at the same level), `back`, `view` (displaying CG variants in `images`), and `script` (running an original SC script). `thumbnail` draws from the button rectangle's top-left corner. `track` supplies `resource` and optional `select_only`, while `play_selected`, `stop`, `previous_track`, and `next_track` handle transport controls. `initial_selection` is a zero-based track-button index; `selection` and `playing` art are placed relative to their respective track rectangles. Arrow keys move by screen geometry, and `wrap_focus` allows wrapping along aligned rows or columns. Pages sharing a `track_group` use Up/Down to select tracks across pages and Left/Right to flip pages; PageUp/PageDown also invoke the authored page buttons. Mouse or touch input activates only when pressed and released inside the same enabled button. Escape closes a CG view, returns to the parent screen, or exits Memories.

`view.images` lists CG variants in original order. Setting `viewed_only: true` restricts browsing to variants already recorded in native `cgv.dat`; `requires_viewed` unlocks a button once **any** listed background URI has been seen. Both options are opt-in. Locked buttons remain in place, may show `locked_thumbnail`, and ignore input; viewing a CG does not mark it seen. A `script` action can specify `label` separately; a missing label fails rather than running from the script start. Completing a replay returns to the originating sheet, and setting `NOADDCGV` in SC suppresses new viewed-CG records.

A CG variant can be a plain resource URI or `{"base":"musica:/bg/base.png","layers":[{"resource":"musica:/st/overlay.png","at":[0,0],"blend":"screen"}]}`. Composite bases overwrite the destination directly without multiplying by source alpha; foreground layers draw in list order at their logical coordinates with `alpha`, `screen`, or `add` blending. The loader validates every asset and rejects unknown blend modes. Viewed-only checks inspect the base URI. Older cores still read plain URI lists but reject composite variants.

Gallery layers may specify a logical `clip: [x,y,width,height]` rectangle to draw a sub-region of an original plate, such as a single thumbnail slot.
Buttons may declare an optional `preview` in the same layer format; it renders only while the button has focus at its own logical `at` position, distinct from the permanent `thumbnail` and button-clipped `hover` art.

Patches with asset replacements continue to reference the original archive URI so the standard texture override supplies the replacement image. When no authored layout is provided, the list gallery applies. Neither mode alters PAZ/SC recognition or direct original-script launch.

Each JSON field is bounded by the ABI's 4096-byte configuration limit; large catalogs should reference original SC indexes. Automatic movie scanning reads at most 4096 scripts and 64 MiB of expanded source; specify `movie_index` for larger directories. When discovery succeeds, native membership and order take precedence while preset labels and unlock rules for matching URIs remain active. The reader does not decompile conditional SC control flow into unlock formulas; declare those rules in the preset.

**Configuration migration:** Remove retired fields `voice_ren`, `voice_sui`, `voice_aya`, `voice_tou`, and `voice_mot` from stored Manager configuration and replace them with actual prefixes in `voice_characters`; no legacy aliases exist. Existing explicit `launch_mode=title` settings need `frontend` populated, or switch to `direct` for native script-owned menus. *eden\**/Perseus installations require a release preset supplying actual menu art, clear rules, replay/movie entries, and character order rather than core special cases. Synthetic fixtures cover both title-image casing layouts and a separate 640×360 dataset with missing optional archives; these do not verify commercial releases. The native format still carries five voice setting keys mapped in declared character order, with additional characters stored as frontend settings `voice_<prefix>`; regression tests verify byte-for-byte identity of native settings encoding before and after migration for the same character set and order.

## Saves

Musica resolves save identity from original files rather than executable or title names, inspecting the game root, `save/`, `savedata/`, and existing `.shinki/musica/minori/*/` directories. A decodable `system.dat` determines the RC4 or Blowfish envelope; a valid numbered `.sav` provides the active directory, filename prefix and digit width, NUL-terminated container signature, four-byte prefix, and basic/extended checkpoint layout. An append namespace can be inferred from files only when both naming sets exist. A signature or `SerialCode` alone cannot determine the remaining parameters.

| File | Contents |
| --- | --- |
| `system.dat` | Global flags and clear state |
| `sysparams.txt` | Settings, quick-save, and auto-save cursors (tab-separated, CRLF) |
| `<script>.tbr` | Read-message bitmap for one script |
| `cgv.dat` | Viewed CG list |
| `<prefix><number>.sav` | Message checkpoint and history using the parsed or configured naming template |
| Matching `.png` | Opaque RGB box-average thumbnail: 128×80 (basic layout), 106×60 (extended layout) |

When original files do not establish the format, a release-bound `shinki-metadata` preset (`engines/presets/<vid>/<rid>/<plugin_id>.json`, `shinki.emu.presets.v1`) supplies `configuration.native_save` as a JSON **string**. The decoded descriptor has this shape:

```json
{
  "version": 1,
  "directory": "save",
  "slot_prefix": "slot_",
  "append_slot_prefix": null,
  "slot_digits": 4,
  "signature": "engine-release 1.00",
  "system_format": "Rc4",
  "extended": false,
  "serial_key": null,
  "prefix": 0,
  "auto_save_cycle": 200,
  "voice_keys": null
}
```

`directory` can be a game-relative path or an explicit absolute path to the original save directory (including Documents); the core never searches Documents automatically. `system_format` is `Rc4` or `Blowfish`; `extended` selects the recovered extended checkpoint layout and quick/auto slot banks independently of title names. `append_slot_prefix` supplies an append namespace not yet present in source files. `voice_keys` maps the first five configured characters in order to native setting keys, while extra characters use frontend setting keys. Unsupported descriptor versions fail explicitly.

Parameters established by original files take precedence; the descriptor fills in registry path, missing append prefix, setting keys, and command-count cycle. The resolved descriptor is stored in `.shinki/musica/save-identity.json` so subsequent launches keep the same configuration even before slots exist. Frontend field migration is covered above. Existing portable minori folders stay in place; if old files cannot establish a complete identity, startup fails with `SHINKI_EMU_MUSICA_SAVE_CONFIG` requesting `native_save` rather than silently switching backends and hiding prior progress.

On Windows, `serial_key` specifies the HKLM registry key whose ANSI `SerialCode` bytes (up to the first NUL) are CRC32-hashed. When unreadable, the core falls back in order to the explicit `prefix`, a validated existing compressed-file prefix, and finally a non-strict zero prefix. The four-byte prefix cannot be reversed to recover a registry key or save directory. For instance, an *eden\**-style descriptor uses the original `eden` / `edenPM` naming, `eden_en 1.00` signature, RC4, and basic slots; a Perseus-style descriptor supplies `perseus_`, `perseus 1.00`, Blowfish, extended slots, and its registry key. These are release configuration entries, not a title table inside the core.

When a format is recovered, globals, settings, CGs, read flags, and slots preserve native byte formats. An explicitly configured original directory is written directly; legacy `.shinki/musica/minori/<folder>/` directories stay in place and compatible files can be copied between them and an original installation. `system.dat`, `sysparams.txt`, and prefixes keep their original representation; zlib-compressed bytes may differ while decompressing to identical content. Unmapped setting bytes survive rewrites, and frontend-only settings remain in `.shinki/musica/musica-settings.txt`.

**Without a recoverable native identity or descriptor**, Musica still creates a full backend and persists all state under `<game>/.shinki/musica/generic-v1/`, isolated per game directory. Its `slot_NNNN.sav` files use the distinct `shinki.musica.save.v1` signature with the recovered basic checkpoint body; auxiliary files use RC4 globals, tab-separated settings, and zero-prefixed zlib CG/read tables. This is a ShinkiEMU generic format and does not imply an unknown original executable can read it. A familiar EXE filename does not alter this choice. Switching descriptors selects a different backend without deleting or merging old files; keep backups.

Earlier JSON settings, quick-save cursors, and global progress in `.shinki/musica/saves/` perform a one-time, non-overwriting import into **either** backend. Source files are renamed to `.imported` only after a successful write, and existing destination files take priority. Legacy beta `.asav` files (`AMUSSV06` and earlier) remain incompatible and untouched in both legacy locations; back them up and create new slots.

Legacy progress hashes resolve in order against original entry-script `.setglobal` names, `frontend` requirement keys, and the preset's `legacy_progress_flags` JSON string array (default `[]`), with no built-in variable-name table. Unresolved hashes do not block opening: matched entries migrate without overwriting existing globals, the original JSON stays untouched, and `.shinki/musica/saves/global-progress-unmapped.json` lists missing hashes and the game directory. After completing declarations, launch again to resume migration while preserving intervening global changes; the source file is renamed to `.imported` only once every record matches. When no pending diagnostic exists, pre-existing native destination files still win. At runtime, progress records only actual `.setglobal` assignments of value `1` regardless of variable spelling, while menu conditions continue evaluating their configured integer values.

Legacy `configuration.json` files containing `character_voice_enabled` must be explicitly converted into `character_voices` object lists using the release's declared character order. Keep a backup of the original before converting; the strict importer does not guess a five-character roster.

Checkpoints restore script variables, background, composite foreground, stand positions/offsets, BGM, message history, and novel-mode (`CP1=2`) full-page text with `L4_n` positions. Loading restarts the recorded message and voice; playback clocks, translations, and menu focus are not persisted. Unsupported effect or secondary-layer state is rejected explicitly with no internal-snapshot fallback.

Basic layout uses auto slot 0 and quick slots 1–9, with `AppendPlaying` selecting the configured append prefix; extended layout uses quick slots 0–9, auto slots 10–19, and manual slots from 20 onward. Given matching source files or descriptors, *eden\**/Perseus slot rotation is preserved. Autosaves trigger at the configured command cycle, before choices of up to four options, and before movies; `exitFromEvent`, `prohibitAutoSave`, and `prohibitSaveLoad` keep their native prohibitions. Thumbnails are written before slots, each via atomic replacement.

[ReMinori](reminori.md) is a separate implementation with independent execution, configuration, and saves.

See the [core directory](https://project-shinkirou.github.io/en/shinkiemu/cores/) for build and release status, and [compatibility reports](https://project-shinkirou.github.io/en/shinkiemu/compatibility/) for per-release test results. See also [Core ABI](../core-abi.md) and [User Guide](../user-guide.md).

# Edition matching and isolated playtests

Use the sections needed for [edition matching](#edition-matching), [build selection](#build-selection), [replay](#replay-and-visual-checks) and [persistence](#save-and-restart). Keep a local record per case for [resuming the batch](#resume-a-batch).

## Isolation and reporting

- Preserve original files and saves. Keep scripts, outputs and downloaded packages outside the library, for example under `.work/compat-batch/`. Use a fresh output directory per attempt. Reserve temporary space for the game copy.
- Headless copies the source game and redirects common storage paths. Check configuration for external paths and isolate other write locations. Run only trusted binaries. The copy does not sandbox native code.
- Use the [grading rules](grading.md) and [report form](report.md). Keep raw captures, logs and save data private. Exclude game text, commercial assets, keys and private paths from public reports.

## Find the game root

Inspect the requested library read-only. Separate nested editions and skip unrelated tools or games with a reason. A launcher may sit above the real game root. For example, when `Start.exe` points into `StartData/GameData/` and that folder contains `Scene.pck` and `Gameexe.dat`, test the inner folder and record the relative location.

Use shallow file listings to find candidates, then check [Manager's recognition rules](../../../../Source/Manager/shinki-emu-probe/src/detection/). Filenames and extensions alone cannot establish a match. Preserve multiple plausible families until resolved.

| Example family | Useful clues |
|---|---|
| KiriKiri, Artemis, FVP | `*.xp3`, `root.pfs`, `*.hcb` respectively |
| Siglus, RealLive | `Scene.pck` or `Seen.txt` with the matching configuration and data |
| Ethornell, QLIE | `BGI.gdb` with archives, or `GameData/*.pack` and associated files |
| Musica, CMVS, Lucifen | PAZ and scripts, CPZ packs, or LPK and SOB files |
| Ren'Py, MAGES. | `game/*.rpa` with scripts, or MPK and script data |
| SoftPAL, CatSystem2 | `SCRIPT.SRC` and `TEXT.DAT`, or `scene.int` and companion archives |

## Edition matching

Identify the VNDB work (`vID`) and exact release (`rID`). Cross-check independent signals where available. Use only public title information for remote queries.

### Local evidence

- Check names and edition markers such as `HD`, `Remake`, `Full Voice`, `体験版`, `Steam`, `官中` or `汉化版`. Distinguish the base title from a bundle or add-on.
- Compare executable and archive dates. Where file times were reset, the PE COFF timestamp can provide another clue. Rebuilt or patched executables may differ from the original release.
- Read relevant documentation, configuration, store IDs and PE version fields. Try UTF-8, CP932 and CP936 for Japanese and Chinese notes.
- Inspect voice packs, HD assets, platform components and translation overlays such as extra `patch*.xp3` files or modified scripts. Keep local filenames and raw contents out of remote queries.

### VNDB cross-check

1. Find the work with `POST https://api.vndb.org/kana/vn` using a public title or alias.

     ```json
     {
       "filters": ["search", "=", "<title>"],
       "fields": "id,title,alttitle,titles.title,titles.lang,released",
       "results": 10
     }
     ```
2. Fetch candidate editions with `POST https://api.vndb.org/kana/release`. Match the selected work inside `vns` when reading `vns.rtype`.

     ```json
     {
       "filters": ["vn", "=", ["id", "=", "<vID>"]],
       "fields": "id,title,alttitle,released,languages.lang,platforms,media.medium,minage,patch,official,vns.id,vns.rtype,engine,extlinks.url,extlinks.name",
       "results": 100
     }
     ```
   - Paginate (`"more": true`, `"page": 2`, …) if the work has >100 releases.

### Release matching

- Match the game's original platform, trial or complete status, channel, media and language. Cross-check dates, store links and edition markers against the local evidence. Distinguish a single-work release from a bundle.
- For an official localization use that release's `rID`. For a fan translation use the underlying base release's `rID` and describe the patch in the notes.
- When independent signals converge, record the match and reasons. If multiple releases fit or lookup is unavailable, list what remains uncertain and continue local testing under a sample ID. Hold back submission until the edition is verified.

## Build selection

### Identify the actual entry point

- Prefer the requested build. For Manager results use `shinki-emu-manager headless` or Manager itself. Record that executable's `--version` or About screen. On Windows use `& $manager --version | Out-String`. Strip only the program name.
- Record `shinki-emu-headless --version` separately when using `shinki-emu-headless run`. Standalone runs bypass Manager's built-in directory recognition and family binding checks. They can isolate a problem but cannot establish that Manager opened the title. See the [runner implementation](../../../../Source/Programs/shinki-emu-headless/src/lib.rs).
- Record actual build versions and known revisions separately from installed or advertised versions. Never fill the Manager field with a runner version. If Manager evidence is missing, retain a local result pending a Manager run.

### Select and verify the core

1. Check the installed `core.json` and active configuration first. Desktop installations normally use `cores/` under the Manager data directory, including an absolute `SHINKI_EMU_DATA_DIR` override. Android keeps native code in its private core directory. Identify the actual target, package ID, library and `runtime.implementations`.
2. For official desktop and Android downloads use Manager's [v2 repository](../../../../Source/Providers/shinki-emu-metadata/src/core_repository.rs). Read `https://project-shinkirou.github.io/data/shinkiemu/v2/index.json`, verify the indexed `cores.json` size and SHA-256, then inspect the `entries` of `shinki.emu.core_repository.v2`. The corresponding local metadata records are `engines/runtime-cores/<plugin_id>/<platform>/<version>.json`. Record the snapshot or checkout revision. Legacy v1 records and stale clones may describe other packages.
3. Match the implementation, `runtime.target`, platform and ABI of the actual process. Unless a build is specified use the current compatible official package. Compare external identities by `release_sequence` and first-party versions by SemVer within the same package and source. Keep candidates separate from installed builds. Verify downloaded ZIP size and SHA-256 against the record, then check its manifest. For iOS and OHOS use the installed signed bundle and receipt.
4. Report the exact case-sensitive logical core ID used. For a single implementation this is normally the package ID. For multi-core packages verify which `runtime.implementations` entry ran, for example `crysirror-qlie`. A filename or list of available implementations alone cannot identify the selection. Use the tested package's exact version string.

### Check for prior results

Use the [database key](../../../../Source/Providers/shinki-emu-metadata/src/compatibility.rs) `(vn_id, release_id, emulator, platform, architecture, variant)`. Look up `compatibility/entries/<vID>/<rID>/<core>/<platform>-<architecture>-<variant>.json` in shinki-metadata and search existing issues, including closed ones, by release and logical core. Compare issue bodies and versions. Mark offline checks as incomplete.

A changed Manager or core build, a reported regression or deeper testing justifies a new run for the same key. Preserve existing evidence, describe the delta and avoid duplicate submissions. Honor explicit retest requests.

## Replay and visual checks

Use the [headless guide](../../../../docs/en/headless.md) and the tested binary's help. Pass paths as individual arguments. For a null-audio capable core, set the PowerShell variables to the actual binary, verified package, inner game root and a fresh output path.

```powershell
& $manager headless `
  --core $package `
  --game-dir $gameRoot `
  --audio-device nullaudiodevice `
  --duration-ms 30000 `
  --capture-ms '5000,15000,30000' `
  --output $output
```

### Audio and configuration

- Use `--audio-device nullaudiodevice` for logic checks when supported.
  Use real output to verify sound. Record the selected endpoint.
- If the endpoint is unsupported, record the setup failure. Retry without
  `--audio-device` when a real device is available and note the change.
- For **CrySirror** timed fast-forward, pass the following `--configuration`
  JSON when the selected build supports it.
  ```json
  [{"id":"headless_steps_per_frame","value":{"Integer":4}}]
  ```
  (Values up to `8` run consecutive 60 Hz simulation steps per rendered frame
  when paired with `--audio-device nullaudiodevice`.)
- Prefer default configuration. Record required settings such as `font_locale`,
  `mixed_resource_names` or the use of a local profile, omitting private paths
  and sensitive values.

### Boot and progression

1. **Phase 1 — Boot & Title Probe**
   - Run with `--duration-ms 30000` (or `45000` for slow splash/video intros)
     and `--capture-ms 5000,15000,30000`, optionally with a lightweight click /
     `Enter` replay script to dismiss splash logos or startup mode dialogs.
   - Check exit status, `run.json` or `failure.json`, and visually inspect the
     captured `.png` frames with an image viewer.
2. **Phase 2 — Scripted Start & Fast-Forward Progression**
   - If Phase 1 reaches a title menu, inspect the title screenshot to locate
     the **Start / New Game / はじめから / 开始游戏** button in normalized
     `0..65535` coordinates. Use zero-based pixel positions.
     - `x = round(pixel_x / max(1, image_width - 1) * 65535)`
     - `y = round(pixel_y / max(1, image_height - 1) * 65535)`
   - Store a temporary `roukaku.user_input_sequence.v1` replay outside the
     game folder. This example waits through boot, clicks Start, then holds
     and releases `ControlLeft` with checkpoints before and after release.
     Use repeated `Enter` or primary clicks for games without this shortcut.

     ```json
     [
       {"schema":"roukaku.user_input_sequence.v1","session":"game","sequence":1,"tick":0,"event":{"type":"advance_ticks","count":360}},
       {"schema":"roukaku.user_input_sequence.v1","session":"game","sequence":2,"tick":360,"event":{"type":"checkpoint","id":"title"}},
       {"schema":"roukaku.user_input_sequence.v1","session":"game","sequence":3,"tick":370,"event":{"type":"pointer_move","x":32768,"y":42000}},
       {"schema":"roukaku.user_input_sequence.v1","session":"game","sequence":4,"tick":370,"event":{"type":"pointer_button","button":"primary","state":"pressed"}},
       {"schema":"roukaku.user_input_sequence.v1","session":"game","sequence":5,"tick":375,"event":{"type":"pointer_button","button":"primary","state":"released"}},
       {"schema":"roukaku.user_input_sequence.v1","session":"game","sequence":6,"tick":540,"event":{"type":"checkpoint","id":"after-start"}},
       {"schema":"roukaku.user_input_sequence.v1","session":"game","sequence":7,"tick":550,"event":{"type":"keyboard","physical_key":"ControlLeft","logical_key":"Control","state":"pressed","repeat":false}},
       {"schema":"roukaku.user_input_sequence.v1","session":"game","sequence":8,"tick":730,"event":{"type":"checkpoint","id":"dialogue-1"}},
       {"schema":"roukaku.user_input_sequence.v1","session":"game","sequence":9,"tick":910,"event":{"type":"keyboard","physical_key":"ControlLeft","logical_key":"Control","state":"released","repeat":false}},
       {"schema":"roukaku.user_input_sequence.v1","session":"game","sequence":10,"tick":920,"event":{"type":"checkpoint","id":"ff-end"}}
     ]
     ```
   - Use a constant session, increasing sequence numbers, nondecreasing ticks
     and unique checkpoint names. Pass the replay via `--script`. Adjust timing
     and click coordinates to the observed game. Ticks sample the host timeline.

### Inspect the captures

Open the PNG files and compare `pixel_hash` in their JSON sidecars. Confirm that `after-start`, `dialogue-1` and `ff-end` show actual scene or dialogue progression. Animation alone can change the hash on a frozen menu.

Check for blank frames, missing CJK glyphs, garbled text, corrupted sprites or backgrounds, clipped controls and startup dialogs. Reproduce a suspect transition with ordinary input before assigning a cause.

## Save and restart

1. Exercise a choice and verify the resulting transition. Change a reversible setting and check its effect. Distinguish an absent feature from one you could not reach.
2. Identify the actual save backend and isolate it from user data. Use a fresh test slot at a recognizable scene. Record the slot, state, checkpoint and next expected action locally. Advance to a visibly different state and close cleanly.
3. Start a **new process** on the same build and edition with that test state. Load the specific slot, compare scene, flags, setting persistence and next action. Distinguish a successful load from default startup, auto-resume or an in-memory round trip.

Choose the storage procedure before saving.

- **Game-relative data.** When the entire required state lives under an exportable game subdirectory, pass `--copy-out <relative-directory>` on the first run. After successful close confirm `<output>/game-copy-out/` contains the new test state. Place its contents at the same relative path in a fresh disposable source copy for the second run. Never restore into the original library.
- **Redirected or external data.** The [runner](../../../../Source/Programs/shinki-emu-headless/src/lib.rs) overrides a declared string `save_root` with a temporary sibling of the game copy and redirects home directories per child. `--copy-out` only exports inside the game. Use a controlled persistent test profile with isolated game and user storage across two Manager launches when necessary. Verify all actual save paths before writing. A Manager data-directory override alone may leave external saves shared.
- **No safe persistence path.** Keep the completed checks. Record restart/load as unverified with the reason. Missing files in a fresh sandbox cannot establish a save defect.

## Resume a batch

After each case update the local batch record with edition evidence, the six database fields when known, package digest or build revision, runner and Manager versions, configuration, tested checkpoints, blockers and local artifact references. Keep uncertain editions distinct using local sample IDs. Record the next unchecked step.

On resume compare the inputs and evidence. Reuse matching completed checks, revisit blocked or incomplete stages, and retest affected cases after changes. Preserve earlier attempts in separate output directories. Use the [grading rules](grading.md) for each outcome and [report format](report.md) for eligible results.

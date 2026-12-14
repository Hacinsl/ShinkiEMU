# Compatibility report

Check the current [metadata form](https://github.com/Project-Shinkirou/shinki-metadata/issues/new?template=compatibility.yml) before using this example. Check the exact release, build, variant and target for duplicates. Draft locally and follow [community routing](../../../../AGENTS.md). Keep captures local unless explicitly authorized for sharing and safe to redistribute. Omit private, sensitive or restricted material.

## Issue title

```text
[Compatibility] <Work Title> (<rID>) — <core-id> <short-tag-or-version> / <Platform> <Arch>
```

Example:
`[Compatibility] H2O -FOOTPRINTS IN THE SAND- (r1006) — crysirror-ethornell 0.2.0-shinki-4 / Windows x64`

## Issue body with exact form headings

Keep `### Notes / reproduction` **strictly ≤ 1024 characters** (the metadata
schema enforces `MAX_NOTES_CHARS = 1024`).

```markdown
### VNDB vID

<vID>

### VNDB rID

<rID>

### Core

<exact-core-or-logical-core-id>

### Core version

<exact-catalog-or-core-json-version>

### Manager version

<exact-manager-version>

### Platform

<windows|linux|macos|android|ios|ohos>

### Architecture

<x86_64|aarch64>

### Variant

<desktop|device|simulator>

### Status

<unplayable|boot_only|flawed|completable>

### Notes / reproduction

<2-4 concise sentences: edition identification evidence, observed boot and fast-forward progression results, any visual/text anomalies, test environment (Manager version, headless, --audio-device nullaudiodevice, OS/GPU, isolated game copy), core package SHA-256 or release link, and explicit note of unverified items (audible output, saves/loading, full playthrough).>
```

## Authorized submission

Write `<path-to-body.md>` as **UTF-8 without BOM** (in
PowerShell: `[IO.File]::WriteAllText($path, $text, [Text.UTF8Encoding]::new($false))`
or `Set-Content -Encoding utf8NoBOM`) so CJK titles and `### ` headings stay
clean without BOM artifacts.

```powershell
gh issue create -R Project-Shinkirou/shinki-metadata `
  --title "<title>" `
  --body-file <path-to-body.md>
```

Do not apply `compat:accepted` unless explicitly instructed by a maintainer.

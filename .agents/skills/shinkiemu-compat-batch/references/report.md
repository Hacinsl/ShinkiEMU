# Compatibility report

Check the current [metadata form](https://github.com/Project-Shinkirou/shinki-metadata/issues/new?template=compatibility.yml), [database key and prior results](testing.md#check-for-prior-results) and [grading evidence](grading.md). Keep incomplete cases local. Draft a sanitized preview and follow [community routing](../../../../AGENTS.md). Keep captures local unless explicitly authorized for sharing and safe to redistribute. Omit private, sensitive or restricted material.

## Issue title

```text
[Compatibility] <Work Title> (<rID>) — <core-id> <short-tag-or-version> / <Platform> <Arch>
```

## Issue body with exact form headings

Use the tested logical core ID and exact package version (up to 88 characters). Use the actual Manager version (up to 64 characters). A standalone runner version belongs in the notes only. Keep `### Notes / reproduction` within 1024 characters. Select one supported value for each field.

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

<perfect|completable|flawed|boot_only|unplayable>

### Notes / reproduction

<Summarize edition evidence, tested entry point, build or digest, relevant settings and audio endpoint, furthest progress, choice and settings checks, restart/load outcome, defects and unverified items. For a retest describe the change.>
```

## Authorized submission

After authorization for this destination and content, use the reviewed title and a UTF-8 body file without BOM. In PowerShell use `[IO.File]::WriteAllText($bodyPath, $text, [Text.UTF8Encoding]::new($false))`.

```powershell
gh issue create -R Project-Shinkirou/shinki-metadata `
  --title $title `
  --body-file $bodyPath
```

Do not apply `compat:accepted` unless explicitly instructed by a maintainer.

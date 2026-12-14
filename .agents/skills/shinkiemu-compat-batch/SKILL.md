---
name: shinkiemu-compat-batch
description: Use for testing multiple visual novels, scanning a game library, matching releases and preparing deduplicated ShinkiEMU compatibility reports.
---

# Batch compatibility testing

Scope the requested library and skip unrelated titles. Use the [testing reference](references/testing.md) as needed for VNDB matching, package resolution, replay examples and grading. Verify commands against the actual binary and [headless guide](../../../docs/en/headless.md).

- Preserve original game data and saves. Use isolated runs and store artifacts outside the library.
- Verify editions from independent signals. Never guess an rID. Check catalog entries and issues for matching release, core, versions, platform, architecture and variant before repeating work.
- Inspect real captures and progression. Distinguish launch, title, gameplay and completion. Report untested audio, saves and endings. Hold back any grade unsupported by evidence.
- Continue independent cases when blocked. Summarize each title, release confidence, build, target, observed progress, grade, local evidence and skip reason or issue link.
- Use the [report format](references/report.md) and [community routing](../../../AGENTS.md). Keep drafts and screenshots local by default.

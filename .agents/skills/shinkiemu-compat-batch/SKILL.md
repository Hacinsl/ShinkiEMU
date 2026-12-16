---
name: shinkiemu-compat-batch
description: Use for ShinkiEMU library scans, multi-game compatibility tests, edition matching, resuming batches and preparing deduplicated reports.
---

# Batch compatibility testing

Scope the requested library and skip unrelated titles. For a scan stop at identification. For a single title use [shinkiemu-community](../shinkiemu-community/SKILL.md). For a batch playtest follow the [testing reference](references/testing.md) and verify flags against the actual binary and [headless guide](../../../docs/en/headless.md).

- For interactive investigation, follow the [MCP guide](../shinkiemu-maintenance/references/mcp.md) on a disposable copy. Set `record: true` when a replay is needed. Save the returned JSON and verify the checkpoints using `run --script` with a matching initial state. A successful tool call alone does not establish compatibility.
- Preserve original game data and saves. Use isolated runs and store artifacts outside the library.
- Match editions from independent signals. Never guess an rID. Identify the actual runner, Manager and selected logical core separately. Check the catalog and existing issues before repeating work.
- By default inspect real frames through sustained gameplay, exercise a choice and settings where available, then [save, restart and reload](references/testing.md#save-and-restart). Respect narrower requests. Use [full sample acceptance](../shinkiemu-new-core/references/behavior-validation.md) for complete reconstruction work.
- Record each case as it finishes so interrupted batches can resume. Continue independent cases after blockers. Apply [fault classification and grading](references/grading.md) before reporting outcomes. Include edition confidence, build, target, observed depth, unverified items, evidence and skip reason or issue link.
- Use the [report format](references/report.md) and [community routing](../../../AGENTS.md). Keep drafts and screenshots local by default.

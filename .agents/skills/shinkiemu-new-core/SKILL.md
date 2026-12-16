---
name: shinkiemu-new-core
description: Use to audit, implement or extend a first-party ShinkiEMU engine core, including multi-game analysis, VM coverage and original behavior reconstruction.
---

# New ShinkiEMU core

Check the [runtime producers](https://github.com/Project-Shinkirou/shinki-metadata/tree/main/engines/producers) and upstream implementations first. For existing engine families, publish a self-describing v2 package and register its producer and runtime release in shinki-metadata without editing Manager. Use [shinkiemu-integrate-existing-core](../shinkiemu-integrate-existing-core/SKILL.md) for an existing upstream engine. Work in the owning core repository.

## Before implementation

Follow the [shared audit](references/coverage-audit.md). On a first port analyze each sample independently, group by engine and VM, and confirm the selection if multiple groups emerge. For a new capability trace all relevant paths. For a fix follow affected paths and their callers.

Establish the per-instruction and per-branch baseline with the [coverage tables](references/coverage-tables.md) in the core repository. Report gaps and the implementation order before coding. Proceed in batches without waiting for routine approvals.

## Implementation and verification

- Start from the [example core](../../../Source/Examples/shinki-emu-tilefix) and the [ABI contract](../../../docs/en/core-abi.md). Keep discovery read-only, `query` free of I/O, and the native clock and workers owned by the core. Check cancellation, frame leases and shutdown when changing the session.
- Use consistent engine traits at `probe` and `open`. Derive game identity, menu data, resource names and save semantics from original data. Use release-bound presets or [recipes](../shinkiemu-patch/SKILL.md) for edition-specific inputs. Avoid title allowlists and hard-coded routes.
- After each batch run focused tests with synthetic or redistributable fixtures and regress affected samples. Update the tables and follow [behavior validation](references/behavior-validation.md) through Manager. Distinguish sample completeness from [release acceptance](../shinkiemu-maintenance/SKILL.md).

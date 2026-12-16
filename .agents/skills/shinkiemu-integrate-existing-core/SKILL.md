---
name: shinkiemu-integrate-existing-core
description: Use to port an existing engine into ShinkiEMU, audit upstream capabilities, change its adapter or verify a standalone producer package.
---

# Port an existing engine

Find the [runtime producer](https://github.com/Project-Shinkirou/shinki-metadata/tree/main/engines/producers) and work in its repository. A standalone v2 implementation of a known family needs no Manager inventory entry or rebuild. Verify the package through an unchanged Manager. Prefer a standalone adapter over the upstream public library API. When a fork is needed, isolate host glue and document unavoidable divergence.

## Before implementation

1. Follow the [shared audit](../shinkiemu-new-core/references/coverage-audit.md). On a first port analyze samples independently before grouping. Confirm selection across different engines or incompatible VMs. Trace all relevant paths for new capabilities and affected paths and callers for fixes.
2. Apply the [adapter audit](references/adapter-audit.md) to distinguish original behavior, upstream support and adapter gaps. Record the [instruction and branch baseline](../shinkiemu-new-core/references/coverage-tables.md) in the producer repository. Report findings and order the work before coding.

## Port and verify

Preserve upstream formats, profiles and save semantics. Identify engine characteristics at `probe` and `open`. Obtain release data from original files or release-bound metadata and recipes. Use [shinkiemu-upstream](../shinkiemu-upstream/SKILL.md) for portable fixes and contributor attribution.

Proceed in batches, updating coverage and repeating [behavior validation](../shinkiemu-new-core/references/behavior-validation.md) on every affected sample. Exercise the packaged adapter through Manager. For registration or publication use the [build guide](../../../docs/en/build-and-release.md) and [release checklist](../shinkiemu-maintenance/references/release-acceptance.md), including redistribution terms and corresponding source.

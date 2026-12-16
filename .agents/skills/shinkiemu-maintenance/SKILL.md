---
name: shinkiemu-maintenance
description: Use for ShinkiEMU Manager builds, signing, packaging, MCP setup and interaction, headless acceptance, producer pin updates and verifying Manager or core releases through delivery.
---

# ShinkiEMU maintenance

Choose checks for the affected component and targets from the [build guide](../../../docs/en/build-and-release.md). Build each core in its owning repository. For ABI or packaging changes, verify the actual artifact through Manager. Use the [headless guide](../../../docs/en/headless.md) for commands and [shinkiemu-community](../shinkiemu-community/SKILL.md) for player diagnostics.

For interactive play or testing, use the [MCP guide](references/mcp.md). Manager and standalone Headless expose the same tools. Verify the selected binary supports `mcp` before giving configuration instructions.

For packaging, producer updates or publication follow the [release runbook](../../../docs/en/release-runbook.md) and [release checklist](references/release-acceptance.md). Separate the upstream revision, reviewed producer pin and actual artifact identity. Respect [ownership and CI rules](../../../AGENTS.md). Coordinate shared Mac capacity when used. Release authorization is separate from issue submission.

Report the last confirmed delivery stage, observed runtime evidence and remaining gaps by target. Full sample reconstruction has [separate acceptance criteria](../shinkiemu-new-core/references/behavior-validation.md).
